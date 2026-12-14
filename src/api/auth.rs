use std::sync::atomic::Ordering;
use std::sync::Arc;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use subtle::ConstantTimeEq;
use time::Duration;

use crate::error::AppError;
use crate::AppState;

pub const SESSION_COOKIE_NAME: &str = "keepup_session";
pub const MIN_PASSWORD_LENGTH: usize = 8;
const PBKDF2_ITERATIONS: u32 = 100_000;

pub fn meets_password_minimum(password: &str) -> bool {
    password.chars().count() >= MIN_PASSWORD_LENGTH
}

/// Load the current `session_epoch` from `app_config` (defaults to 0 if unset).
pub async fn load_session_epoch(pool: &SqlitePool) -> u64 {
    let row: Result<Option<(String,)>, sqlx::Error> =
        sqlx::query_as("SELECT value FROM app_config WHERE key = 'session_epoch'")
            .fetch_optional(pool)
            .await;

    match row {
        Ok(Some((val,))) => val.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

/// Store a new PBKDF2-HMAC-SHA256 password hash and increment `session_epoch` atomically
/// so all previously issued JWTs are immediately invalidated.
pub async fn store_admin_password(pool: &SqlitePool, password: &str) -> Result<u64, sqlx::Error> {
    let hashed = hash_password(password);
    let mut tx = pool.begin().await?;

    sqlx::query(
        "INSERT INTO app_config (key, value) VALUES ('admin_password', $1) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(hashed)
    .execute(&mut *tx)
    .await?;

    let current_epoch: u64 = sqlx::query_scalar::<_, String>(
        "SELECT value FROM app_config WHERE key = 'session_epoch'",
    )
    .fetch_optional(&mut *tx)
    .await?
    .and_then(|v| v.trim().parse::<u64>().ok())
    .unwrap_or(0);

    let next_epoch = current_epoch.saturating_add(1);
    sqlx::query(
        "INSERT INTO app_config (key, value) VALUES ('session_epoch', $1) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(next_epoch.to_string())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(next_epoch)
}

/// JWT claims embedded in the authentication cookie.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Claims {
    pub sub: String,
    pub exp: usize,
    pub iat: usize,
    #[serde(default)]
    pub ver: u64,
}

/// Request payload for logging in.
#[derive(Debug, Deserialize)]
pub struct LoginPayload {
    pub username: String,
    pub password: String,
}

/// Constant-time comparison between two strings without leaking length via early return.
pub fn constant_time_compare(a: &str, b: &str) -> bool {
    let a_digest = Sha256::digest(a.as_bytes());
    let b_digest = Sha256::digest(b.as_bytes());
    a_digest.ct_eq(&b_digest).into()
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = Sha256::digest(key);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut block_input = Vec::with_capacity(salt.len() + 4);
    block_input.extend_from_slice(salt);
    block_input.extend_from_slice(&1u32.to_be_bytes());

    let mut u = hmac_sha256(password, &block_input);
    let mut result = u;
    for _ in 1..iterations {
        u = hmac_sha256(password, &u);
        for i in 0..32 {
            result[i] ^= u[i];
        }
    }
    result
}

/// Compute a PBKDF2-HMAC-SHA256 hash with a random 128-bit per-password salt.
pub fn hash_password(password: &str) -> String {
    let salt = *uuid::Uuid::new_v4().as_bytes();
    let derived = pbkdf2_hmac_sha256(password.as_bytes(), &salt, PBKDF2_ITERATIONS);
    format!(
        "pbkdf2_sha256:{PBKDF2_ITERATIONS}:{}:{}",
        hex::encode(salt),
        hex::encode(derived)
    )
}

/// Verify a candidate password against active credentials (PBKDF2, legacy SHA-256, or plaintext fallback).
pub fn verify_password(attempt: &str, stored: &str) -> bool {
    if let Some(rest) = stored.strip_prefix("pbkdf2_sha256:") {
        let mut parts = rest.splitn(3, ':');
        let (Some(iters_str), Some(salt_hex), Some(dk_hex)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        let Ok(iters) = iters_str.parse::<u32>() else {
            return false;
        };
        if iters == 0 || iters > 2_000_000 {
            return false;
        }
        let (Ok(salt), Ok(expected_dk)) = (hex::decode(salt_hex), hex::decode(dk_hex)) else {
            return false;
        };
        if expected_dk.len() != 32 {
            return false;
        }
        let computed = pbkdf2_hmac_sha256(attempt.as_bytes(), &salt, iters);
        return computed.ct_eq(&expected_dk).into();
    }

    if let Some(expected_hash) = stored.strip_prefix("sha256:") {
        let mut hasher = Sha256::new();
        hasher.update(b"keepup_salt_v1:");
        hasher.update(attempt.as_bytes());
        let computed = hex::encode(hasher.finalize());
        constant_time_compare(&computed, expected_hash)
    } else {
        constant_time_compare(attempt, stored)
    }
}

/// Fetch active admin password from SQLite `app_config`, falling back to static config ONLY when unset.
/// Database errors fail closed and are propagated to the caller.
pub async fn get_active_admin_password(
    pool: &sqlx::SqlitePool,
    default_password: &str,
) -> Result<String, sqlx::Error> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT value FROM app_config WHERE key = 'admin_password'")
            .fetch_optional(pool)
            .await?;

    Ok(match row {
        Some((val,)) => val,
        None => default_password.to_string(),
    })
}

/// Generate a signed JWT token valid for 7 days bound to `session_epoch`.
pub fn create_jwt_with_epoch(
    user: &str,
    secret: &str,
    ver: u64,
) -> Result<String, jsonwebtoken::errors::Error> {
    let now = chrono::Utc::now().timestamp() as usize;
    let exp = (chrono::Utc::now() + chrono::Duration::days(7)).timestamp() as usize;
    let claims = Claims {
        sub: user.to_string(),
        exp,
        iat: now,
        ver,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
}

/// Generate a signed JWT token valid for 7 days (default epoch 0).
pub fn create_jwt(user: &str, secret: &str) -> Result<String, jsonwebtoken::errors::Error> {
    create_jwt_with_epoch(user, secret, 0)
}

/// Validate and decode a JWT token string.
pub fn validate_jwt(token: &str, secret: &str) -> Result<Claims, jsonwebtoken::errors::Error> {
    let token_data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )?;
    Ok(token_data.claims)
}

/// `POST /api/auth/login`
///
/// Validates username & password against configured single-admin credentials.
/// On success, issues a signed JWT stored inside an HttpOnly cookie.
pub async fn login(
    State(state): State<Arc<AppState>>,
    jar: CookieJar,
    Json(payload): Json<LoginPayload>,
) -> Result<(CookieJar, Json<Value>), AppError> {
    let user_valid = constant_time_compare(&payload.username, &state.config.admin_user);
    let active_password =
        get_active_admin_password(&state.db, &state.config.admin_password).await?;
    let pass_valid = verify_password(&payload.password, &active_password);

    if !user_valid || !pass_valid {
        return Err(AppError::Unauthorized(
            "Invalid username or password".to_string(),
        ));
    }

    let epoch = state.session_epoch.load(Ordering::Relaxed);
    let token = create_jwt_with_epoch(&state.config.admin_user, &state.config.jwt_secret, epoch)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("JWT creation failed: {e}")))?;

    let is_secure = std::env::var("COOKIE_SECURE")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);

    let cookie = Cookie::build((SESSION_COOKIE_NAME, token))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(is_secure)
        .max_age(Duration::days(7))
        .build();

    let jar = jar.add(cookie);
    Ok((
        jar,
        Json(json!({
            "authenticated": true,
            "user": state.config.admin_user,
            "message": "Login successful"
        })),
    ))
}

/// `POST /api/auth/logout`
///
/// Clears the `keepup_session` HttpOnly cookie.
pub async fn logout(jar: CookieJar) -> (CookieJar, Json<Value>) {
    let is_secure = std::env::var("COOKIE_SECURE")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);

    let removal_cookie = Cookie::build((SESSION_COOKIE_NAME, ""))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(is_secure)
        .max_age(Duration::seconds(0))
        .build();

    let jar = jar.remove(removal_cookie);
    (
        jar,
        Json(json!({
            "authenticated": false,
            "message": "Logged out successfully"
        })),
    )
}

/// `GET /api/auth/me`
///
/// Checks the validity of the current admin session cookie.
pub async fn me(
    State(state): State<Arc<AppState>>,
    jar: CookieJar,
    headers: HeaderMap,
) -> Result<Json<Value>, AppError> {
    let token = jar
        .get(SESSION_COOKIE_NAME)
        .map(|c| c.value().to_string())
        .or_else(|| {
            headers
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|h| h.to_str().ok())
                .and_then(|h| h.strip_prefix("Bearer "))
                .map(|s| s.to_string())
        })
        .ok_or_else(|| AppError::Unauthorized("Not authenticated".to_string()))?;

    let claims = validate_jwt(&token, &state.config.jwt_secret)
        .map_err(|_| AppError::Unauthorized("Session expired or invalid".to_string()))?;

    if claims.ver != state.session_epoch.load(Ordering::Relaxed) {
        return Err(AppError::Unauthorized(
            "Session invalidated. Please log in again.".to_string(),
        ));
    }

    Ok(Json(json!({
        "authenticated": true,
        "user": claims.sub
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_constant_time_compare() {
        assert!(constant_time_compare("admin", "admin"));
        assert!(!constant_time_compare("admin", "wrong"));
        assert!(!constant_time_compare("admin", "admi"));
        assert!(!constant_time_compare("admin", "administrator"));
    }

    #[test]
    fn test_jwt_lifecycle() {
        let secret = "supersecretkey32characterslong123";
        let token = create_jwt("admin", secret).expect("Token generation failed");
        let claims = validate_jwt(&token, secret).expect("Token validation failed");
        assert_eq!(claims.sub, "admin");

        // Wrong secret should fail
        assert!(validate_jwt(&token, "wrongsecret").is_err());

        // Malformed token should fail
        assert!(validate_jwt("not.a.valid.jwt", secret).is_err());
    }

    #[test]
    fn test_expired_jwt_fails() {
        let secret = "supersecretkey32characterslong123";
        // Create an expired token (expired 1 hour ago)
        let claims = Claims {
            sub: "admin".to_string(),
            exp: (chrono::Utc::now() - chrono::Duration::hours(1)).timestamp() as usize,
            iat: (chrono::Utc::now() - chrono::Duration::hours(2)).timestamp() as usize,
            ver: 0,
        };
        let expired_token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_bytes()),
        )
        .expect("Failed to encode token");

        assert!(validate_jwt(&expired_token, secret).is_err());
    }

    #[test]
    fn test_hash_and_verify_password() {
        let plain = "mypassword123";
        let hashed = hash_password(plain);
        let hashed2 = hash_password(plain);
        assert!(hashed.starts_with("pbkdf2_sha256:"));
        assert_ne!(hashed, hashed2);
        assert!(verify_password(plain, &hashed));
        assert!(verify_password(plain, &hashed2));
        assert!(!verify_password("wrongpassword", &hashed));

        // Legacy salted sha256 support
        let mut h = Sha256::new();
        h.update(b"keepup_salt_v1:");
        h.update(plain.as_bytes());
        let legacy = format!("sha256:{}", hex::encode(h.finalize()));
        assert!(verify_password(plain, &legacy));
        assert!(!verify_password("wrong", &legacy));

        // Fallback plaintext support
        assert!(verify_password("admin", "admin"));
        assert!(!verify_password("wrong", "admin"));
    }
}

use serde::{Deserialize, Serialize};

use crate::error::AppError;

fn default_true() -> bool {
    true
}

fn deserialize_nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

// ── Monitor DTOs ─────────────────────────────────────────────────────────────

/// Payload for updating an existing health check monitor.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UpdateMonitorDto {
    pub name: Option<String>,
    pub url: Option<String>,
    pub check_interval_secs: Option<i32>,
    pub timeout_secs: Option<i32>,
    pub max_retries: Option<i32>,
    pub is_active: Option<bool>,
    pub is_public: Option<bool>,
    pub check_domain_expiry: Option<bool>,
    pub domain_warning_days: Option<i32>,
    pub check_ssl: Option<bool>,
    pub ssl_warning_days: Option<i32>,
    pub channel_ids: Option<Vec<String>>,
    pub check_type: Option<String>,
    pub port: Option<i32>,
    pub dns_record_type: Option<String>,
    pub dns_expected_value: Option<String>,
    pub expiry_threshold_days: Option<i32>,
    pub http_method: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub http_headers_json: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub http_body: Option<Option<String>>,
    pub expected_status_codes: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub response_keyword: Option<Option<String>>,
    pub keyword_match_mode: Option<String>,
    pub follow_redirects: Option<bool>,
    pub ignore_tls_errors: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub degraded_threshold_ms: Option<Option<i32>>,
}

/// Shared numeric bounds validation for monitor creation and updates.
pub fn validate_monitor_limits(
    interval: Option<i32>,
    timeout: Option<i32>,
    retries: Option<i32>,
    domain_days: Option<i32>,
    ssl_days: Option<i32>,
    expiry_days: Option<i32>,
) -> Result<(), AppError> {
    if let Some(interval) = interval {
        if !(1..=86_400).contains(&interval) {
            return Err(AppError::BadRequest(
                "check_interval_secs must be between 1 and 86400 seconds".to_string(),
            ));
        }
    }
    if let Some(timeout) = timeout {
        if !(1..=120).contains(&timeout) {
            return Err(AppError::BadRequest(
                "timeout_secs must be between 1 and 120 seconds".to_string(),
            ));
        }
    }
    if let Some(retries) = retries {
        if !(1..=20).contains(&retries) {
            return Err(AppError::BadRequest(
                "max_retries must be between 1 and 20".to_string(),
            ));
        }
    }
    if let Some(days) = domain_days {
        if !(1..=3650).contains(&days) {
            return Err(AppError::BadRequest(
                "domain_warning_days must be between 1 and 3650 days".to_string(),
            ));
        }
    }
    if let Some(days) = ssl_days {
        if !(1..=3650).contains(&days) {
            return Err(AppError::BadRequest(
                "ssl_warning_days must be between 1 and 3650 days".to_string(),
            ));
        }
    }
    if let Some(days) = expiry_days {
        if !(1..=3650).contains(&days) {
            return Err(AppError::BadRequest(
                "expiry_threshold_days must be between 1 and 3650 days".to_string(),
            ));
        }
    }
    Ok(())
}

impl UpdateMonitorDto {
    pub fn validate(&self) -> Result<(), AppError> {
        if let Some(ref name) = self.name {
            if name.trim().is_empty() {
                return Err(AppError::BadRequest(
                    "Monitor name cannot be empty".to_string(),
                ));
            }
        }
        if let Some(ref ctype) = self.check_type {
            let t = ctype.trim().to_lowercase();
            if t != "http" && t != "tcp" && t != "dns" && t != "ping" && t != "expiry" {
                return Err(AppError::BadRequest(format!(
                    "Invalid check_type '{ctype}'. Allowed values: http, tcp, dns, ping, expiry"
                )));
            }
        }
        if let Some(ref url) = self.url {
            let is_expiry = self
                .check_type
                .as_deref()
                .map(|t| t.eq_ignore_ascii_case("expiry"))
                .unwrap_or(false);

            if is_expiry {
                let clean = crate::checker::expiry::sanitize_domain_target(url);
                if clean.is_empty() {
                    return Err(AppError::BadRequest(
                        "Target domain cannot be empty".to_string(),
                    ));
                }
            } else {
                let u = url.trim();
                if u.is_empty() {
                    return Err(AppError::BadRequest(
                        "Target URL/host cannot be empty".to_string(),
                    ));
                }
                let is_http = self
                    .check_type
                    .as_deref()
                    .map(|t| t.eq_ignore_ascii_case("http"))
                    .unwrap_or(u.starts_with("http://") || u.starts_with("https://"));
                if is_http && !u.starts_with("http://") && !u.starts_with("https://") {
                    return Err(AppError::BadRequest(
                        "HTTP Monitor URL must start with http:// or https://".to_string(),
                    ));
                }
            }
        }
        if let Some(port) = self.port {
            if !(1..=65535).contains(&port) {
                return Err(AppError::BadRequest(
                    "TCP port must be between 1 and 65535".to_string(),
                ));
            }
        }
        if let Some(ref rtype) = self.dns_record_type {
            let rt = rtype.trim().to_uppercase();
            if rt != "A" && rt != "AAAA" && rt != "CNAME" && rt != "TXT" && rt != "MX" {
                return Err(AppError::BadRequest(format!(
                    "Invalid dns_record_type '{rtype}'. Allowed: A, AAAA, CNAME, TXT, MX"
                )));
            }
        }
        validate_monitor_limits(
            self.check_interval_secs,
            self.timeout_secs,
            self.max_retries,
            self.domain_warning_days,
            self.ssl_warning_days,
            self.expiry_threshold_days,
        )?;
        let http_options = crate::checker::HttpOptions {
            method: self.http_method.clone().unwrap_or_else(|| "GET".to_string()),
            headers_json: self.http_headers_json.clone().flatten(),
            body: self.http_body.clone().flatten(),
            expected_status_codes: self.expected_status_codes.clone().unwrap_or_else(|| "200-299".to_string()),
            response_keyword: self.response_keyword.clone().flatten(),
            keyword_match_mode: self.keyword_match_mode.clone().unwrap_or_else(|| "contains".to_string()),
            follow_redirects: self.follow_redirects.unwrap_or(true),
            ignore_tls_errors: self.ignore_tls_errors.unwrap_or(false),
            degraded_threshold_ms: self.degraded_threshold_ms.flatten(),
        };
        crate::checker::http::validate_options(&http_options).map_err(AppError::BadRequest)?;
        Ok(())
    }
}

// ── Webhook DTOs ─────────────────────────────────────────────────────────────

/// Payload for registering a new alert webhook.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreateWebhookRequest {
    pub name: String,
    pub provider: String,
    pub url: String,
    #[serde(default = "default_true")]
    pub is_enabled: bool,
    #[serde(default = "default_true")]
    pub use_default_template: bool,
    #[serde(default = "default_true")]
    pub notify_on_resolve: bool,
    pub message_template: Option<String>,
}

pub type CreateWebhookDto = CreateWebhookRequest;

impl CreateWebhookRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.name.trim().is_empty() {
            return Err(AppError::BadRequest(
                "Webhook name cannot be empty".to_string(),
            ));
        }

        let provider = self.provider.to_lowercase();
        if provider != "discord"
            && provider != "slack"
            && provider != "generic"
            && provider != "generic_webhook"
        {
            return Err(AppError::BadRequest(format!(
                "Invalid provider '{}'. Allowed values are: discord, slack, generic",
                self.provider
            )));
        }

        let u = self.url.trim();
        if u.is_empty() || (!u.starts_with("http://") && !u.starts_with("https://")) {
            return Err(AppError::BadRequest(
                "Webhook URL must be a valid http or https URL".to_string(),
            ));
        }

        Ok(())
    }
}

/// Payload for updating an existing alert webhook.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UpdateWebhookRequest {
    pub name: Option<String>,
    pub provider: Option<String>,
    pub url: Option<String>,
    pub is_enabled: Option<bool>,
    pub use_default_template: Option<bool>,
    pub notify_on_resolve: Option<bool>,
    pub message_template: Option<String>,
}

pub type UpdateWebhookDto = UpdateWebhookRequest;

impl UpdateWebhookRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if let Some(ref name) = self.name {
            if name.trim().is_empty() {
                return Err(AppError::BadRequest(
                    "Webhook name cannot be empty".to_string(),
                ));
            }
        }

        if let Some(ref provider) = self.provider {
            let p = provider.to_lowercase();
            if p != "discord" && p != "slack" && p != "generic" && p != "generic_webhook" {
                return Err(AppError::BadRequest(format!(
                    "Invalid provider '{}'. Allowed values are: discord, slack, generic",
                    provider
                )));
            }
        }

        if let Some(ref url) = self.url {
            let u = url.trim();
            if u.is_empty() || (!u.starts_with("http://") && !u.starts_with("https://")) {
                return Err(AppError::BadRequest(
                    "Webhook URL must be a valid http or https URL".to_string(),
                ));
            }
        }

        Ok(())
    }
}

/// Payload for testing an alert webhook endpoint on-the-fly.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TestWebhookRequest {
    pub url: String,
    pub provider: String,
    #[serde(default = "default_true")]
    pub use_default_template: bool,
    pub message_template: Option<String>,
}

impl TestWebhookRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        let provider = self.provider.to_lowercase();
        if provider != "discord"
            && provider != "slack"
            && provider != "generic"
            && provider != "generic_webhook"
        {
            return Err(AppError::BadRequest(format!(
                "Invalid provider '{}'. Allowed values are: discord, slack, generic",
                self.provider
            )));
        }

        let u = self.url.trim();
        if u.is_empty() || (!u.starts_with("http://") && !u.starts_with("https://")) {
            return Err(AppError::BadRequest(
                "Webhook URL must be a valid http or https URL".to_string(),
            ));
        }

        Ok(())
    }
}

// ── Status Page DTOs ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreateStatusPageDto {
    pub slug: String,
    pub title: String,
    pub description: Option<String>,
    #[serde(default = "default_true")]
    pub is_public: bool,
    pub monitors: Option<Vec<StatusPageMonitorInput>>,
    #[serde(default = "default_true")]
    pub allow_indexing: bool,
    #[serde(default)]
    pub meta_title: Option<String>,
    #[serde(default)]
    pub meta_description: Option<String>,
    #[serde(default)]
    pub og_image_url: Option<String>,
    #[serde(default)]
    pub canonical_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StatusPageMonitorInput {
    pub monitor_id: String,
    #[serde(default = "default_services_group")]
    pub group_name: String,
    #[serde(default)]
    pub display_order: i64,
}

fn default_services_group() -> String {
    "Services".to_string()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UpdateStatusPageDto {
    pub title: String,
    pub description: Option<String>,
    #[serde(default = "default_true")]
    pub is_public: bool,
    pub monitors: Option<Vec<StatusPageMonitorInput>>,
    #[serde(default = "default_true")]
    pub allow_indexing: bool,
    #[serde(default)]
    pub meta_title: Option<String>,
    #[serde(default)]
    pub meta_description: Option<String>,
    #[serde(default)]
    pub og_image_url: Option<String>,
    #[serde(default)]
    pub canonical_url: Option<String>,
}

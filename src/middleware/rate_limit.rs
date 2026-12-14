use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, HeaderValue, Request, Response, StatusCode};
use governor::clock::QuantaInstant;
use governor::middleware::NoOpMiddleware;
use serde_json::json;
use tower_governor::governor::GovernorConfigBuilder;
use tower_governor::key_extractor::KeyExtractor;
use tower_governor::{GovernorError, GovernorLayer};

/// Key extractor that uses the real peer socket IP by default to prevent
/// `X-Forwarded-For` spoofing, and only trusts proxy headers when `trust_proxy` is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthIpKeyExtractor {
    pub trust_proxy: bool,
}

fn peer_ip<T>(req: &Request<T>) -> Option<IpAddr> {
    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip())
        .or_else(|| req.extensions().get::<SocketAddr>().map(|sa| sa.ip()))
}

impl KeyExtractor for AuthIpKeyExtractor {
    type Key = IpAddr;

    fn extract<T>(&self, req: &Request<T>) -> Result<Self::Key, GovernorError> {
        if !self.trust_proxy {
            return peer_ip(req).ok_or(GovernorError::UnableToExtractKey);
        }

        let headers = req.headers();
        if let Some(ip) = headers
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<IpAddr>().ok())
        {
            return Ok(ip);
        }

        // Rightmost valid IP in X-Forwarded-For is the one appended by the trusted proxy.
        if let Some(ip) = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| {
                s.split(',')
                    .rev()
                    .find_map(|part| part.trim().parse::<IpAddr>().ok())
            })
        {
            return Ok(ip);
        }

        peer_ip(req).ok_or(GovernorError::UnableToExtractKey)
    }
}

/// Creates the rate limiter layer configured for authentication endpoints:
/// - 5 request burst limit per IP
/// - 1 token replenished every 12 seconds (~5 requests/minute quota)
/// - Periodic background cleanup (`retain_recent`) to prevent unbounded memory growth
pub fn auth_rate_limiter_with_proxy(
    trust_proxy: bool,
) -> GovernorLayer<AuthIpKeyExtractor, NoOpMiddleware<QuantaInstant>> {
    let config = Arc::new(
        GovernorConfigBuilder::default()
            .period(Duration::from_secs(12))
            .burst_size(5)
            .key_extractor(AuthIpKeyExtractor { trust_proxy })
            .error_handler(|err| {
                let mut builder = Response::builder()
                    .status(StatusCode::TOO_MANY_REQUESTS)
                    .header(header::CONTENT_TYPE, "application/json");

                if let GovernorError::TooManyRequests { mut headers, .. } = err {
                    if let Some(headers) = headers.take() {
                        if let Some(res_headers) = builder.headers_mut() {
                            *res_headers = headers;
                            res_headers.insert(
                                header::CONTENT_TYPE,
                                HeaderValue::from_static("application/json"),
                            );
                        }
                    }
                }

                let body = json!({
                    "error": "Too many login attempts. Please wait a minute before trying again."
                });

                builder
                    .body(Body::from(serde_json::to_string(&body).unwrap_or_default()))
                    .unwrap_or_else(|_| Response::new(Body::from("{\"error\":\"Too many login attempts\"}")))
            })
            .finish()
            .expect("Governor rate-limiting configuration is valid"),
    );

    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        let limiter = config.limiter().clone();
        handle.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(60));
            loop {
                interval.tick().await;
                limiter.retain_recent();
                limiter.shrink_to_fit();
            }
        });
    }

    GovernorLayer { config }
}

pub fn auth_rate_limiter() -> GovernorLayer<AuthIpKeyExtractor, NoOpMiddleware<QuantaInstant>> {
    let trust_proxy = std::env::var("TRUST_PROXY_HEADERS")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    auth_rate_limiter_with_proxy(trust_proxy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use axum::routing::post;
    use axum::Router;
    use tower::ServiceExt;

    async fn mock_login() -> &'static str {
        "logged_in"
    }

    #[tokio::test]
    async fn test_rate_limiter_allows_up_to_burst_and_blocks_excess() {
        let app = Router::new()
            .route("/login", post(mock_login))
            .layer(auth_rate_limiter_with_proxy(false));

        let ip1 = SocketAddr::from(([192, 168, 1, 100], 40001));
        let ip2 = SocketAddr::from(([192, 168, 1, 200], 40002));

        // First 5 requests from the same peer IP should succeed even if X-Forwarded-For rotates
        for i in 1..=5 {
            let mut req = Request::builder()
                .uri("/login")
                .method("POST")
                .header("X-Forwarded-For", format!("10.0.0.{i}"))
                .body(Body::empty())
                .unwrap();
            req.extensions_mut().insert(ConnectInfo(ip1));

            let res = app.clone().oneshot(req).await.unwrap();
            assert_eq!(
                res.status(),
                StatusCode::OK,
                "Request #{i} should succeed within burst limit"
            );
        }

        // 6th request from the same peer IP with a spoofed X-Forwarded-For must still be blocked
        let mut req = Request::builder()
            .uri("/login")
            .method("POST")
            .header("X-Forwarded-For", "10.0.0.99")
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(ConnectInfo(ip1));

        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            res.headers().get("content-type").unwrap(),
            "application/json"
        );

        let body = to_bytes(res.into_body(), 1024).await.unwrap();
        let json_body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            json_body["error"],
            "Too many login attempts. Please wait a minute before trying again."
        );

        // A different peer IP should still succeed (has its own quota)
        let mut diff_ip_req = Request::builder()
            .uri("/login")
            .method("POST")
            .body(Body::empty())
            .unwrap();
        diff_ip_req.extensions_mut().insert(ConnectInfo(ip2));

        let diff_res = app.clone().oneshot(diff_ip_req).await.unwrap();
        assert_eq!(diff_res.status(), StatusCode::OK);
    }
}

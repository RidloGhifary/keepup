use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;
use std::time::Duration;

use reqwest::{redirect::Policy, Client, Response, Url};

/// Read `ALLOW_PRIVATE_TARGETS` from the environment (default: `false`).
pub fn env_allow_private_targets() -> bool {
    std::env::var("ALLOW_PRIVATE_TARGETS")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false)
}

/// Returns `true` if `ip` is link-local, cloud metadata, unspecified, or multicast.
/// These addresses are always blocked regardless of `ALLOW_PRIVATE_TARGETS`.
pub fn is_link_local_or_metadata(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.octets()[0] == 0
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_link_local_or_metadata(IpAddr::V4(mapped));
            }
            let segs = v6.segments();
            let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
            let is_aws_imds = v6 == Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254);
            v6.is_unspecified() || v6.is_multicast() || is_link_local || is_aws_imds
        }
    }
}

/// Returns `true` if `ip` is private, loopback, CGNAT, broadcast, or link-local/metadata.
pub fn is_private_or_loopback(ip: IpAddr) -> bool {
    if is_link_local_or_metadata(ip) {
        return true;
    }
    match ip {
        IpAddr::V4(v4) => {
            let oct = v4.octets();
            let is_cgnat = oct[0] == 100 && (oct[1] & 0b1100_0000) == 0b0100_0000;
            v4.is_loopback()
                || v4.is_private()
                || v4.is_broadcast()
                || v4 == Ipv4Addr::new(255, 255, 255, 255)
                || is_cgnat
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_private_or_loopback(IpAddr::V4(mapped));
            }
            let segs = v6.segments();
            let is_ula = (segs[0] & 0xfe00) == 0xfc00;
            v6.is_loopback() || is_ula
        }
    }
}

/// Check whether `ip` is permitted for outbound requests.
pub fn is_ip_allowed(ip: IpAddr, allow_private: bool) -> bool {
    if is_link_local_or_metadata(ip) {
        return false;
    }
    allow_private || !is_private_or_loopback(ip)
}

fn is_blocked_hostname(host: &str, allow_private: bool) -> bool {
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    if lower == "metadata.google.internal" || lower == "metadata.goog" {
        return true;
    }
    if !allow_private && (lower == "localhost" || lower.ends_with(".localhost")) {
        return true;
    }
    false
}

/// Synchronous URL validation for HTTP/HTTPS scheme, metadata/localhost hostnames, and literal IPs.
pub fn validate_http_url_static(raw_url: &str, allow_private: bool) -> Result<Url, String> {
    let trimmed = raw_url.trim();
    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid URL: {e}"))?;

    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(format!("Unsupported URL scheme '{other}' (expected http or https)")),
    }

    let host = parsed
        .host_str()
        .ok_or_else(|| "URL must contain a valid host".to_string())?;

    if is_blocked_hostname(host, allow_private) {
        return Err(format!("Target host '{host}' is blocked by SSRF policy"));
    }

    let bare_host = host.trim_matches(|c| c == '[' || c == ']');
    if let Ok(ip) = bare_host.parse::<IpAddr>() {
        if !is_ip_allowed(ip, allow_private) {
            return Err(format!("Target IP '{ip}' is blocked by SSRF policy"));
        }
    }

    Ok(parsed)
}

/// Async URL validation that also resolves DNS hostnames and verifies all returned IPs.
pub async fn validate_outbound_url(
    raw_url: &str,
    allow_private: bool,
    require_dns: bool,
) -> Result<Url, String> {
    let parsed = validate_http_url_static(raw_url, allow_private)?;
    let host = parsed.host_str().unwrap_or_default();
    let bare_host = host.trim_matches(|c| c == '[' || c == ']');

    if bare_host.parse::<IpAddr>().is_ok() {
        return Ok(parsed);
    }

    let port = parsed.port_or_known_default().unwrap_or(80);
    match tokio::time::timeout(
        Duration::from_secs(3),
        tokio::net::lookup_host((bare_host, port)),
    )
    .await
    {
        Ok(Ok(addrs)) => {
            let mut count = 0usize;
            for sa in addrs {
                count += 1;
                if !is_ip_allowed(sa.ip(), allow_private) {
                    return Err(format!(
                        "Resolved IP '{}' for host '{bare_host}' is blocked by SSRF policy",
                        sa.ip()
                    ));
                }
            }
            if count == 0 && require_dns {
                return Err(format!("DNS resolution returned no addresses for '{bare_host}'"));
            }
        }
        Ok(Err(e)) => {
            if require_dns {
                return Err(format!("DNS resolution failed for '{bare_host}': {e}"));
            }
        }
        Err(_) => {
            if require_dns {
                return Err(format!("DNS resolution timed out for '{bare_host}'"));
            }
        }
    }

    Ok(parsed)
}

/// Validate non-HTTP monitor targets (TCP/DNS/Ping/Expiry) against control chars, CLI flags, and SSRF IPs.
pub fn validate_host_target(raw: &str, allow_private: bool) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Target host cannot be empty".to_string());
    }
    if trimmed.starts_with('-') || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Target host contains invalid characters".to_string());
    }

    let mut host = trimmed;
    if let Some(pos) = host.find("://") {
        host = &host[pos + 3..];
    }
    if let Some(pos) = host.find('/') {
        host = &host[..pos];
    }
    if let Some(pos) = host.rfind('@') {
        host = &host[pos + 1..];
    }
    let bare_host = if host.starts_with('[') {
        host.strip_prefix('[')
            .and_then(|s| s.split(']').next())
            .unwrap_or(host)
    } else {
        host.split(':').next().unwrap_or(host)
    };

    if bare_host.is_empty() || bare_host.starts_with('-') {
        return Err("Target host is invalid".to_string());
    }
    if is_blocked_hostname(bare_host, allow_private) {
        return Err(format!("Target host '{bare_host}' is blocked by SSRF policy"));
    }
    if let Ok(ip) = bare_host.parse::<IpAddr>() {
        if !is_ip_allowed(ip, allow_private) {
            return Err(format!("Target IP '{ip}' is blocked by SSRF policy"));
        }
    }

    Ok(trimmed.to_string())
}

/// Redirect policy blocking hops to metadata/private/loopback targets (max 10 redirects).
pub fn redirect_policy(allow_private: bool) -> Policy {
    Policy::custom(move |attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("Too many redirects");
        }
        if let Err(reason) = validate_http_url_static(attempt.url().as_str(), allow_private) {
            return attempt.error(reason);
        }
        attempt.follow()
    })
}

/// Shared HTTP client for outbound webhook/channel notifications (10s timeout, redirects disabled).
pub fn webhook_http_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent("KeepUp-Webhook/1.0")
            .timeout(Duration::from_secs(10))
            .redirect(Policy::none())
            .build()
            .expect("Valid webhook HTTP client")
    })
}

/// Read an HTTP response body up to `max_bytes` to prevent OOM on unbounded streams.
pub async fn read_bounded_bytes(mut resp: Response, max_bytes: usize) -> Result<Vec<u8>, reqwest::Error> {
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        let remaining = max_bytes.saturating_sub(buf.len());
        if remaining == 0 {
            break;
        }
        let take = chunk.len().min(remaining);
        buf.extend_from_slice(&chunk[..take]);
        if buf.len() >= max_bytes {
            break;
        }
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ssrf_url_validation() {
        assert!(validate_http_url_static("http://169.254.169.254/latest/meta-data/", false).is_err());
        assert!(validate_http_url_static("http://169.254.169.254/latest/meta-data/", true).is_err());
        assert!(validate_http_url_static("http://127.0.0.1:8080/health", false).is_err());
        assert!(validate_http_url_static("http://[::1]:8080/health", false).is_err());
        assert!(validate_http_url_static("http://[::ffff:127.0.0.1]/", false).is_err());
        assert!(validate_http_url_static("http://10.0.0.5/api", false).is_err());
        assert!(validate_http_url_static("http://localhost:3000/", false).is_err());
        assert!(validate_http_url_static("http://metadata.google.internal/", false).is_err());
        assert!(validate_http_url_static("http://metadata.google.internal/", true).is_err());
        assert!(validate_http_url_static("https://example.com/health", false).is_ok());
        assert!(validate_http_url_static("http://127.0.0.1:8080/health", true).is_ok());
    }

    #[test]
    fn test_validate_host_target_blocks_flags_and_private_ips() {
        assert!(validate_host_target("-V", false).is_err());
        assert!(validate_host_target("example.com\r\nfoo", false).is_err());
        assert!(validate_host_target("169.254.169.254", false).is_err());
        assert!(validate_host_target("127.0.0.1", false).is_err());
        assert!(validate_host_target("127.0.0.1", true).is_ok());
        assert!(validate_host_target("example.com:443", false).is_ok());
        assert!(validate_host_target("[2606:4700:4700::1111]:443", false).is_ok());
    }
}

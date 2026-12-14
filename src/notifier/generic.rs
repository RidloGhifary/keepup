use reqwest::Client;
use serde_json::Value;

use super::AlertPayload;
use crate::checker::alerting::{format_generic_default, render_custom_template};

/// Deliver an alert to a generic webhook endpoint via HTTP POST.
///
/// Uses the provider's built-in default JSON formatter unless `use_default` is false
/// and a non-empty `custom_template` is provided.
pub async fn send(
    _client: &Client,
    webhook_url: &str,
    payload: &AlertPayload,
    use_default: bool,
    custom_template: Option<&str>,
) -> anyhow::Result<()> {
    let http = crate::net_guard::webhook_http_client();
    let resp = if use_default || custom_template.map_or(true, |t| t.trim().is_empty()) {
        let body = format_generic_default(payload);
        http.post(webhook_url)
            .json(&body)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("{}", e.without_url()))?
    } else {
        let rendered = render_custom_template(custom_template.unwrap(), payload);
        if let Ok(json_val) = serde_json::from_str::<Value>(&rendered) {
            http.post(webhook_url)
                .json(&json_val)
                .send()
                .await
                .map_err(|e| anyhow::anyhow!("{}", e.without_url()))?
        } else {
            http.post(webhook_url)
                .header("Content-Type", "application/json")
                .body(rendered)
                .send()
                .await
                .map_err(|e| anyhow::anyhow!("{}", e.without_url()))?
        }
    };

    if !resp.status().is_success() {
        let status = resp.status();
        anyhow::bail!("Generic webhook returned HTTP {}", status.as_u16());
    }

    Ok(())
}

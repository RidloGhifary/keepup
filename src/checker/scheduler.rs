use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use sqlx::SqlitePool;
use tokio::time;
use tracing::{error, info, warn};

use super::http::CheckResult;
use crate::notifier::AlertPayload;

// ── Row type for the monitors query ──────────────────────────────────────────

/// Lightweight projection of a monitor row – only the columns the scheduler
/// needs to execute a health check and evaluate the failure threshold.
#[derive(sqlx::FromRow, Clone)]
struct Monitor {
    id: String,
    name: String,
    url: String,
    #[allow(dead_code)]
    check_interval_secs: i32,
    timeout_secs: i32,
    max_retries: i32,
    last_status: String,
    down_since: Option<String>,
    #[sqlx(default)]
    pub check_domain_expiry: i32,
    #[sqlx(default)]
    #[allow(dead_code)]
    pub domain_warning_days: i32,
    pub domain_expires_at: Option<String>,
    pub domain_days_remaining: Option<i32>,
    pub last_domain_alert_days: Option<i32>,
    pub domain_last_checked_at: Option<String>,
    #[sqlx(default)]
    pub check_ssl: i32,
    #[sqlx(default)]
    pub ssl_warning_days: i32,
    pub ssl_expires_at: Option<String>,
    pub ssl_days_remaining: Option<i32>,
    pub ssl_last_checked_at: Option<String>,
    #[sqlx(default)]
    pub check_type: String,
    pub port: Option<i32>,
    pub dns_record_type: Option<String>,
    pub dns_expected_value: Option<String>,
    #[sqlx(default)]
    pub expiry_threshold_days: i32,
    #[sqlx(default)]
    pub ssl_issuer: Option<String>,
    #[sqlx(default)]
    pub ssl_serial_number: Option<String>,
    #[sqlx(default)]
    #[allow(dead_code)]
    pub ssl_signature_algorithm: Option<String>,
    #[sqlx(default)]
    #[allow(dead_code)]
    pub ssl_sans: Option<String>,
    #[sqlx(default)]
    #[allow(dead_code)]
    pub ssl_issued_at: Option<String>,
    #[sqlx(default)]
    pub caa_status: Option<String>,
    #[sqlx(default)]
    pub caa_details: Option<String>,
    #[sqlx(default)]
    pub current_consecutive_fails: i32,
    #[sqlx(default)]
    pub http_method: String,
    #[sqlx(default)]
    pub http_headers_json: Option<String>,
    #[sqlx(default)]
    pub http_body: Option<String>,
    #[sqlx(default)]
    pub expected_status_codes: String,
    #[sqlx(default)]
    pub response_keyword: Option<String>,
    #[sqlx(default)]
    pub keyword_match_mode: String,
    #[sqlx(default)]
    pub follow_redirects: i32,
    #[sqlx(default)]
    pub ignore_tls_errors: i32,
    #[sqlx(default)]
    pub degraded_threshold_ms: Option<i32>,
}

impl Monitor {
    fn http_options(&self) -> crate::checker::HttpOptions {
        crate::checker::HttpOptions {
            method: if self.http_method.is_empty() { "GET" } else { &self.http_method }.to_string(),
            headers_json: self.http_headers_json.clone(),
            body: self.http_body.clone(),
            expected_status_codes: if self.expected_status_codes.is_empty() { "200-299" } else { &self.expected_status_codes }.to_string(),
            response_keyword: self.response_keyword.clone(),
            keyword_match_mode: if self.keyword_match_mode.is_empty() { "contains" } else { &self.keyword_match_mode }.to_string(),
            follow_redirects: self.follow_redirects != 0,
            ignore_tls_errors: self.ignore_tls_errors != 0,
            degraded_threshold_ms: self.degraded_threshold_ms,
        }
    }
}

// ── In-memory per-monitor state ──────────────────────────────────────────────

/// Tracks the live health state for a single monitor across scheduler ticks.
#[derive(Debug, Clone)]
struct MonitorState {
    /// Current derived status (`"UP"` or `"DOWN"`).
    status: String,
    /// Running count of consecutive failed checks.
    consecutive_failures: i32,
    /// Timestamp of the most recent UP → DOWN or DOWN → UP transition.
    last_state_change: chrono::DateTime<Utc>,
}

impl Default for MonitorState {
    fn default() -> Self {
        Self {
            status: "UP".to_string(),
            consecutive_failures: 0,
            last_state_change: Utc::now(),
        }
    }
}

// ── Public entry point ───────────────────────────────────────────────────────

fn build_prev_state(monitor: &Monitor, states: &HashMap<String, MonitorState>) -> MonitorState {
    let last_change = monitor
        .down_since
        .as_deref()
        .and_then(|ds| chrono::DateTime::parse_from_rfc3339(ds).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .or_else(|| {
            states
                .get(&monitor.id)
                .filter(|s| s.status == monitor.last_status)
                .map(|s| s.last_state_change)
        })
        .unwrap_or_else(Utc::now);

    MonitorState {
        status: monitor.last_status.clone(),
        consecutive_failures: monitor.current_consecutive_fails,
        last_state_change: last_change,
    }
}

/// Run the health-check scheduler loop **forever**.
///
/// Every tick (1 s) the scheduler queries for active monitors whose last
/// check is older than their configured interval, spawns a check for each
/// one, evaluates the failure-threshold state machine, and dispatches
/// webhook alerts on state transitions.
///
/// Also listens on `reload_rx` broadcast channel to re-arm monitor checks
/// immediately upon edit/update.
pub async fn run_scheduler(
    read_pool: SqlitePool,
    write_pool: SqlitePool,
    client: Client,
    mut reload_rx: tokio::sync::broadcast::Receiver<String>,
    retention_days: u32,
    status_cache: crate::api::public::PublicStatusCache,
) {
    info!("Health-check scheduler started");

    // Spawn 12-hour background retention purge task
    let purge_pool = write_pool.clone();
    tokio::spawn(async move {
        let mut interval = time::interval(Duration::from_secs(12 * 3600));
        loop {
            interval.tick().await;
            tracing::info!(
                retention_days,
                "Running scheduled historical check_logs retention purge"
            );
            match crate::db::checks::purge_historical_check_logs(&purge_pool, retention_days, 500)
                .await
            {
                Ok(deleted) if deleted > 0 => {
                    tracing::info!(deleted, "Historical check_logs retention purge complete");
                }
                Ok(_) => {
                    tracing::debug!(
                        "Historical check_logs retention purge: no expired records found"
                    );
                }
                Err(e) => {
                    tracing::error!("Historical check_logs retention purge failed: {e}");
                }
            }
        }
    });

    // In-memory map: monitor_id → live state.
    let mut states: HashMap<String, MonitorState> = HashMap::new();
    let mut in_flight: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut join_set: tokio::task::JoinSet<(String, MonitorState, Option<AlertPayload>)> =
        tokio::task::JoinSet::new();

    let mut tick = time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);

    // Semaphore to enforce bounded concurrency for check execution (max 25 concurrent probes)
    let probe_semaphore = Arc::new(tokio::sync::Semaphore::new(25));

    loop {
        tokio::select! {
            _ = tick.tick() => {
                let monitors = match fetch_due_monitors(&read_pool).await {
                    Ok(m) => m,
                    Err(e) => {
                        error!("Failed to query due monitors: {e}");
                        continue;
                    }
                };

                for monitor in monitors {
                    if !in_flight.insert(monitor.id.clone()) {
                        continue;
                    }
                    let sem = probe_semaphore.clone();
                    let write_pool = write_pool.clone();
                    let client = client.clone();
                    let state = build_prev_state(&monitor, &states);

                    join_set.spawn(async move {
                        let _permit = sem.acquire_owned().await.ok();
                        let (new_state, alert) =
                            run_check_and_evaluate(&write_pool, &client, &monitor, &state).await;
                        (monitor.id, new_state, alert)
                    });
                }
            }
            Some(res) = join_set.join_next(), if !join_set.is_empty() => {
                match res {
                    Ok((monitor_id, new_state, alert)) => {
                        in_flight.remove(&monitor_id);
                        let prev_status = states.get(&monitor_id).map(|s| s.status.clone());
                        let status_changed = prev_status.as_deref() != Some(&new_state.status);

                        states.insert(monitor_id, new_state);

                        if status_changed {
                            status_cache.invalidate(None).await;
                        }

                        if let Some(payload) = alert {
                            let write_pool = write_pool.clone();
                            let client = client.clone();
                            tokio::spawn(async move {
                                crate::alerting::dispatch_alerts(&write_pool, &client, &payload).await;
                            });
                        }
                    }
                    Err(e) => {
                        error!("Error in concurrent monitor probe task: {e}");
                    }
                }
            }
            reload_res = reload_rx.recv() => {
                match reload_res {
                    Ok(monitor_id) if monitor_id == "__ALL__" => {
                        info!("Global reload signal received; queueing due monitors");
                        status_cache.invalidate(None).await;
                        if let Ok(monitors) = fetch_due_monitors(&read_pool).await {
                            for monitor in monitors {
                                if !in_flight.insert(monitor.id.clone()) {
                                    continue;
                                }
                                let sem = probe_semaphore.clone();
                                let write_pool = write_pool.clone();
                                let client = client.clone();
                                let state = build_prev_state(&monitor, &states);
                                join_set.spawn(async move {
                                    let _permit = sem.acquire_owned().await.ok();
                                    let (new_state, alert) =
                                        run_check_and_evaluate(&write_pool, &client, &monitor, &state).await;
                                    (monitor.id, new_state, alert)
                                });
                            }
                        }
                    }
                    Ok(monitor_id) => {
                        info!(monitor_id = %monitor_id, "Reload signal received; re-arming monitor check immediately");
                        status_cache.invalidate(None).await;
                        match fetch_monitor_by_id(&read_pool, &monitor_id).await {
                            Ok(Some(monitor)) => {
                                if in_flight.insert(monitor.id.clone()) {
                                    let sem = probe_semaphore.clone();
                                    let write_pool = write_pool.clone();
                                    let client = client.clone();
                                    let state = build_prev_state(&monitor, &states);
                                    join_set.spawn(async move {
                                        let _permit = sem.acquire_owned().await.ok();
                                        let (new_state, alert) =
                                            run_check_and_evaluate(&write_pool, &client, &monitor, &state).await;
                                        (monitor.id, new_state, alert)
                                    });
                                }
                            }
                            Ok(None) => {
                                states.remove(&monitor_id);
                            }
                            Err(e) => {
                                error!(monitor_id = %monitor_id, "Failed to fetch reloaded monitor: {e}");
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        warn!("Reload receiver lagged by {n} messages");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        info!("Reload broadcast channel closed; scheduler stopping reload listener");
                        break;
                    }
                }
            }
        }
    }
}

// ── Core check + state-machine logic ─────────────────────────────────────────

/// Run a single HTTP check, insert the log, evaluate the state machine,
/// and return the updated `MonitorState` plus an optional `AlertPayload`
/// when a transition has occurred.
async fn run_check_and_evaluate(
    pool: &SqlitePool,
    client: &Client,
    monitor: &Monitor,
    prev: &MonitorState,
) -> (MonitorState, Option<AlertPayload>) {
    // ── Check if monitor is in active maintenance window ────────────
    let in_maintenance = crate::db::maintenance::is_monitor_in_maintenance(pool, &monitor.id)
        .await
        .unwrap_or(false);

    let is_expiry = monitor.check_type == "expiry";
    let is_http = (monitor.check_type.is_empty() || monitor.check_type == "http") && !is_expiry;
    let timeout_secs = monitor.timeout_secs.clamp(1, 120) as u64;

    // Check RDAP domain & TLS expiration (reset on expiry monitors so stale DB values never mask failures).
    let mut domain_days: Option<i32> = if is_expiry {
        None
    } else {
        monitor.domain_days_remaining
    };
    let mut domain_expires: Option<String> = if is_expiry {
        None
    } else {
        monitor.domain_expires_at.clone()
    };
    let mut ssl_days: Option<i32> = if is_expiry {
        None
    } else {
        monitor.ssl_days_remaining
    };

    let mut ssl_issuer: Option<String> = monitor.ssl_issuer.clone();
    let mut ssl_serial_number: Option<String> = monitor.ssl_serial_number.clone();
    let mut caa_status: Option<String> = monitor.caa_status.clone();
    let mut caa_details: Option<String> = monitor.caa_details.clone();

    if is_expiry {
        let (ssl_res, domain_res) = tokio::join!(
            crate::checker::tls::check_ssl_expiration(&monitor.url, timeout_secs),
            crate::checker::domain::check_domain_expiration(client, &monitor.url)
        );

        match ssl_res {
            Ok(info) => {
                ssl_days = Some(info.days_remaining as i32);
                let caa_res = crate::checker::caa::inspect_caa_records(
                    &monitor.url,
                    info.issuer_cn.as_deref(),
                    info.issuer_org.as_deref(),
                    &info.issuer_full,
                    timeout_secs,
                )
                .await;

                let sans_str = if info.sans.is_empty() {
                    None
                } else {
                    Some(info.sans.join(", "))
                };
                ssl_issuer = Some(info.issuer_full.clone());
                ssl_serial_number = info.serial_number.clone();
                caa_status = Some(caa_res.status.clone());
                caa_details = Some(caa_res.details.clone());

                let _ = crate::db::monitors::update_ssl_and_caa(
                    pool,
                    &monitor.id,
                    Some(&info.expires_at),
                    Some(info.days_remaining as i32),
                    info.issued_at.as_deref(),
                    Some(&info.issuer_full),
                    info.serial_number.as_deref(),
                    info.signature_algorithm.as_deref(),
                    sans_str.as_deref(),
                    Some(&caa_res.status),
                    Some(&caa_res.details),
                )
                .await;
            }
            Err(e) => {
                warn!(monitor = %monitor.name, "Expiry monitor TLS check failed: {e}");
            }
        }

        match domain_res {
            Ok(info) => {
                domain_days = Some(info.days_remaining as i32);
                domain_expires = Some(info.expires_at.clone());
                let _ = crate::db::monitors::update_domain_expiry(
                    pool,
                    &monitor.id,
                    Some(&info.expires_at),
                    Some(info.days_remaining as i32),
                )
                .await;
            }
            Err(e) => {
                warn!(monitor = %monitor.name, "Expiry monitor domain check failed: {e}");
            }
        }
    }

    if is_http && monitor.check_domain_expiry == 1 {
        let needs_lookup = match &monitor.domain_last_checked_at {
            None => true,
            Some(last_str) => match chrono::DateTime::parse_from_rfc3339(last_str) {
                Ok(dt) => (Utc::now() - dt.with_timezone(&Utc)).num_hours() >= 12,
                Err(_) => true,
            },
        } || monitor.domain_expires_at.is_none();

        if needs_lookup {
            match crate::checker::domain::check_domain_expiration(client, &monitor.url).await {
                Ok(info) => {
                    domain_days = Some(info.days_remaining as i32);
                    domain_expires = Some(info.expires_at.clone());
                    if let Err(e) = crate::db::monitors::update_domain_expiry(
                        pool,
                        &monitor.id,
                        Some(&info.expires_at),
                        Some(info.days_remaining as i32),
                    )
                    .await
                    {
                        error!(monitor_id = %monitor.id, "Failed to update domain expiry in DB: {e}");
                    }
                }
                Err(e) => {
                    warn!(monitor = %monitor.name, "RDAP domain expiration check failed: {e}");
                }
            }
        } else if let Some(ref exp_str) = monitor.domain_expires_at {
            if let Ok((_, remaining)) =
                crate::checker::domain::calculate_days_remaining(exp_str, Utc::now())
            {
                domain_days = Some(remaining as i32);
            }
        }

        // Milestone Alert Suppression Tracking: only dispatch outside maintenance windows
        if !in_maintenance {
            if let Some(days) = domain_days {
                if days <= monitor.domain_warning_days {
                    let milestone = [0, 1, 3, 7, 14, 30]
                        .into_iter()
                        .find(|&m| days <= m && m <= monitor.domain_warning_days);

                    if let Some(m) = milestone {
                        if monitor.last_domain_alert_days != Some(m) {
                            info!(
                                monitor = %monitor.name,
                                days_remaining = days,
                                milestone = m,
                                "Domain expiration alert milestone reached; dispatching alert"
                            );

                            if let Err(e) = crate::db::monitors::update_domain_alert_milestone(
                                pool,
                                &monitor.id,
                                Some(m),
                            )
                            .await
                            {
                                error!(monitor_id = %monitor.id, "Failed to record domain alert milestone: {e}");
                            }

                            let pool_alert = pool.clone();
                            let client_alert = client.clone();
                            let alert_payload = AlertPayload {
                                monitor_id: Some(monitor.id.clone()),
                                monitor_name: monitor.name.clone(),
                                monitor_url: monitor.url.clone(),
                                new_status: "DOMAIN_EXPIRING_SOON".to_string(),
                                old_status: monitor.last_status.clone(),
                                http_status: None,
                                response_time_ms: None,
                                error_msg: Some(if days <= 0 {
                                    format!("Domain registration has expired ({days} days remaining)")
                                } else {
                                    format!("Domain registration expires in {days} day(s)")
                                }),
                                downtime_duration: None,
                                downtime_duration_secs: None,
                                timestamp: Utc::now().to_rfc3339(),
                                domain_days_remaining: Some(days as i64),
                                domain_expires_at: domain_expires.clone(),
                            };

                            tokio::spawn(async move {
                                crate::alerting::dispatch_alerts(
                                    &pool_alert,
                                    &client_alert,
                                    &alert_payload,
                                )
                                .await;
                            });
                        }
                    }
                } else if monitor.last_domain_alert_days.is_some() {
                    let _ = crate::db::monitors::update_domain_alert_milestone(pool, &monitor.id, None)
                        .await;
                }
            }
        }
    }

    // ── Check TLS / SSL certificate expiration if enabled ───────────
    if is_http && monitor.check_ssl == 1 {
        let needs_ssl_lookup = match &monitor.ssl_last_checked_at {
            None => true,
            Some(last_str) => match chrono::DateTime::parse_from_rfc3339(last_str) {
                Ok(dt) => (Utc::now() - dt.with_timezone(&Utc)).num_hours() >= 12,
                Err(_) => true,
            },
        } || monitor.ssl_expires_at.is_none();

        if needs_ssl_lookup {
            match crate::checker::tls::check_ssl_expiration(&monitor.url, 10).await {
                Ok(info) => {
                    ssl_days = Some(info.days_remaining as i32);
                    let caa_res = crate::checker::caa::inspect_caa_records(
                        &monitor.url,
                        info.issuer_cn.as_deref(),
                        info.issuer_org.as_deref(),
                        &info.issuer_full,
                        10,
                    )
                    .await;

                    let sans_str = if info.sans.is_empty() {
                        None
                    } else {
                        Some(info.sans.join(", "))
                    };
                    ssl_issuer = Some(info.issuer_full.clone());
                    ssl_serial_number = info.serial_number.clone();
                    caa_status = Some(caa_res.status.clone());
                    caa_details = Some(caa_res.details.clone());

                    if let Err(e) = crate::db::monitors::update_ssl_and_caa(
                        pool,
                        &monitor.id,
                        Some(&info.expires_at),
                        Some(info.days_remaining as i32),
                        info.issued_at.as_deref(),
                        Some(&info.issuer_full),
                        info.serial_number.as_deref(),
                        info.signature_algorithm.as_deref(),
                        sans_str.as_deref(),
                        Some(&caa_res.status),
                        Some(&caa_res.details),
                    )
                    .await
                    {
                        error!(monitor_id = %monitor.id, "Failed to update SSL expiry in DB: {e}");
                    }
                }
                Err(e) => {
                    warn!(monitor = %monitor.name, "TLS/SSL certificate check failed: {e}");
                }
            }
        }
    }

    let check_type_str = if monitor.check_type.is_empty() {
        "http"
    } else {
        &monitor.check_type
    };

    if in_maintenance {
        let http_options = monitor.http_options();
        let result = crate::checker::execute_probe(
            client,
            check_type_str,
            &monitor.url,
            monitor.port,
            monitor.dns_record_type.as_deref(),
            monitor.dns_expected_value.as_deref(),
            timeout_secs,
            Some(&http_options),
        )
        .await;

        // Persist check log with is_up = true (no SLA penalty) and error_msg = "MAINTENANCE"
        let maint_result = CheckResult {
            status_code: result.status_code,
            latency_ms: result.latency_ms,
            is_up: true,
            error_msg: Some("MAINTENANCE".to_string()),
        };
        if let Err(e) = insert_check_log(
            pool,
            &monitor.id,
            &maint_result,
            domain_days,
            ssl_days,
            ssl_issuer.as_deref(),
            ssl_serial_number.as_deref(),
            caa_status.as_deref(),
            caa_details.as_deref(),
        )
        .await
        {
            error!(monitor_id = %monitor.id, "Failed to insert check log during maintenance: {e}");
        }

        if prev.status != "MAINTENANCE" {
            info!(
                monitor = %monitor.name,
                "Entering planned maintenance window; suppressing alerts"
            );
            if let Err(e) =
                crate::db::monitors::update_monitor_status(pool, &monitor.id, "MAINTENANCE", None)
                    .await
            {
                error!(monitor_id = %monitor.id, "Failed to update monitor status to MAINTENANCE in DB: {e}");
            }
        }

        let mut next = prev.clone();
        next.status = "MAINTENANCE".to_string();
        next.consecutive_failures = 0;
        return (next, None);
    }

    let mut result = if is_expiry {
        let min_days = match (ssl_days, domain_days) {
            (Some(s), Some(d)) => Some(s.min(d)),
            (Some(s), None) => Some(s),
            (None, Some(d)) => Some(d),
            (None, None) => None,
        };

        match min_days {
            None => CheckResult {
                status_code: None,
                latency_ms: 0,
                is_up: false,
                error_msg: Some(
                    "TLS and Domain expiration lookup failed or unreachable".to_string(),
                ),
            },
            Some(days) if days <= 0 => CheckResult {
                status_code: None,
                latency_ms: 0,
                is_up: false,
                error_msg: Some(format!(
                    "Certificate or Domain registration has expired ({days} days remaining)"
                )),
            },
            Some(days) => CheckResult {
                status_code: Some(200),
                latency_ms: 0,
                is_up: true,
                error_msg: if caa_status.as_deref() == Some("MISMATCH") {
                    Some("CAA Security Violation: Active certificate issuer not authorized in DNS CAA policy".to_string())
                } else if days <= monitor.expiry_threshold_days {
                    Some(format!(
                        "Asset expiring in {days} day(s) (warning threshold: {}d)",
                        monitor.expiry_threshold_days
                    ))
                } else {
                    None
                },
            },
        }
    } else {
        let http_options = monitor.http_options();
        let mut r = crate::checker::execute_probe(
            client,
            check_type_str,
            &monitor.url,
            monitor.port,
            monitor.dns_record_type.as_deref(),
            monitor.dns_expected_value.as_deref(),
            timeout_secs,
            Some(&http_options),
        )
        .await;

        if caa_status.as_deref() == Some("MISMATCH") && r.error_msg.is_none() {
            r.error_msg = Some(
                "CAA Security Violation: Certificate issuer not authorized in DNS CAA policy"
                    .to_string(),
            );
        }

        r
    };

    // Persist the raw check result.
    if let Err(e) = insert_check_log(
        pool,
        &monitor.id,
        &result,
        domain_days,
        ssl_days,
        ssl_issuer.as_deref(),
        ssl_serial_number.as_deref(),
        caa_status.as_deref(),
        caa_details.as_deref(),
    )
    .await
    {
        error!(monitor_id = %monitor.id, "Failed to insert check log: {e}");
        return (prev.clone(), None);
    }

    // ── State-machine evaluation ─────────────────────────────────────

    let mut next = prev.clone();
    let min_days = match (ssl_days, domain_days) {
        (Some(s), Some(d)) => Some(s.min(d)),
        (Some(s), None) => Some(s),
        (None, Some(d)) => Some(d),
        (None, None) => None,
    };
    let ssl_expiring_soon = is_http
        && monitor.check_ssl == 1
        && ssl_days.is_some_and(|d| d <= monitor.ssl_warning_days);
    if ssl_expiring_soon && result.error_msg.is_none() {
        result.error_msg = Some(format!(
            "SSL certificate expiring in {} day(s) (warning threshold: {}d)",
            ssl_days.unwrap_or(0),
            monitor.ssl_warning_days
        ));
    }
    let is_degraded = (is_expiry
        && min_days
            .map(|d| d <= monitor.expiry_threshold_days)
            .unwrap_or(false))
        || ssl_expiring_soon
        || caa_status.as_deref() == Some("MISMATCH")
        || (result.is_up
            && check_type_str.eq_ignore_ascii_case("http")
            && monitor
                .degraded_threshold_ms
                .is_some_and(|threshold| result.latency_ms > i64::from(threshold)));

    if result.is_up {
        // Success → reset failure counter in memory and DB.
        let had_failures = next.consecutive_failures > 0 || monitor.current_consecutive_fails > 0;
        next.consecutive_failures = 0;
        if had_failures {
            if let Err(e) = crate::db::monitors::update_consecutive_fails(pool, &monitor.id, 0).await {
                error!(monitor_id = %monitor.id, "Failed to reset consecutive fails in DB: {e}");
            }
        }

        if is_degraded {
            if prev.status != "DEGRADED" {
                let now = Utc::now();
                let old_status = prev.status.clone();
                next.status = "DEGRADED".to_string();
                next.last_state_change = now;

                info!(
                    monitor = %monitor.name,
                    "State transition: {old_status} → DEGRADED (warning threshold reached)"
                );

                if let Err(e) =
                    crate::db::monitors::update_monitor_status(pool, &monitor.id, "DEGRADED", None)
                        .await
                {
                    error!(monitor_id = %monitor.id, "Failed to update monitor status in DB: {e}");
                }

                let payload = AlertPayload {
                    monitor_id: Some(monitor.id.clone()),
                    monitor_name: monitor.name.clone(),
                    monitor_url: monitor.url.clone(),
                    new_status: "DEGRADED".to_string(),
                    old_status,
                    http_status: result.status_code.map(|c| c as u16),
                    response_time_ms: Some(result.latency_ms as u64),
                    error_msg: result.error_msg.clone(),
                    downtime_duration: None,
                    downtime_duration_secs: None,
                    timestamp: now.to_rfc3339(),
                    domain_days_remaining: domain_days.map(|d| d as i64),
                    domain_expires_at: domain_expires.clone(),
                };

                return (next, Some(payload));
            }
        } else if prev.status == "DOWN" || prev.status == "DEGRADED" {
            // ▸ Transition: DOWN / DEGRADED → UP (resolved)
            let now = Utc::now();
            let old_status = prev.status.clone();
            let down_since_dt = monitor
                .down_since
                .as_deref()
                .and_then(|ds| chrono::DateTime::parse_from_rfc3339(ds).ok())
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or(prev.last_state_change);

            let downtime_seconds = (now - down_since_dt).num_seconds().max(0) as u64;
            let downtime = format_downtime_duration(downtime_seconds);
            next.status = "UP".to_string();
            next.last_state_change = now;

            info!(
                monitor = %monitor.name,
                "State transition: {old_status} → UP (resolved after {downtime})"
            );

            // Reset down_since to NULL and set last_status to UP in SQLite
            if let Err(e) =
                crate::db::monitors::update_monitor_status(pool, &monitor.id, "UP", None).await
            {
                error!(monitor_id = %monitor.id, "Failed to update monitor status in DB: {e}");
            }

            let is_prev_down = old_status == "DOWN";
            let payload = AlertPayload {
                monitor_id: Some(monitor.id.clone()),
                monitor_name: monitor.name.clone(),
                monitor_url: monitor.url.clone(),
                new_status: "UP".to_string(),
                old_status,
                http_status: result.status_code.map(|c| c as u16),
                response_time_ms: Some(result.latency_ms as u64),
                error_msg: None,
                downtime_duration: if is_prev_down { Some(downtime) } else { None },
                downtime_duration_secs: if is_prev_down {
                    Some(downtime_seconds)
                } else {
                    None
                },
                timestamp: now.to_rfc3339(),
                domain_days_remaining: domain_days.map(|d| d as i64),
                domain_expires_at: domain_expires.clone(),
            };

            return (next, Some(payload));
        } else if prev.status == "MAINTENANCE" {
            let now = Utc::now();
            next.status = "UP".to_string();
            next.last_state_change = now;

            info!(
                monitor = %monitor.name,
                "Exiting planned maintenance window -> UP"
            );

            if let Err(e) =
                crate::db::monitors::update_monitor_status(pool, &monitor.id, "UP", None).await
            {
                error!(monitor_id = %monitor.id, "Failed to update monitor status in DB: {e}");
            }

            return (next, None);
        }

        info!(
            monitor = %monitor.name,
            latency_ms = result.latency_ms,
            "Check OK"
        );
    } else {
        // Failure → increment counter in memory and DB.
        next.consecutive_failures += 1;

        if let Err(e) = crate::db::monitors::update_consecutive_fails(
            pool,
            &monitor.id,
            next.consecutive_failures,
        )
        .await
        {
            error!(
                monitor_id = %monitor.id,
                "Failed to update consecutive fails in DB: {e}"
            );
        }

        if next.consecutive_failures < monitor.max_retries {
            info!(
                monitor = %monitor.name,
                attempt = next.consecutive_failures,
                max_retries = monitor.max_retries,
                "Monitor {} failed check (Attempt {}/{}). Suppressing alert.",
                monitor.name,
                next.consecutive_failures,
                monitor.max_retries
            );
            return (next, None);
        }

        warn!(
            monitor = %monitor.name,
            failures = next.consecutive_failures,
            threshold = monitor.max_retries,
            error = ?result.error_msg,
            "Check FAILED (threshold reached)"
        );

        if (prev.status == "UP" || prev.status == "DEGRADED" || prev.status == "MAINTENANCE")
            && next.consecutive_failures >= monitor.max_retries
        {
            // ▸ Transition: UP/MAINTENANCE → DOWN
            let now = Utc::now();
            let now_rfc3339 = now.to_rfc3339();
            let old_status = prev.status.clone();
            next.status = "DOWN".to_string();
            next.last_state_change = now;

            info!(
                monitor = %monitor.name,
                "State transition: {old_status} → DOWN"
            );

            // Record last_status = "DOWN" and down_since in SQLite
            if let Err(e) = crate::db::monitors::update_monitor_status(
                pool,
                &monitor.id,
                "DOWN",
                Some(&now_rfc3339),
            )
            .await
            {
                error!(monitor_id = %monitor.id, "Failed to update monitor status in DB: {e}");
            }

            let payload = AlertPayload {
                monitor_id: Some(monitor.id.clone()),
                monitor_name: monitor.name.clone(),
                monitor_url: monitor.url.clone(),
                new_status: "DOWN".to_string(),
                old_status,
                http_status: result.status_code.map(|c| c as u16),
                response_time_ms: Some(result.latency_ms as u64),
                error_msg: result.error_msg.clone(),
                downtime_duration: None,
                downtime_duration_secs: None,
                timestamp: now_rfc3339,
                domain_days_remaining: domain_days.map(|d| d as i64),
                domain_expires_at: domain_expires,
            };

            return (next, Some(payload));
        }
    }

    (next, None)
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/// Fetch an active monitor by its id.
async fn fetch_monitor_by_id(pool: &SqlitePool, id: &str) -> Result<Option<Monitor>, sqlx::Error> {
    sqlx::query_as::<_, Monitor>(
        r#"
        SELECT m.id, m.name, m.url, m.check_interval_secs, m.timeout_secs, m.max_retries, m.last_status, m.down_since,
               m.check_domain_expiry, m.domain_warning_days, m.domain_expires_at, m.domain_days_remaining,
               m.last_domain_alert_days, m.domain_last_checked_at,
               m.check_ssl, m.ssl_warning_days, m.ssl_expires_at, m.ssl_days_remaining, m.ssl_last_checked_at,
               m.check_type, m.port, m.dns_record_type, m.dns_expected_value, m.expiry_threshold_days,
               m.ssl_issuer, m.ssl_serial_number, m.ssl_signature_algorithm, m.ssl_sans, m.ssl_issued_at,
               m.caa_status, m.caa_details, m.current_consecutive_fails,
               m.http_method, m.http_headers_json, m.http_body, m.expected_status_codes,
               m.response_keyword, m.keyword_match_mode, m.follow_redirects, m.ignore_tls_errors,
               m.degraded_threshold_ms
        FROM   monitors m
        WHERE  m.id = ? AND m.is_active = 1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Return every active monitor whose last recorded check is older than its
/// `check_interval_secs` (or that has never been checked).
///
/// For expiry monitors, a minimum checking interval of 12 hours (43200s) is enforced.
async fn fetch_due_monitors(pool: &SqlitePool) -> Result<Vec<Monitor>, sqlx::Error> {
    sqlx::query_as::<_, Monitor>(
        r#"
        SELECT m.id, m.name, m.url, m.check_interval_secs, m.timeout_secs, m.max_retries, m.last_status, m.down_since,
               m.check_domain_expiry, m.domain_warning_days, m.domain_expires_at, m.domain_days_remaining,
               m.last_domain_alert_days, m.domain_last_checked_at,
               m.check_ssl, m.ssl_warning_days, m.ssl_expires_at, m.ssl_days_remaining, m.ssl_last_checked_at,
               m.check_type, m.port, m.dns_record_type, m.dns_expected_value, m.expiry_threshold_days,
               m.ssl_issuer, m.ssl_serial_number, m.ssl_signature_algorithm, m.ssl_sans, m.ssl_issued_at,
               m.caa_status, m.caa_details, m.current_consecutive_fails,
               m.http_method, m.http_headers_json, m.http_body, m.expected_status_codes,
               m.response_keyword, m.keyword_match_mode, m.follow_redirects, m.ignore_tls_errors,
               m.degraded_threshold_ms
        FROM   monitors m
        WHERE  m.is_active = 1
          AND  NOT EXISTS (
                 SELECT 1
                 FROM   check_logs cl
                 WHERE  cl.monitor_id = m.id
                   AND  cl.checked_at > datetime('now', '-' || (CASE WHEN m.check_type = 'expiry' THEN MAX(m.check_interval_secs, 43200) ELSE m.check_interval_secs END) || ' seconds')
               )
        "#,
    )
    .fetch_all(pool)
    .await
}

/// Write a single check result into the `check_logs` table.
async fn insert_check_log(
    pool: &SqlitePool,
    monitor_id: &str,
    result: &CheckResult,
    domain_days_remaining: Option<i32>,
    ssl_days_remaining: Option<i32>,
    ssl_issuer: Option<&str>,
    ssl_serial_number: Option<&str>,
    caa_status: Option<&str>,
    caa_details: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO check_logs (
            monitor_id, status_code, latency_ms, response_time_ms, is_up, error_msg,
            checked_at, created_at, domain_days_remaining, ssl_days_remaining,
            ssl_issuer, ssl_serial_number, caa_status, caa_details
        )
        VALUES (?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(monitor_id)
    .bind(result.status_code)
    .bind(result.latency_ms)
    .bind(result.latency_ms)
    .bind(result.is_up as i32)
    .bind(&result.error_msg)
    .bind(domain_days_remaining)
    .bind(ssl_days_remaining)
    .bind(ssl_issuer)
    .bind(ssl_serial_number)
    .bind(caa_status)
    .bind(caa_details)
    .execute(pool)
    .await?;

    Ok(())
}

/// Format duration in seconds to compact form (e.g. "4m 12s", "45s", "1h 4m 12s").
pub fn format_downtime_duration(secs: u64) -> String {
    if secs >= 3600 {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        format!("{h}h {m}m {s}s")
    } else if secs >= 60 {
        let m = secs / 60;
        let s = secs % 60;
        format!("{m}m {s}s")
    } else {
        format!("{secs}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_downtime_duration() {
        assert_eq!(format_downtime_duration(0), "0s");
        assert_eq!(format_downtime_duration(45), "45s");
        assert_eq!(format_downtime_duration(60), "1m 0s");
        assert_eq!(format_downtime_duration(252), "4m 12s");
        assert_eq!(format_downtime_duration(3600), "1h 0m 0s");
        assert_eq!(format_downtime_duration(3665), "1h 1m 5s");
    }

    #[tokio::test]
    async fn test_maintenance_window_suppresses_alerts() {
        use chrono::Duration;
        use sqlx::sqlite::SqlitePoolOptions;

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();

        sqlx::migrate!("./migrations").run(&pool).await.unwrap();

        let monitor_id = "test-sched-maint-1";
        sqlx::query(
            "INSERT INTO monitors (id, name, url, check_interval_secs, timeout_secs, max_retries, is_active, is_public, last_status) \
             VALUES (?, 'Test Service', 'http://127.0.0.1:9', 60, 1, 1, 1, 1, 'UP')"
        )
        .bind(monitor_id)
        .execute(&pool)
        .await
        .unwrap();

        let now = Utc::now();
        let start = now - Duration::minutes(5);
        let end = now + Duration::hours(1);

        crate::db::maintenance::create_maintenance_window(
            &pool,
            crate::db::maintenance::CreateMaintenanceDto {
                title: "Scheduled DB Patching".to_string(),
                description: None,
                start_time: start.to_rfc3339(),
                end_time: end.to_rfc3339(),
                monitor_ids: vec![monitor_id.to_string()],
            },
        )
        .await
        .unwrap();

        let client = reqwest::Client::new();
        let monitor = Monitor {
            id: monitor_id.to_string(),
            name: "Test Service".to_string(),
            url: "http://127.0.0.1:9".to_string(), // Unreachable endpoint
            check_interval_secs: 60,
            timeout_secs: 1,
            max_retries: 1,
            last_status: "UP".to_string(),
            down_since: None,
            check_domain_expiry: 0,
            domain_warning_days: 30,
            domain_expires_at: None,
            domain_days_remaining: None,
            last_domain_alert_days: None,
            domain_last_checked_at: None,
            check_ssl: 0,
            ssl_warning_days: 30,
            ssl_expires_at: None,
            ssl_days_remaining: None,
            ssl_last_checked_at: None,
            check_type: "http".to_string(),
            port: None,
            dns_record_type: None,
            dns_expected_value: None,
            expiry_threshold_days: 30,
            ssl_issuer: None,
            ssl_serial_number: None,
            ssl_signature_algorithm: None,
            ssl_sans: None,
            ssl_issued_at: None,
            caa_status: None,
            caa_details: None,
            current_consecutive_fails: 0,
            http_method: "GET".to_string(),
            http_headers_json: None,
            http_body: None,
            expected_status_codes: "200-299".to_string(),
            response_keyword: None,
            keyword_match_mode: "contains".to_string(),
            follow_redirects: 1,
            ignore_tls_errors: 0,
            degraded_threshold_ms: None,
        };

        let prev = MonitorState {
            status: "UP".to_string(),
            consecutive_failures: 0,
            last_state_change: now,
        };

        let (new_state, alert) = run_check_and_evaluate(&pool, &client, &monitor, &prev).await;

        // Alerts must be suppressed (None)
        assert!(
            alert.is_none(),
            "Alert must be suppressed during maintenance"
        );
        // State must transition to MAINTENANCE
        assert_eq!(new_state.status, "MAINTENANCE");

        // Verify monitor's last_status in DB is updated to MAINTENANCE
        let updated_mon = fetch_monitor_by_id(&pool, monitor_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated_mon.last_status, "MAINTENANCE");

        // Check log must exist with is_up = 1 and error_msg = "MAINTENANCE"
        let log: (i32, Option<String>) = sqlx::query_as(
            "SELECT is_up, error_msg FROM check_logs WHERE monitor_id = ? ORDER BY id DESC LIMIT 1",
        )
        .bind(monitor_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            log.0, 1,
            "is_up should be 1 during maintenance to prevent SLA penalty"
        );
        assert_eq!(log.1.as_deref(), Some("MAINTENANCE"));
    }

    #[tokio::test]
    async fn test_domain_expiry_milestone_suppression() {
        use sqlx::sqlite::SqlitePoolOptions;

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();

        sqlx::migrate!("./migrations").run(&pool).await.unwrap();

        let monitor_id = "test-sched-domain-1";
        sqlx::query(
            "INSERT INTO monitors (id, name, url, check_interval_secs, timeout_secs, max_retries, is_active, is_public, last_status, check_domain_expiry, domain_warning_days, domain_days_remaining, domain_expires_at, last_domain_alert_days, domain_last_checked_at) \
             VALUES (?, 'Domain Test', 'http://127.0.0.1:9', 60, 1, 1, 1, 1, 'UP', 1, 30, 14, datetime('now', '+14 days'), NULL, datetime('now'))"
        )
        .bind(monitor_id)
        .execute(&pool)
        .await
        .unwrap();

        let client = reqwest::Client::new();
        let monitor = fetch_monitor_by_id(&pool, monitor_id)
            .await
            .unwrap()
            .unwrap();

        let prev = MonitorState {
            status: "UP".to_string(),
            consecutive_failures: 0,
            last_state_change: Utc::now(),
        };

        // First evaluation: 14 days remaining <= 30 warning threshold. Milestone 14 has not been alerted.
        let (_new_state, _alert) = run_check_and_evaluate(&pool, &client, &monitor, &prev).await;

        // DB should record last_domain_alert_days = 14
        let updated = fetch_monitor_by_id(&pool, monitor_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.last_domain_alert_days, Some(14));

        // Second evaluation with same monitor (milestone 14 already alerted):
        // Re-run evaluation: should NOT re-alert milestone 14 (suppressed)
        let (_new_state2, _alert2) = run_check_and_evaluate(&pool, &client, &updated, &prev).await;
        let updated2 = fetch_monitor_by_id(&pool, monitor_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated2.last_domain_alert_days, Some(14));
    }

    #[tokio::test]
    async fn test_consecutive_failures_threshold_and_suppression() {
        use sqlx::sqlite::SqlitePoolOptions;

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();

        sqlx::migrate!("./migrations").run(&pool).await.unwrap();

        let monitor_id = "test-sched-threshold-1";
        sqlx::query(
            "INSERT INTO monitors (id, name, url, check_interval_secs, timeout_secs, max_retries, is_active, is_public, last_status, current_consecutive_fails) \
             VALUES (?, 'Threshold Test', 'http://127.0.0.1:9', 60, 1, 3, 1, 1, 'UP', 0)"
        )
        .bind(monitor_id)
        .execute(&pool)
        .await
        .unwrap();

        let client = reqwest::Client::new();
        let monitor = fetch_monitor_by_id(&pool, monitor_id)
            .await
            .unwrap()
            .unwrap();

        let mut state = MonitorState {
            status: "UP".to_string(),
            consecutive_failures: 0,
            last_state_change: Utc::now(),
        };

        // Failure attempt 1 / 3: Alert must be suppressed, status remains UP
        let (s1, alert1) = run_check_and_evaluate(&pool, &client, &monitor, &state).await;
        assert!(alert1.is_none(), "Alert must be suppressed on attempt 1/3");
        assert_eq!(s1.status, "UP");
        assert_eq!(s1.consecutive_failures, 1);
        let m1 = fetch_monitor_by_id(&pool, monitor_id).await.unwrap().unwrap();
        assert_eq!(m1.current_consecutive_fails, 1);
        assert_eq!(m1.last_status, "UP");
        state = s1;

        // Failure attempt 2 / 3: Alert must be suppressed, status remains UP
        let (s2, alert2) = run_check_and_evaluate(&pool, &client, &m1, &state).await;
        assert!(alert2.is_none(), "Alert must be suppressed on attempt 2/3");
        assert_eq!(s2.status, "UP");
        assert_eq!(s2.consecutive_failures, 2);
        let m2 = fetch_monitor_by_id(&pool, monitor_id).await.unwrap().unwrap();
        assert_eq!(m2.current_consecutive_fails, 2);
        assert_eq!(m2.last_status, "UP");
        state = s2;

        // Failure attempt 3 / 3: Threshold reached! Transition to DOWN, dispatch DOWN alert
        let (s3, alert3) = run_check_and_evaluate(&pool, &client, &m2, &state).await;
        assert!(alert3.is_some(), "Alert must be emitted once threshold reached");
        let payload = alert3.unwrap();
        assert_eq!(payload.new_status, "DOWN");
        assert_eq!(s3.status, "DOWN");
        assert_eq!(s3.consecutive_failures, 3);
        let m3 = fetch_monitor_by_id(&pool, monitor_id).await.unwrap().unwrap();
        assert_eq!(m3.current_consecutive_fails, 3);
        assert_eq!(m3.last_status, "DOWN");
        assert!(m3.down_since.is_some());
        state = s3;

        // Recovery probe: spin up a local server and verify reset to UP
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let app = axum::Router::new().route("/health", axum::routing::get(|| async { "OK" }));
            axum::serve(listener, app).await.unwrap();
        });

        let mut m_healthy = m3;
        m_healthy.url = format!("http://127.0.0.1:{port}/health");

        let (s4, alert4) = run_check_and_evaluate(&pool, &client, &m_healthy, &state).await;
        assert!(alert4.is_some(), "Recovery alert must be dispatched on transition DOWN -> UP");
        let rec_payload = alert4.unwrap();
        assert_eq!(rec_payload.new_status, "UP");
        assert_eq!(rec_payload.old_status, "DOWN");
        assert_eq!(s4.status, "UP");
        assert_eq!(s4.consecutive_failures, 0);

        let m4 = fetch_monitor_by_id(&pool, monitor_id).await.unwrap().unwrap();
        assert_eq!(m4.current_consecutive_fails, 0);
        assert_eq!(m4.last_status, "UP");
        assert!(m4.down_since.is_none());
    }
}

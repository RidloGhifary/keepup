mod alerting;
mod api;
mod banner;
mod checker;
mod config;
mod db;
mod diagnostics;
mod error;
mod middleware;
mod net_guard;
mod notifier;
mod ui;

#[cfg(target_os = "linux")]
#[global_allocator]
static ALLOC: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

#[cfg(target_os = "linux")]
#[export_name = "malloc_conf"]
pub static MALLOC_CONF: &[u8] = b"prof:true,prof_active:true\0";

use std::sync::atomic::AtomicU64;
use std::sync::Arc;
use std::time::Duration;

use axum::http::{header, Method};
use clap::Parser;
use reqwest::Client;
use sqlx::SqlitePool;
use tokio::net::TcpListener;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tracing::info;
use tracing_subscriber::EnvFilter;

use crate::config::Config;

#[derive(Debug, Parser)]
#[command(name = "keepup", version, about = "Self-hosted uptime monitoring")]
struct Cli {
    /// Reset the local administrator password and exit.
    #[arg(long)]
    reset_password: bool,

    /// Set a password without prompting. Requires --reset-password.
    #[arg(long, value_name = "NEW_PASSWORD", requires = "reset_password")]
    password: Option<String>,
}

/// Shared application state threaded through Axum handlers.
#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub write_db: SqlitePool,
    pub config: Config,
    pub http_client: Client,
    pub reload_tx: tokio::sync::broadcast::Sender<String>,
    pub status_cache: crate::api::public::PublicStatusCache,
    pub session_epoch: Arc<AtomicU64>,
}

fn is_allowed_local_origin(origin: &str) -> bool {
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    let Some(host_port) = rest else {
        return false;
    };
    match host_port.split_once(':') {
        Some((host, port)) => {
            (host == "localhost" || host == "127.0.0.1")
                && !port.is_empty()
                && port.chars().all(|c| c.is_ascii_digit())
        }
        None => host_port == "localhost" || host_port == "127.0.0.1",
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Install ring crypto provider for rustls
    let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();

    // Load .env file (optional – not an error if missing).
    dotenvy::dotenv().ok();

    let cli = Cli::parse();

    // Load configuration before handling local maintenance commands.
    let config = Config::from_env();
    if cli.reset_password {
        reset_admin_password(&config, cli.password).await?;
        return Ok(());
    }

    // Initialise structured logging.
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,keepup=debug")),
        )
        .init();

    banner::print_banner(env!("CARGO_PKG_VERSION"), config.port, &config.database_url);
    info!(port = config.port, db = %config.database_url, "Starting KeepUp");

    // Initialise SQLite dual pools (read_pool: 10 conns, write_pool: 1 conn) and run migrations.
    let (read_pool, write_pool) = db::init_pools(&config.database_url).await?;
    db::run_migrations(&write_pool).await?;

    // Create broadcast channel for monitor reload notifications.
    let (reload_tx, reload_rx) = tokio::sync::broadcast::channel::<String>(100);

    // Build shared HTTP client for health checks (bounded timeout + SSRF redirect policy).
    let http_client = Client::builder()
        .user_agent("KeepUp-Monitor/1.0")
        .timeout(Duration::from_secs(30))
        .redirect(net_guard::redirect_policy(config.allow_private_targets))
        .build()?;

    let status_cache = crate::api::public::PublicStatusCache::default();
    let session_epoch = Arc::new(AtomicU64::new(
        api::auth::load_session_epoch(&read_pool).await,
    ));

    // Build shared state.
    let state = Arc::new(AppState {
        db: read_pool.clone(),
        write_db: write_pool.clone(),
        config: config.clone(),
        http_client: http_client.clone(),
        reload_tx,
        status_cache: status_cache.clone(),
        session_epoch,
    });

    // Spawn the background health-check scheduler with reload receiver.
    tokio::spawn(checker::scheduler::run_scheduler(
        read_pool,
        write_pool,
        http_client,
        reload_rx,
        config.data_retention_days,
        status_cache,
    ));

    // Configure CORS with credentials support for localhost and local origins.
    let cors = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::PATCH,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            header::ACCEPT,
            header::COOKIE,
        ])
        .allow_origin(AllowOrigin::predicate(|origin, _| {
            origin
                .to_str()
                .map(is_allowed_local_origin)
                .unwrap_or(false)
        }))
        .allow_credentials(true);

    // Build Axum router with explicit status routes, API routes and embedded UI fallback.
    let app = axum::Router::new()
        .route("/robots.txt", axum::routing::get(api::public::robots_txt))
        .route("/status", axum::routing::get(ui::status_page_handler))
        .route("/status/*path", axum::routing::get(ui::status_page_handler))
        .route("/badge/:id", axum::routing::get(api::public::badge))
        .merge(api::router(state.clone()))
        .fallback(ui::static_handler)
        .layer(tower_http::compression::CompressionLayer::new())
        .layer(cors)
        .with_state(state);

    // Bind and serve with connection info for client IP rate limiting.
    let addr = format!("0.0.0.0:{}", config.port);
    let listener = TcpListener::bind(&addr).await?;
    info!("Listening on {}", addr);
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;

    Ok(())
}

async fn reset_admin_password(config: &Config, provided_password: Option<String>) -> anyhow::Result<()> {
    let password = match provided_password {
        Some(password) => password,
        None => {
            let password = rpassword::prompt_password("New password: ")?;
            let confirmation = rpassword::prompt_password("Confirm new password: ")?;
            anyhow::ensure!(password == confirmation, "Passwords do not match.");
            password
        }
    };

    anyhow::ensure!(
        crate::api::auth::meets_password_minimum(&password),
        "Password must be at least {} characters long.",
        crate::api::auth::MIN_PASSWORD_LENGTH
    );

    let (read_pool, write_pool) = crate::db::init_pools(&config.database_url).await?;
    crate::db::run_migrations(&write_pool).await?;
    crate::api::auth::store_admin_password(&write_pool, &password).await?;
    read_pool.close().await;
    write_pool.close().await;

    println!("Administrator password updated successfully.");
    Ok(())
}

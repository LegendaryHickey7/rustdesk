mod auth;
mod db;
mod handlers;
mod relay;
mod websocket;
mod audit;
mod sessions;
mod settings;

use anyhow::Result;
use axum::{
    Router,
    routing::{get, post},
    Extension,
};
use rustdesk_common::{ServerConfig};
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tracing::{info, error};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "rustdesk_server=debug,tower_http=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    info!("Starting RustDesk Clone Server");

    // Load configuration
    let config = load_config()?;
    
    // Connect to database
    let db_pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await?;
    
    // Run migrations
    sqlx::migrate!("./migrations").run(&db_pool).await?;
    
    // Initialize shared state
    let state = Arc::new(AppState {
        config: config.clone(),
        db_pool: db_pool.clone(),
        session_manager: Arc::new(sessions::SessionManager::new()),
        relay_manager: Arc::new(relay::RelayManager::new(config.relay_servers.clone())),
        audit_logger: Arc::new(audit::AuditLogger::new(db_pool.clone())),
    });
    
    // Build router
    let app = Router::new()
        // Auth endpoints
        .route("/api/auth/login", post(handlers::auth::login))
        .route("/api/auth/logout", post(handlers::auth::logout))
        .route("/api/auth/register", post(handlers::auth::register))
        .route("/api/auth/verify-2fa", post(handlers::auth::verify_2fa))
        .route("/api/auth/enable-2fa", post(handlers::auth::enable_2fa))
        .route("/api/auth/disable-2fa", post(handlers::auth::disable_2fa))
        
        // User management
        .route("/api/users", get(handlers::users::list_users))
        .route("/api/users/:id", get(handlers::users::get_user))
        .route("/api/users/:id", post(handlers::users::update_user))
        .route("/api/users/:id", axum::routing::delete(handlers::users::delete_user))
        
        // Device management
        .route("/api/devices", get(handlers::devices::list_devices))
        .route("/api/devices/:id", get(handlers::devices::get_device))
        .route("/api/devices/:id/change-id", post(handlers::devices::change_device_id))
        
        // Address book
        .route("/api/address-book", get(handlers::address_book::list))
        .route("/api/address-book", post(handlers::address_book::add))
        .route("/api/address-book/:id", axum::routing::delete(handlers::address_book::remove))
        
        // Access control
        .route("/api/permissions", get(handlers::permissions::list))
        .route("/api/permissions", post(handlers::permissions::grant))
        .route("/api/permissions/:id", axum::routing::delete(handlers::permissions::revoke))
        
        // Settings
        .route("/api/settings", get(handlers::settings::get_settings))
        .route("/api/settings", post(handlers::settings::update_settings))
        
        // Audit log
        .route("/api/audit-log", get(handlers::audit::get_logs))
        
        // WebSocket endpoint
        .route("/ws", get(websocket::websocket_handler))
        
        // Web console static files
        .nest_service("/", tower_http::services::ServeDir::new("../web-console/dist"))
        
        .layer(CorsLayer::permissive())
        .layer(Extension(state.clone()));
    
    // Start WebSocket server
    let ws_state = state.clone();
    tokio::spawn(async move {
        if let Err(e) = websocket::start_websocket_server(ws_state, config.websocket_port).await {
            error!("WebSocket server error: {}", e);
        }
    });
    
    // Start relay server
    if config.enable_relay {
        let relay_state = state.clone();
        tokio::spawn(async move {
            if let Err(e) = relay::start_relay_server(relay_state, config.relay_port).await {
                error!("Relay server error: {}", e);
            }
        });
    }
    
    // Start HTTP server
    let addr = format!("{}:{}", config.host, config.port);
    info!("HTTP server listening on {}", addr);
    
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;
    
    Ok(())
}

pub struct AppState {
    pub config: ServerConfig,
    pub db_pool: sqlx::PgPool,
    pub session_manager: Arc<sessions::SessionManager>,
    pub relay_manager: Arc<relay::RelayManager>,
    pub audit_logger: Arc<audit::AuditLogger>,
}

fn load_config() -> Result<ServerConfig> {
    // Try to load from file, otherwise use defaults
    if let Ok(config_str) = std::fs::read_to_string("config.toml") {
        Ok(toml::from_str(&config_str)?)
    } else {
        Ok(ServerConfig::default())
    }
}
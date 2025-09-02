mod screen;
mod input;
mod connection;
mod config;

use clap::{Parser, Subcommand};
use anyhow::Result;
use tracing::{info, error};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Parser)]
#[command(name = "rustdesk-client")]
#[command(about = "RustDesk Clone Client", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Connect to a remote device
    Connect {
        /// Device ID to connect to
        device_id: String,
        /// Server address
        #[arg(short, long, default_value = "localhost:21117")]
        server: String,
    },
    /// Start in service mode (accept incoming connections)
    Service {
        /// Server address
        #[arg(short, long, default_value = "localhost:21117")]
        server: String,
    },
    /// Configure the client
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Show current configuration
    Show,
    /// Set a configuration value
    Set { key: String, value: String },
    /// Generate a new device ID
    GenerateId,
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "rustdesk_client=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Connect { device_id, server } => {
            info!("Connecting to device {} via {}", device_id, server);
            connection::connect_to_device(&device_id, &server).await?;
        }
        Commands::Service { server } => {
            info!("Starting service mode, connecting to {}", server);
            connection::start_service_mode(&server).await?;
        }
        Commands::Config { action } => {
            handle_config_command(action).await?;
        }
    }

    Ok(())
}

async fn handle_config_command(action: ConfigAction) -> Result<()> {
    match action {
        ConfigAction::Show => {
            let config = config::load_config()?;
            println!("Current configuration:");
            println!("{:#?}", config);
        }
        ConfigAction::Set { key, value } => {
            config::set_config_value(&key, &value)?;
            println!("Configuration updated: {} = {}", key, value);
        }
        ConfigAction::GenerateId => {
            let new_id = uuid::Uuid::new_v4().to_string();
            config::set_config_value("device_id", &new_id)?;
            println!("New device ID generated: {}", new_id);
        }
    }
    Ok(())
}
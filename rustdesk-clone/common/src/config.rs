use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    pub server_id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub websocket_port: u16,
    pub relay_port: u16,
    pub database_url: String,
    pub jwt_secret: String,
    pub max_connections: usize,
    pub enable_2fa: bool,
    pub enable_relay: bool,
    pub relay_servers: Vec<RelayServer>,
    pub centralized_settings: CentralizedSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelayServer {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub region: String,
    pub capacity: usize,
    pub priority: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CentralizedSettings {
    pub default_permissions: Vec<String>,
    pub allow_anonymous: bool,
    pub require_approval: bool,
    pub session_timeout: u64, // minutes
    pub max_file_size: u64, // bytes
    pub allowed_file_types: Vec<String>,
    pub video_quality: VideoQualitySettings,
    pub security_settings: SecuritySettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoQualitySettings {
    pub default_fps: u8,
    pub default_quality: u8,
    pub max_resolution: (u32, u32),
    pub enable_hardware_encoding: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecuritySettings {
    pub enable_encryption: bool,
    pub min_password_length: usize,
    pub require_special_chars: bool,
    pub password_expiry_days: Option<u32>,
    pub max_login_attempts: u32,
    pub lockout_duration: u32, // minutes
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientConfig {
    pub device_id: String,
    pub device_name: String,
    pub server_addresses: Vec<String>,
    pub auto_connect: bool,
    pub save_credentials: bool,
    pub proxy_settings: Option<ProxySettings>,
    pub display_settings: DisplaySettings,
    pub input_settings: InputSettings,
    pub custom_settings: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxySettings {
    pub proxy_type: ProxyType,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ProxyType {
    Http,
    Socks5,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplaySettings {
    pub capture_cursor: bool,
    pub show_remote_cursor: bool,
    pub view_only: bool,
    pub scale_mode: ScaleMode,
    pub color_depth: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ScaleMode {
    Original,
    Fit,
    Stretch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputSettings {
    pub swap_mouse_buttons: bool,
    pub keyboard_layout: String,
    pub hotkey_settings: HashMap<String, String>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            server_id: uuid::Uuid::new_v4().to_string(),
            name: "RustDesk Clone Server".to_string(),
            host: "0.0.0.0".to_string(),
            port: 21116,
            websocket_port: 21117,
            relay_port: 21118,
            database_url: "postgres://rustdesk:password@localhost/rustdesk".to_string(),
            jwt_secret: "change-me-please".to_string(),
            max_connections: 1000,
            enable_2fa: true,
            enable_relay: true,
            relay_servers: vec![],
            centralized_settings: CentralizedSettings::default(),
        }
    }
}

impl Default for CentralizedSettings {
    fn default() -> Self {
        Self {
            default_permissions: vec!["view".to_string(), "control".to_string()],
            allow_anonymous: false,
            require_approval: false,
            session_timeout: 30,
            max_file_size: 100 * 1024 * 1024, // 100MB
            allowed_file_types: vec![],
            video_quality: VideoQualitySettings::default(),
            security_settings: SecuritySettings::default(),
        }
    }
}

impl Default for VideoQualitySettings {
    fn default() -> Self {
        Self {
            default_fps: 30,
            default_quality: 80,
            max_resolution: (1920, 1080),
            enable_hardware_encoding: true,
        }
    }
}

impl Default for SecuritySettings {
    fn default() -> Self {
        Self {
            enable_encryption: true,
            min_password_length: 8,
            require_special_chars: true,
            password_expiry_days: None,
            max_login_attempts: 5,
            lockout_duration: 15,
        }
    }
}
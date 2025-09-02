use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};
use bytes::Bytes;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Message {
    // Connection messages
    Connect(ConnectMessage),
    Disconnect(DisconnectMessage),
    Ping(PingMessage),
    Pong(PongMessage),
    
    // Authentication
    Authenticate(AuthenticateMessage),
    AuthResult(AuthResultMessage),
    
    // Screen sharing
    ScreenData(ScreenDataMessage),
    ScreenRequest(ScreenRequestMessage),
    
    // Input control
    MouseMove(MouseMoveMessage),
    MouseClick(MouseClickMessage),
    KeyPress(KeyPressMessage),
    
    // File transfer
    FileTransferRequest(FileTransferRequest),
    FileTransferData(FileTransferData),
    FileTransferComplete(FileTransferComplete),
    
    // Clipboard
    ClipboardData(ClipboardDataMessage),
    
    // Audio/Video
    AudioData(AudioDataMessage),
    VideoSettings(VideoSettingsMessage),
    
    // Control
    PermissionRequest(PermissionRequestMessage),
    PermissionResponse(PermissionResponseMessage),
    
    // Relay
    RelayRequest(RelayRequestMessage),
    RelayResponse(RelayResponseMessage),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectMessage {
    pub device_id: String,
    pub device_name: String,
    pub os: String,
    pub version: String,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisconnectMessage {
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingMessage {
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PongMessage {
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthenticateMessage {
    pub token: String,
    pub device_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthResultMessage {
    pub success: bool,
    pub message: Option<String>,
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenDataMessage {
    pub frame_id: u64,
    pub timestamp: DateTime<Utc>,
    pub data: Bytes,
    pub width: u32,
    pub height: u32,
    pub format: ScreenFormat,
    pub compressed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ScreenFormat {
    Rgb,
    Rgba,
    Bgr,
    Bgra,
    H264,
    H265,
    Vp8,
    Vp9,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenRequestMessage {
    pub quality: u8,
    pub fps: u8,
    pub enable_compression: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MouseMoveMessage {
    pub x: i32,
    pub y: i32,
    pub relative: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MouseClickMessage {
    pub button: MouseButton,
    pub action: ClickAction,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClickAction {
    Press,
    Release,
    Click,
    DoubleClick,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyPressMessage {
    pub key: String,
    pub action: KeyAction,
    pub modifiers: Vec<KeyModifier>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum KeyAction {
    Press,
    Release,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum KeyModifier {
    Shift,
    Ctrl,
    Alt,
    Meta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTransferRequest {
    pub id: Uuid,
    pub filename: String,
    pub size: u64,
    pub checksum: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTransferData {
    pub id: Uuid,
    pub offset: u64,
    pub data: Bytes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTransferComplete {
    pub id: Uuid,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardDataMessage {
    pub format: ClipboardFormat,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClipboardFormat {
    Text,
    Html,
    Image,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDataMessage {
    pub timestamp: DateTime<Utc>,
    pub data: Bytes,
    pub format: AudioFormat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioFormat {
    pub channels: u16,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoSettingsMessage {
    pub width: u32,
    pub height: u32,
    pub fps: u8,
    pub bitrate: u32,
    pub codec: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionRequestMessage {
    pub from_device: String,
    pub to_device: String,
    pub requested_permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionResponseMessage {
    pub granted: bool,
    pub granted_permissions: Vec<String>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelayRequestMessage {
    pub from_device: String,
    pub to_device: String,
    pub relay_type: RelayType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RelayType {
    Direct,
    Relay,
    Auto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelayResponseMessage {
    pub relay_server: Option<String>,
    pub connection_token: String,
    pub expires_at: DateTime<Utc>,
}
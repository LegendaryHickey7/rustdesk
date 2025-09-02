use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use time::{OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct DeviceId(pub String);

impl DeviceId {
    pub fn random() -> Self {
        Self(Uuid::new_v4().to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct UserId(pub Uuid);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    pub id: Uuid,
    pub when: OffsetDateTime,
    pub actor: Option<UserId>,
    pub kind: String,
    pub details: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddressBookEntry {
    pub id: Uuid,
    pub owner: UserId,
    pub device_id: DeviceId,
    pub name: String,
    pub tags: Vec<String>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub allow_unlimited_connections: bool,
    pub enforce_2fa: bool,
    pub default_relay_urls: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            allow_unlimited_connections: true,
            enforce_2fa: true,
            default_relay_urls: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum WsSignal {
    RegisterClient { device_id: DeviceId, token: String },
    RequestConnect { from: DeviceId, to: DeviceId },
    Offer { from: DeviceId, to: DeviceId, sdp: String },
    Answer { from: DeviceId, to: DeviceId, sdp: String },
    Ice { from: DeviceId, to: DeviceId, candidate: String },
    Disconnect { device_id: DeviceId },
    Error { message: String },
    Pong,
    Ping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthLoginRequest {
    pub username: String,
    pub password: String,
    pub totp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthTokenResponse {
    pub token: String,
    pub user_id: UserId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwoFaSetupResponse {
    pub secret_base32: String,
    pub otpauth_url: String,
}

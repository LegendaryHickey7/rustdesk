use std::net::SocketAddr;

use axum::{http::StatusCode, response::IntoResponse, routing::{get, post}, Json, Router};
use axum::extract::ws::{WebSocketUpgrade, WebSocket};
use common::*;
use once_cell::sync::Lazy;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tokio::sync::broadcast;
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use tracing::{info};
use uuid::Uuid;
use argon2::{PasswordHasher, PasswordVerifier};
use argon2::password_hash::{SaltString, PasswordHash};

static STATE: Lazy<RwLock<AppState>> = Lazy::new(|| RwLock::new(AppState::default()));

#[derive(Default)]
struct AppState {
    users: HashMap<String, StoredUser>,
    tokens: HashMap<String, UserId>,
    settings: Settings,
    audit: Vec<AuditEvent>,
    address_book: HashMap<Uuid, AddressBookEntry>,
    live_clients: HashMap<DeviceId, broadcast::Sender<WsSignal>>, // per device broadcast
}

#[derive(Clone, Serialize, Deserialize)]
struct StoredUser {
    id: UserId,
    username: String,
    password_hash: String,
    totp_secret: Option<String>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().with_env_filter("info").init();

    // Seed a demo user
    {
        let mut s = STATE.write();
        s.users.insert("admin".into(), StoredUser { id: UserId(Uuid::new_v4()), username: "admin".into(), password_hash: argon2::Argon2::default().hash_password("admin".as_bytes(), &SaltString::generate(&mut rand::thread_rng())).unwrap().to_string(), totp_secret: None });
    }

    let app = Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .route("/api/login", post(login))
        .route("/api/2fa/setup", post(twofa_setup))
        .route("/api/2fa/verify", post(twofa_verify))
        .route("/api/settings", get(get_settings).post(set_settings))
        .route("/api/address_book", get(list_address).post(create_address))
        .route("/api/address_book/:id", get(get_address).delete(delete_address))
        .route("/api/audit", get(list_audit))
        .route("/ws", get(ws_handler))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let addr: SocketAddr = "0.0.0.0:8080".parse().unwrap();
    info!(?addr, "gateway listening");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn login(Json(req): Json<AuthLoginRequest>) -> Result<Json<AuthTokenResponse>, (StatusCode, Json<ApiError>)> {
    let mut state = STATE.write();
    let user_opt = state.users.get(&req.username).cloned();
    match user_opt {
        Some(user) => {
            let parsed = PasswordHash::new(&user.password_hash).unwrap();
            if argon2::Argon2::default().verify_password(req.password.as_bytes(), &parsed).is_ok() {
                // If 2FA enforced and secret exists, require totp
                if state.settings.enforce_2fa && user.totp_secret.is_some() {
                    if req.totp.is_none() { return Err((StatusCode::UNAUTHORIZED, Json(ApiError{ code: "TOTP_REQUIRED".into(), message: "2FA required".into()}))); }
                    let secret_base32 = user.totp_secret.clone().unwrap();
                    let secret = totp_rs::Secret::Encoded(secret_base32);
                    let totp = totp_rs::TOTP::new(totp_rs::Algorithm::SHA1, 6, 1, 30, secret.to_bytes().unwrap(), None, "remotedesk".to_string()).unwrap();
                    if !totp.check_current(&req.totp.clone().unwrap()).unwrap_or(false) {
                        return Err((StatusCode::UNAUTHORIZED, Json(ApiError{ code: "TOTP_INVALID".into(), message: "Invalid TOTP".into()})));
                    }
                }
                let token = uuid::Uuid::new_v4().to_string();
                state.tokens.insert(token.clone(), user.id.clone());
                let res = AuthTokenResponse { token, user_id: user.id.clone() };
                return Ok(axum::Json(res));
            }
            Err((StatusCode::UNAUTHORIZED, Json(ApiError{ code: "BAD_CREDENTIALS".into(), message: "Invalid username or password".into()})))
        }
        None => Err((StatusCode::UNAUTHORIZED, Json(ApiError{ code: "BAD_CREDENTIALS".into(), message: "Invalid username or password".into()})))
    }
}

#[derive(Deserialize)]
struct TokenBody { token: String }

async fn twofa_setup(Json(body): Json<TokenBody>) -> Result<Json<TwoFaSetupResponse>, (StatusCode, Json<ApiError>)> {
    let mut state = STATE.write();
    let Some(user_id) = state.tokens.get(&body.token).cloned() else {
        return Err((StatusCode::UNAUTHORIZED, Json(ApiError{ code: "TOKEN_INVALID".into(), message: "Invalid token".into()})));
    };
    use rand::RngCore;
    let mut secret_bytes = [0u8; 20];
    rand::thread_rng().fill_bytes(&mut secret_bytes);
    let secret = totp_rs::Secret::Raw(secret_bytes.to_vec());
    let secret_base32 = base32::encode(base32::Alphabet::Rfc4648 { padding: false }, &secret_bytes);
    let totp = totp_rs::TOTP::new(totp_rs::Algorithm::SHA1, 6, 1, 30, secret.to_bytes().unwrap(), None, "remotedesk".to_string()).unwrap();
    let otpauth_url = totp.get_url();
    // store temporary until verify
    for (_username, u) in state.users.iter_mut() {
        if u.id == user_id { u.totp_secret = Some(secret_base32.clone()); break; }
    }
    Ok(Json(TwoFaSetupResponse { secret_base32, otpauth_url }))
}

#[derive(Deserialize)]
struct TotpVerifyBody { token: String, totp: String }

#[derive(Serialize)]
struct VerifiedResponse { verified: bool }

async fn twofa_verify(Json(body): Json<TotpVerifyBody>) -> Result<Json<VerifiedResponse>, (StatusCode, Json<ApiError>)> {
    let state = STATE.read();
    let Some(user_id) = state.tokens.get(&body.token).cloned() else {
        return Err((StatusCode::UNAUTHORIZED, Json(ApiError{ code: "TOKEN_INVALID".into(), message: "Invalid token".into()})));
    };
    for (_username, u) in state.users.iter() {
        if u.id == user_id {
            if let Some(secret_base32) = &u.totp_secret {
                let secret = totp_rs::Secret::Encoded(secret_base32.clone());
                let totp = totp_rs::TOTP::new(totp_rs::Algorithm::SHA1, 6, 1, 30, secret.to_bytes().unwrap(), None, "remotedesk".to_string()).unwrap();
                if totp.check_current(&body.totp).unwrap_or(false) {
                    return Ok(Json(VerifiedResponse { verified: true }));
                }
            }
            break;
        }
    }
    Err((StatusCode::UNAUTHORIZED, Json(ApiError{ code: "TOTP_INVALID".into(), message: "Invalid TOTP".into()})))
}

async fn get_settings() -> impl IntoResponse {
    let state = STATE.read();
    Json(state.settings.clone())
}

async fn set_settings(Json(new_settings): Json<Settings>) -> impl IntoResponse {
    let mut state = STATE.write();
    state.settings = new_settings;
    (StatusCode::OK, Json(serde_json::json!({"ok": true})))
}

async fn list_address() -> impl IntoResponse {
    let state = STATE.read();
    let mut list: Vec<_> = state.address_book.values().cloned().collect();
    list.sort_by_key(|e| e.created_at);
    Json(list)
}

#[derive(Deserialize)]
struct CreateAddressBody { owner: uuid::Uuid, device_id: String, name: String, tags: Vec<String> }

async fn create_address(Json(body): Json<CreateAddressBody>) -> impl IntoResponse {
    let mut state = STATE.write();
    let entry = AddressBookEntry {
        id: uuid::Uuid::new_v4(),
        owner: UserId(body.owner),
        device_id: DeviceId(body.device_id),
        name: body.name,
        tags: body.tags,
        created_at: time::OffsetDateTime::now_utc(),
    };
    state.address_book.insert(entry.id, entry.clone());
    (StatusCode::CREATED, Json(entry))
}

async fn get_address(axum::extract::Path(id): axum::extract::Path<uuid::Uuid>) -> impl IntoResponse {
    let state = STATE.read();
    if let Some(e) = state.address_book.get(&id) { return Json(e.clone()).into_response(); }
    (StatusCode::NOT_FOUND, Json(ApiError{ code: "NOT_FOUND".into(), message: "Address not found".into()})).into_response()
}

async fn delete_address(axum::extract::Path(id): axum::extract::Path<uuid::Uuid>) -> impl IntoResponse {
    let mut state = STATE.write();
    if state.address_book.remove(&id).is_some() { return (StatusCode::NO_CONTENT, ()).into_response(); }
    (StatusCode::NOT_FOUND, Json(ApiError{ code: "NOT_FOUND".into(), message: "Address not found".into()})).into_response()
}

async fn list_audit() -> impl IntoResponse {
    let state = STATE.read();
    Json(state.audit.clone())
}

async fn ws_handler(ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(handle_ws)
}

async fn handle_ws(mut socket: WebSocket) {
    use axum::extract::ws::{Message};
    use futures_util::{SinkExt, StreamExt};
    let (sender, mut receiver) = socket.split();
    let (tx_out, mut rx_out) = tokio::sync::mpsc::unbounded_channel::<Message>();

    // forward outgoing
    tokio::spawn(async move {
        let mut sender = sender;
        while let Some(msg) = rx_out.recv().await {
            if sender.send(msg).await.is_err() { break; }
        }
    });

    let mut registered_device: Option<DeviceId> = None;

    while let Some(Ok(msg)) = receiver.next().await {
        match msg {
            Message::Text(txt) => {
                match serde_json::from_str::<WsSignal>(&txt) {
                    Ok(WsSignal::RegisterClient { device_id, .. }) => {
                        let (btx, _brx) = broadcast::channel::<WsSignal>(100);
                        STATE.write().live_clients.insert(device_id.clone(), btx.clone());
                        registered_device = Some(device_id);
                        // subscribe to this device's broadcast and forward to socket
                        let mut rx = btx.subscribe();
                        let tx_clone = tx_out.clone();
                        tokio::spawn(async move {
                            while let Ok(sig) = rx.recv().await {
                                let _ = tx_clone.send(Message::Text(serde_json::to_string(&sig).unwrap()));
                            }
                        });
                        let _ = tx_out.send(Message::Text(serde_json::to_string(&WsSignal::Pong).unwrap()));
                    }
                    Ok(WsSignal::RequestConnect { from, to }) => {
                        if let Some(target_tx) = STATE.read().live_clients.get(&to) {
                            let _ = target_tx.send(WsSignal::RequestConnect { from, to });
                        }
                    }
                    Ok(WsSignal::Offer { from, to, sdp }) => {
                        if let Some(target_tx) = STATE.read().live_clients.get(&to) {
                            let _ = target_tx.send(WsSignal::Offer { from, to, sdp });
                        }
                    }
                    Ok(WsSignal::Answer { from, to, sdp }) => {
                        if let Some(target_tx) = STATE.read().live_clients.get(&to) {
                            let _ = target_tx.send(WsSignal::Answer { from, to, sdp });
                        }
                    }
                    Ok(WsSignal::Ice { from, to, candidate }) => {
                        if let Some(target_tx) = STATE.read().live_clients.get(&to) {
                            let _ = target_tx.send(WsSignal::Ice { from, to, candidate });
                        }
                    }
                    Ok(WsSignal::Ping) => {
                        let _ = tx_out.send(Message::Text(serde_json::to_string(&WsSignal::Pong).unwrap()));
                    }
                    Ok(WsSignal::Pong) => {}
                    Ok(WsSignal::Disconnect { device_id }) => {
                        STATE.write().live_clients.remove(&device_id);
                    }
                    Ok(WsSignal::Error { .. }) | Err(_) => {
                        let _ = tx_out.send(Message::Text(serde_json::to_string(&WsSignal::Error { message: "bad message".into() }).unwrap()));
                    }
                }
            }
            Message::Close(_) => break,
            Message::Binary(_) | Message::Ping(_) | Message::Pong(_) => {}
        }
    }

    if let Some(d) = registered_device { STATE.write().live_clients.remove(&d); }
}


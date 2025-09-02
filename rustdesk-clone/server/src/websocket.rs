use axum::{
    extract::{ws::{Message, WebSocket, WebSocketUpgrade}, State, Query},
    response::Response,
};
use futures::{sink::SinkExt, stream::StreamExt};
use rustdesk_common::{Message as RustDeskMessage, ConnectMessage, DisconnectMessage};
use serde::Deserialize;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use crate::AppState;

#[derive(Deserialize)]
pub struct WsQuery {
    token: Option<String>,
    device_id: Option<String>,
}

pub async fn websocket_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    Query(query): Query<WsQuery>,
) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, state, query))
}

async fn handle_socket(socket: WebSocket, state: Arc<AppState>, query: WsQuery) {
    let session_id = Uuid::new_v4();
    let (mut sender, mut receiver) = socket.split();
    let (tx, mut rx) = mpsc::channel::<RustDeskMessage>(100);
    
    // Authenticate if token provided
    let user_id = if let Some(token) = &query.token {
        match state.auth_service.verify_token(token) {
            Ok(claims) => Some(Uuid::parse_str(&claims.sub).unwrap()),
            Err(e) => {
                warn!("WebSocket authentication failed: {}", e);
                let _ = sender.send(Message::Close(None)).await;
                return;
            }
        }
    } else {
        None
    };
    
    let device_id = query.device_id.unwrap_or_else(|| Uuid::new_v4().to_string());
    
    // Register connection
    state.session_manager.register_connection(
        session_id,
        device_id.clone(),
        user_id,
        tx.clone(),
    ).await;
    
    info!("WebSocket connection established: session_id={}, device_id={}", session_id, device_id);
    
    // Spawn task to forward messages from channel to WebSocket
    let mut send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            match serde_json::to_string(&msg) {
                Ok(text) => {
                    if sender.send(Message::Text(text)).await.is_err() {
                        break;
                    }
                }
                Err(e) => {
                    error!("Failed to serialize message: {}", e);
                }
            }
        }
    });
    
    // Handle incoming messages
    while let Some(msg) = receiver.next().await {
        match msg {
            Ok(Message::Text(text)) => {
                match serde_json::from_str::<RustDeskMessage>(&text) {
                    Ok(msg) => {
                        if let Err(e) = handle_message(
                            state.clone(),
                            session_id,
                            device_id.clone(),
                            user_id,
                            msg,
                        ).await {
                            error!("Error handling message: {}", e);
                        }
                    }
                    Err(e) => {
                        warn!("Failed to parse message: {}", e);
                    }
                }
            }
            Ok(Message::Binary(data)) => {
                debug!("Received binary data: {} bytes", data.len());
                // Handle binary messages (e.g., screen data)
            }
            Ok(Message::Close(_)) => {
                info!("WebSocket connection closed by client");
                break;
            }
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {
                // Axum handles ping/pong automatically
            }
            Err(e) => {
                error!("WebSocket error: {}", e);
                break;
            }
        }
    }
    
    // Cleanup
    send_task.abort();
    state.session_manager.unregister_connection(session_id).await;
    
    // Log disconnect
    state.audit_logger.log_event(
        user_id,
        "websocket_disconnect",
        &format!("Device {} disconnected", device_id),
    ).await;
    
    info!("WebSocket connection closed: session_id={}", session_id);
}

async fn handle_message(
    state: Arc<AppState>,
    session_id: Uuid,
    device_id: String,
    user_id: Option<Uuid>,
    message: RustDeskMessage,
) -> anyhow::Result<()> {
    use RustDeskMessage::*;
    
    match message {
        Connect(msg) => {
            handle_connect(state, session_id, device_id, user_id, msg).await?;
        }
        Disconnect(msg) => {
            handle_disconnect(state, session_id, device_id, user_id, msg).await?;
        }
        ScreenRequest(msg) => {
            handle_screen_request(state, session_id, device_id, user_id, msg).await?;
        }
        ScreenData(msg) => {
            handle_screen_data(state, session_id, device_id, user_id, msg).await?;
        }
        MouseMove(msg) | MouseClick(msg) | KeyPress(msg) => {
            handle_input_control(state, session_id, device_id, user_id, message).await?;
        }
        FileTransferRequest(msg) => {
            handle_file_transfer_request(state, session_id, device_id, user_id, msg).await?;
        }
        ClipboardData(msg) => {
            handle_clipboard_data(state, session_id, device_id, user_id, msg).await?;
        }
        PermissionRequest(msg) => {
            handle_permission_request(state, session_id, device_id, user_id, msg).await?;
        }
        RelayRequest(msg) => {
            handle_relay_request(state, session_id, device_id, user_id, msg).await?;
        }
        _ => {
            debug!("Unhandled message type");
        }
    }
    
    Ok(())
}

async fn handle_connect(
    state: Arc<AppState>,
    session_id: Uuid,
    device_id: String,
    user_id: Option<Uuid>,
    msg: ConnectMessage,
) -> anyhow::Result<()> {
    info!("Device connected: {} ({})", msg.device_name, msg.os);
    
    // Update device info in database
    state.db_pool.execute(
        "INSERT INTO devices (id, name, os, version, last_seen, user_id) 
         VALUES ($1, $2, $3, $4, NOW(), $5)
         ON CONFLICT (id) DO UPDATE SET 
            name = $2, os = $3, version = $4, last_seen = NOW()",
        &[&device_id, &msg.device_name, &msg.os, &msg.version, &user_id]
    ).await?;
    
    // Log connection
    state.audit_logger.log_event(
        user_id,
        "device_connect",
        &format!("Device {} connected from {}", msg.device_name, msg.os),
    ).await;
    
    Ok(())
}

async fn handle_disconnect(
    state: Arc<AppState>,
    session_id: Uuid,
    device_id: String,
    user_id: Option<Uuid>,
    msg: DisconnectMessage,
) -> anyhow::Result<()> {
    info!("Device disconnecting: {} - {}", device_id, msg.reason);
    
    state.audit_logger.log_event(
        user_id,
        "device_disconnect",
        &format!("Device {} disconnected: {}", device_id, msg.reason),
    ).await;
    
    Ok(())
}

async fn handle_screen_request(
    state: Arc<AppState>,
    session_id: Uuid,
    device_id: String,
    user_id: Option<Uuid>,
    msg: rustdesk_common::ScreenRequestMessage,
) -> anyhow::Result<()> {
    // Check permissions
    if !check_permission(&state, user_id, &device_id, "screen_share").await? {
        warn!("Screen share permission denied for device {}", device_id);
        return Ok(());
    }
    
    // Forward request to target device
    if let Some(target_session) = state.session_manager.find_session_by_device(&device_id).await {
        state.session_manager.send_to_session(
            target_session,
            RustDeskMessage::ScreenRequest(msg),
        ).await?;
    }
    
    Ok(())
}

async fn handle_screen_data(
    state: Arc<AppState>,
    session_id: Uuid,
    device_id: String,
    user_id: Option<Uuid>,
    msg: rustdesk_common::ScreenDataMessage,
) -> anyhow::Result<()> {
    // Forward screen data to all viewers
    let viewers = state.session_manager.get_viewers(&device_id).await;
    for viewer_session in viewers {
        state.session_manager.send_to_session(
            viewer_session,
            RustDeskMessage::ScreenData(msg.clone()),
        ).await?;
    }
    
    Ok(())
}

async fn handle_input_control(
    state: Arc<AppState>,
    session_id: Uuid,
    device_id: String,
    user_id: Option<Uuid>,
    message: RustDeskMessage,
) -> anyhow::Result<()> {
    // Check permissions
    if !check_permission(&state, user_id, &device_id, "remote_control").await? {
        warn!("Remote control permission denied for device {}", device_id);
        return Ok(());
    }
    
    // Forward input to controlled device
    if let Some(controlled_device) = state.session_manager.get_controlled_device(&session_id).await {
        if let Some(target_session) = state.session_manager.find_session_by_device(&controlled_device).await {
            state.session_manager.send_to_session(target_session, message).await?;
        }
    }
    
    Ok(())
}

async fn handle_file_transfer_request(
    state: Arc<AppState>,
    session_id: Uuid,
    device_id: String,
    user_id: Option<Uuid>,
    msg: rustdesk_common::FileTransferRequest,
) -> anyhow::Result<()> {
    // Check permissions
    if !check_permission(&state, user_id, &device_id, "file_transfer").await? {
        warn!("File transfer permission denied for device {}", device_id);
        return Ok(());
    }
    
    // Check file size limit
    let settings = &state.config.centralized_settings;
    if msg.size > settings.max_file_size {
        warn!("File size {} exceeds limit {}", msg.size, settings.max_file_size);
        return Ok(());
    }
    
    // Log file transfer
    state.audit_logger.log_event(
        user_id,
        "file_transfer_start",
        &format!("File transfer started: {} ({} bytes)", msg.filename, msg.size),
    ).await;
    
    // Forward request
    if let Some(target_device) = state.session_manager.get_controlled_device(&session_id).await {
        if let Some(target_session) = state.session_manager.find_session_by_device(&target_device).await {
            state.session_manager.send_to_session(
                target_session,
                RustDeskMessage::FileTransferRequest(msg),
            ).await?;
        }
    }
    
    Ok(())
}

async fn handle_clipboard_data(
    state: Arc<AppState>,
    session_id: Uuid,
    device_id: String,
    user_id: Option<Uuid>,
    msg: rustdesk_common::ClipboardDataMessage,
) -> anyhow::Result<()> {
    // Forward clipboard data between connected devices
    if let Some(target_device) = state.session_manager.get_controlled_device(&session_id).await {
        if let Some(target_session) = state.session_manager.find_session_by_device(&target_device).await {
            state.session_manager.send_to_session(
                target_session,
                RustDeskMessage::ClipboardData(msg),
            ).await?;
        }
    }
    
    Ok(())
}

async fn handle_permission_request(
    state: Arc<AppState>,
    session_id: Uuid,
    device_id: String,
    user_id: Option<Uuid>,
    msg: rustdesk_common::PermissionRequestMessage,
) -> anyhow::Result<()> {
    // Check if user has permission to grant permissions
    if let Some(uid) = user_id {
        // Store permission request for approval
        state.db_pool.execute(
            "INSERT INTO permission_requests (id, from_device, to_device, requested_permissions, status, created_at)
             VALUES ($1, $2, $3, $4, 'pending', NOW())",
            &[&Uuid::new_v4(), &msg.from_device, &msg.to_device, &msg.requested_permissions]
        ).await?;
        
        // Notify target device about permission request
        if let Some(target_session) = state.session_manager.find_session_by_device(&msg.to_device).await {
            state.session_manager.send_to_session(
                target_session,
                RustDeskMessage::PermissionRequest(msg),
            ).await?;
        }
    }
    
    Ok(())
}

async fn handle_relay_request(
    state: Arc<AppState>,
    session_id: Uuid,
    device_id: String,
    user_id: Option<Uuid>,
    msg: rustdesk_common::RelayRequestMessage,
) -> anyhow::Result<()> {
    // Select best relay server based on location and load
    let relay_server = state.relay_manager.select_relay_server(&msg.from_device, &msg.to_device).await?;
    
    // Generate connection token
    let connection_token = Uuid::new_v4().to_string();
    
    // Store relay session
    state.relay_manager.create_relay_session(
        connection_token.clone(),
        msg.from_device.clone(),
        msg.to_device.clone(),
        relay_server.clone(),
    ).await?;
    
    // Send response
    let response = rustdesk_common::RelayResponseMessage {
        relay_server: Some(relay_server),
        connection_token,
        expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
    };
    
    state.session_manager.send_to_session(
        session_id,
        RustDeskMessage::RelayResponse(response),
    ).await?;
    
    Ok(())
}

async fn check_permission(
    state: &Arc<AppState>,
    user_id: Option<Uuid>,
    device_id: &str,
    permission: &str,
) -> anyhow::Result<bool> {
    if let Some(uid) = user_id {
        // Check user permissions in database
        let result = state.db_pool.query_one(
            "SELECT COUNT(*) FROM permissions 
             WHERE user_id = $1 AND device_id = $2 AND permission_type = $3 
             AND (expires_at IS NULL OR expires_at > NOW())",
            &[&uid, &device_id, &permission]
        ).await?;
        
        let count: i64 = result.get(0);
        Ok(count > 0)
    } else {
        // Check if anonymous access is allowed
        Ok(state.config.centralized_settings.allow_anonymous)
    }
}

pub async fn start_websocket_server(
    state: Arc<AppState>,
    port: u16,
) -> anyhow::Result<()> {
    info!("Starting WebSocket server on port {}", port);
    
    // WebSocket server is handled by the main HTTP server
    // This function can be used for additional WebSocket-specific setup
    
    Ok(())
}
use rustdesk_common::{RelayServer, Message};
use std::sync::Arc;
use tokio::net::{TcpListener, TcpStream};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use dashmap::DashMap;
use uuid::Uuid;
use tracing::{info, error, warn, debug};
use anyhow::Result;

pub struct RelayManager {
    relay_servers: Vec<RelayServer>,
    active_sessions: Arc<DashMap<String, RelaySession>>,
}

#[derive(Clone)]
pub struct RelaySession {
    pub token: String,
    pub from_device: String,
    pub to_device: String,
    pub relay_server: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

impl RelayManager {
    pub fn new(relay_servers: Vec<RelayServer>) -> Self {
        Self {
            relay_servers,
            active_sessions: Arc::new(DashMap::new()),
        }
    }
    
    pub async fn select_relay_server(
        &self,
        from_device: &str,
        to_device: &str,
    ) -> Result<String> {
        // Simple load balancing: select relay with lowest current load
        // In production, you'd consider geographic location, latency, etc.
        
        if self.relay_servers.is_empty() {
            return Err(anyhow::anyhow!("No relay servers available"));
        }
        
        // For now, just pick the first available relay
        let relay = &self.relay_servers[0];
        Ok(format!("{}:{}", relay.host, relay.port))
    }
    
    pub async fn create_relay_session(
        &self,
        token: String,
        from_device: String,
        to_device: String,
        relay_server: String,
    ) -> Result<()> {
        let session = RelaySession {
            token: token.clone(),
            from_device,
            to_device,
            relay_server,
            created_at: chrono::Utc::now(),
            expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
        };
        
        self.active_sessions.insert(token, session);
        Ok(())
    }
    
    pub async fn get_relay_session(&self, token: &str) -> Option<RelaySession> {
        self.active_sessions.get(token).map(|s| s.clone())
    }
    
    pub async fn cleanup_expired_sessions(&self) {
        let now = chrono::Utc::now();
        let mut to_remove = Vec::new();
        
        for session in self.active_sessions.iter() {
            if session.expires_at < now {
                to_remove.push(session.token.clone());
            }
        }
        
        for token in to_remove {
            self.active_sessions.remove(&token);
            debug!("Removed expired relay session: {}", token);
        }
    }
}

pub async fn start_relay_server(
    state: Arc<crate::AppState>,
    port: u16,
) -> Result<()> {
    let addr = format!("0.0.0.0:{}", port);
    let listener = TcpListener::bind(&addr).await?;
    
    info!("Relay server listening on {}", addr);
    
    // Start cleanup task
    let relay_manager = state.relay_manager.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(300)); // 5 minutes
        loop {
            interval.tick().await;
            relay_manager.cleanup_expired_sessions().await;
        }
    });
    
    loop {
        let (stream, addr) = listener.accept().await?;
        let state = state.clone();
        
        tokio::spawn(async move {
            if let Err(e) = handle_relay_connection(stream, addr, state).await {
                error!("Relay connection error from {}: {}", addr, e);
            }
        });
    }
}

async fn handle_relay_connection(
    mut stream: TcpStream,
    addr: std::net::SocketAddr,
    state: Arc<crate::AppState>,
) -> Result<()> {
    info!("New relay connection from {}", addr);
    
    // Read connection token
    let mut token_buf = [0u8; 36]; // UUID length
    stream.read_exact(&mut token_buf).await?;
    let token = String::from_utf8_lossy(&token_buf).to_string();
    
    // Verify relay session
    let session = state.relay_manager.get_relay_session(&token).await
        .ok_or_else(|| anyhow::anyhow!("Invalid relay token"))?;
    
    // Check if session is expired
    if session.expires_at < chrono::Utc::now() {
        return Err(anyhow::anyhow!("Relay session expired"));
    }
    
    // Determine if this is the source or destination
    let mut device_type_buf = [0u8; 1];
    stream.read_exact(&mut device_type_buf).await?;
    let is_source = device_type_buf[0] == 0;
    
    let device_id = if is_source {
        session.from_device.clone()
    } else {
        session.to_device.clone()
    };
    
    info!("Relay connection established for device {} ({})", 
        device_id, 
        if is_source { "source" } else { "destination" }
    );
    
    // Log relay connection
    state.audit_logger.log_event(
        None,
        "relay_connection",
        &format!("Relay connection from {} for session {}", device_id, token),
    ).await;
    
    // Handle relay traffic
    if is_source {
        handle_relay_source(stream, session, state).await?;
    } else {
        handle_relay_destination(stream, session, state).await?;
    }
    
    Ok(())
}

async fn handle_relay_source(
    mut stream: TcpStream,
    session: RelaySession,
    state: Arc<crate::AppState>,
) -> Result<()> {
    // Wait for destination to connect
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(100);
    
    // Store sender for this relay session
    state.relay_manager.active_sessions.alter(&session.token, |_, mut s| {
        // In a real implementation, you'd store the sender in the session
        s
    });
    
    // Read from source and queue for destination
    let mut buffer = vec![0u8; 65536];
    loop {
        let n = stream.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        
        // In a real implementation, you'd send this to the destination
        debug!("Relaying {} bytes from source", n);
    }
    
    Ok(())
}

async fn handle_relay_destination(
    mut stream: TcpStream,
    session: RelaySession,
    state: Arc<crate::AppState>,
) -> Result<()> {
    // Connect to source's queue
    // In a real implementation, you'd retrieve the sender from the session
    
    // Write queued data to destination
    let mut buffer = vec![0u8; 65536];
    loop {
        let n = stream.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        
        // In a real implementation, you'd receive from the source
        debug!("Relaying {} bytes to destination", n);
    }
    
    Ok(())
}

// Relay protocol implementation
pub mod protocol {
    use bytes::{Bytes, BytesMut, BufMut};
    use tokio::io::{AsyncRead, AsyncWrite, AsyncReadExt, AsyncWriteExt};
    
    #[derive(Debug, Clone)]
    pub enum RelayMessage {
        Connect { token: String, device_type: DeviceType },
        Data { data: Bytes },
        Ping,
        Pong,
        Disconnect,
    }
    
    #[derive(Debug, Clone, Copy)]
    pub enum DeviceType {
        Source,
        Destination,
    }
    
    pub async fn read_message<R: AsyncRead + Unpin>(
        reader: &mut R,
    ) -> std::io::Result<RelayMessage> {
        let msg_type = reader.read_u8().await?;
        
        match msg_type {
            0 => {
                // Connect
                let mut token_buf = [0u8; 36];
                reader.read_exact(&mut token_buf).await?;
                let token = String::from_utf8_lossy(&token_buf).to_string();
                
                let device_type = match reader.read_u8().await? {
                    0 => DeviceType::Source,
                    1 => DeviceType::Destination,
                    _ => return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "Invalid device type",
                    )),
                };
                
                Ok(RelayMessage::Connect { token, device_type })
            }
            1 => {
                // Data
                let len = reader.read_u32().await? as usize;
                let mut data = vec![0u8; len];
                reader.read_exact(&mut data).await?;
                Ok(RelayMessage::Data { data: data.into() })
            }
            2 => Ok(RelayMessage::Ping),
            3 => Ok(RelayMessage::Pong),
            4 => Ok(RelayMessage::Disconnect),
            _ => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Invalid message type",
            )),
        }
    }
    
    pub async fn write_message<W: AsyncWrite + Unpin>(
        writer: &mut W,
        message: &RelayMessage,
    ) -> std::io::Result<()> {
        match message {
            RelayMessage::Connect { token, device_type } => {
                writer.write_u8(0).await?;
                writer.write_all(token.as_bytes()).await?;
                writer.write_u8(match device_type {
                    DeviceType::Source => 0,
                    DeviceType::Destination => 1,
                }).await?;
            }
            RelayMessage::Data { data } => {
                writer.write_u8(1).await?;
                writer.write_u32(data.len() as u32).await?;
                writer.write_all(data).await?;
            }
            RelayMessage::Ping => {
                writer.write_u8(2).await?;
            }
            RelayMessage::Pong => {
                writer.write_u8(3).await?;
            }
            RelayMessage::Disconnect => {
                writer.write_u8(4).await?;
            }
        }
        
        writer.flush().await?;
        Ok(())
    }
}
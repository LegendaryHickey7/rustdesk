use dashmap::DashMap;
use rustdesk_common::Message;
use std::sync::Arc;
use tokio::sync::mpsc;
use uuid::Uuid;
use tracing::{debug, info, warn};

pub struct Session {
    pub id: Uuid,
    pub device_id: String,
    pub user_id: Option<Uuid>,
    pub tx: mpsc::Sender<Message>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub last_activity: chrono::DateTime<chrono::Utc>,
}

pub struct SessionManager {
    sessions: Arc<DashMap<Uuid, Session>>,
    device_sessions: Arc<DashMap<String, Vec<Uuid>>>,
    user_sessions: Arc<DashMap<Uuid, Vec<Uuid>>>,
    controlled_devices: Arc<DashMap<Uuid, String>>, // session_id -> controlled_device_id
    viewers: Arc<DashMap<String, Vec<Uuid>>>, // device_id -> viewer_session_ids
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(DashMap::new()),
            device_sessions: Arc::new(DashMap::new()),
            user_sessions: Arc::new(DashMap::new()),
            controlled_devices: Arc::new(DashMap::new()),
            viewers: Arc::new(DashMap::new()),
        }
    }
    
    pub async fn register_connection(
        &self,
        session_id: Uuid,
        device_id: String,
        user_id: Option<Uuid>,
        tx: mpsc::Sender<Message>,
    ) {
        let now = chrono::Utc::now();
        let session = Session {
            id: session_id,
            device_id: device_id.clone(),
            user_id,
            tx,
            created_at: now,
            last_activity: now,
        };
        
        self.sessions.insert(session_id, session);
        
        // Update device sessions
        self.device_sessions
            .entry(device_id.clone())
            .or_insert_with(Vec::new)
            .push(session_id);
        
        // Update user sessions
        if let Some(uid) = user_id {
            self.user_sessions
                .entry(uid)
                .or_insert_with(Vec::new)
                .push(session_id);
        }
        
        info!("Session registered: {} for device {}", session_id, device_id);
    }
    
    pub async fn unregister_connection(&self, session_id: Uuid) {
        if let Some((_, session)) = self.sessions.remove(&session_id) {
            // Remove from device sessions
            if let Some(mut sessions) = self.device_sessions.get_mut(&session.device_id) {
                sessions.retain(|&id| id != session_id);
                if sessions.is_empty() {
                    drop(sessions);
                    self.device_sessions.remove(&session.device_id);
                }
            }
            
            // Remove from user sessions
            if let Some(user_id) = session.user_id {
                if let Some(mut sessions) = self.user_sessions.get_mut(&user_id) {
                    sessions.retain(|&id| id != session_id);
                    if sessions.is_empty() {
                        drop(sessions);
                        self.user_sessions.remove(&user_id);
                    }
                }
            }
            
            // Remove from controlled devices
            self.controlled_devices.remove(&session_id);
            
            // Remove from viewers
            for mut viewers in self.viewers.iter_mut() {
                viewers.retain(|&id| id != session_id);
            }
            
            info!("Session unregistered: {}", session_id);
        }
    }
    
    pub async fn find_session_by_device(&self, device_id: &str) -> Option<Uuid> {
        self.device_sessions
            .get(device_id)
            .and_then(|sessions| sessions.first().copied())
    }
    
    pub async fn get_user_sessions(&self, user_id: Uuid) -> Vec<Uuid> {
        self.user_sessions
            .get(&user_id)
            .map(|sessions| sessions.clone())
            .unwrap_or_default()
    }
    
    pub async fn send_to_session(&self, session_id: Uuid, message: Message) -> anyhow::Result<()> {
        if let Some(session) = self.sessions.get(&session_id) {
            session.tx.send(message).await?;
            Ok(())
        } else {
            Err(anyhow::anyhow!("Session not found"))
        }
    }
    
    pub async fn send_to_device(&self, device_id: &str, message: Message) -> anyhow::Result<()> {
        if let Some(sessions) = self.device_sessions.get(device_id) {
            for &session_id in sessions.iter() {
                if let Some(session) = self.sessions.get(&session_id) {
                    let _ = session.tx.send(message.clone()).await;
                }
            }
            Ok(())
        } else {
            Err(anyhow::anyhow!("Device not connected"))
        }
    }
    
    pub async fn broadcast_to_user(&self, user_id: Uuid, message: Message) -> anyhow::Result<()> {
        if let Some(sessions) = self.user_sessions.get(&user_id) {
            for &session_id in sessions.iter() {
                if let Some(session) = self.sessions.get(&session_id) {
                    let _ = session.tx.send(message.clone()).await;
                }
            }
            Ok(())
        } else {
            Err(anyhow::anyhow!("User has no active sessions"))
        }
    }
    
    pub async fn set_controlled_device(&self, session_id: Uuid, device_id: String) {
        self.controlled_devices.insert(session_id, device_id.clone());
        
        // Add to viewers list
        self.viewers
            .entry(device_id)
            .or_insert_with(Vec::new)
            .push(session_id);
    }
    
    pub async fn get_controlled_device(&self, session_id: &Uuid) -> Option<String> {
        self.controlled_devices.get(session_id).map(|d| d.clone())
    }
    
    pub async fn get_viewers(&self, device_id: &str) -> Vec<Uuid> {
        self.viewers
            .get(device_id)
            .map(|viewers| viewers.clone())
            .unwrap_or_default()
    }
    
    pub async fn update_activity(&self, session_id: Uuid) {
        if let Some(mut session) = self.sessions.get_mut(&session_id) {
            session.last_activity = chrono::Utc::now();
        }
    }
    
    pub async fn cleanup_inactive_sessions(&self, timeout_minutes: i64) {
        let now = chrono::Utc::now();
        let timeout = chrono::Duration::minutes(timeout_minutes);
        
        let mut to_remove = Vec::new();
        
        for session in self.sessions.iter() {
            if now - session.last_activity > timeout {
                to_remove.push(session.id);
            }
        }
        
        for session_id in to_remove {
            warn!("Removing inactive session: {}", session_id);
            self.unregister_connection(session_id).await;
        }
    }
    
    pub fn get_stats(&self) -> SessionStats {
        SessionStats {
            total_sessions: self.sessions.len(),
            total_devices: self.device_sessions.len(),
            total_users: self.user_sessions.len(),
            active_controls: self.controlled_devices.len(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SessionStats {
    pub total_sessions: usize,
    pub total_devices: usize,
    pub total_users: usize,
    pub active_controls: usize,
}
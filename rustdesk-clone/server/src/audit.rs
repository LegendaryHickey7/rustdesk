use sqlx::PgPool;
use uuid::Uuid;
use serde_json::json;
use tracing::{info, error};

pub struct AuditLogger {
    db_pool: PgPool,
}

impl AuditLogger {
    pub fn new(db_pool: PgPool) -> Self {
        Self { db_pool }
    }
    
    pub async fn log_event(
        &self,
        user_id: Option<Uuid>,
        event_type: &str,
        description: &str,
    ) {
        self.log_event_with_metadata(user_id, event_type, description, None).await;
    }
    
    pub async fn log_event_with_metadata(
        &self,
        user_id: Option<Uuid>,
        event_type: &str,
        description: &str,
        metadata: Option<serde_json::Value>,
    ) {
        let result = sqlx::query!(
            r#"
            INSERT INTO audit_log (user_id, event_type, description, metadata, created_at)
            VALUES ($1, $2, $3, $4, NOW())
            "#,
            user_id,
            event_type,
            description,
            metadata
        )
        .execute(&self.db_pool)
        .await;
        
        match result {
            Ok(_) => {
                info!("Audit log: {} - {}", event_type, description);
            }
            Err(e) => {
                error!("Failed to write audit log: {}", e);
            }
        }
    }
    
    pub async fn log_login(
        &self,
        user_id: Uuid,
        username: &str,
        ip_address: Option<String>,
        success: bool,
    ) {
        let description = if success {
            format!("User {} logged in successfully", username)
        } else {
            format!("Failed login attempt for user {}", username)
        };
        
        let metadata = json!({
            "username": username,
            "ip_address": ip_address,
            "success": success,
        });
        
        self.log_event_with_metadata(
            Some(user_id),
            if success { "login_success" } else { "login_failure" },
            &description,
            Some(metadata),
        ).await;
    }
    
    pub async fn log_permission_change(
        &self,
        user_id: Uuid,
        target_user_id: Uuid,
        device_id: &str,
        permission_type: &str,
        action: &str,
    ) {
        let description = format!(
            "Permission {} {} for user {} on device {}",
            permission_type, action, target_user_id, device_id
        );
        
        let metadata = json!({
            "target_user_id": target_user_id,
            "device_id": device_id,
            "permission_type": permission_type,
            "action": action,
        });
        
        self.log_event_with_metadata(
            Some(user_id),
            "permission_change",
            &description,
            Some(metadata),
        ).await;
    }
    
    pub async fn log_file_transfer(
        &self,
        user_id: Option<Uuid>,
        from_device: &str,
        to_device: &str,
        filename: &str,
        size: u64,
        success: bool,
    ) {
        let description = format!(
            "File transfer: {} ({} bytes) from {} to {} - {}",
            filename,
            size,
            from_device,
            to_device,
            if success { "completed" } else { "failed" }
        );
        
        let metadata = json!({
            "filename": filename,
            "size": size,
            "from_device": from_device,
            "to_device": to_device,
            "success": success,
        });
        
        self.log_event_with_metadata(
            user_id,
            "file_transfer",
            &description,
            Some(metadata),
        ).await;
    }
    
    pub async fn log_device_id_change(
        &self,
        user_id: Option<Uuid>,
        old_id: &str,
        new_id: &str,
    ) {
        let description = format!("Device ID changed from {} to {}", old_id, new_id);
        
        let metadata = json!({
            "old_id": old_id,
            "new_id": new_id,
        });
        
        self.log_event_with_metadata(
            user_id,
            "device_id_change",
            &description,
            Some(metadata),
        ).await;
    }
    
    pub async fn log_settings_change(
        &self,
        user_id: Uuid,
        setting_key: &str,
        old_value: Option<&serde_json::Value>,
        new_value: &serde_json::Value,
    ) {
        let description = format!("Setting '{}' changed", setting_key);
        
        let metadata = json!({
            "setting_key": setting_key,
            "old_value": old_value,
            "new_value": new_value,
        });
        
        self.log_event_with_metadata(
            Some(user_id),
            "settings_change",
            &description,
            Some(metadata),
        ).await;
    }
}

// Audit log query functions
impl AuditLogger {
    pub async fn get_logs(
        &self,
        user_id: Option<Uuid>,
        event_type: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> anyhow::Result<Vec<AuditLogEntry>> {
        let logs = match (user_id, event_type) {
            (Some(uid), Some(etype)) => {
                sqlx::query_as!(
                    AuditLogEntry,
                    r#"
                    SELECT id, user_id, event_type, description, metadata, ip_address, user_agent, created_at
                    FROM audit_log
                    WHERE user_id = $1 AND event_type = $2
                    ORDER BY created_at DESC
                    LIMIT $3 OFFSET $4
                    "#,
                    uid,
                    etype,
                    limit,
                    offset
                )
                .fetch_all(&self.db_pool)
                .await?
            }
            (Some(uid), None) => {
                sqlx::query_as!(
                    AuditLogEntry,
                    r#"
                    SELECT id, user_id, event_type, description, metadata, ip_address, user_agent, created_at
                    FROM audit_log
                    WHERE user_id = $1
                    ORDER BY created_at DESC
                    LIMIT $2 OFFSET $3
                    "#,
                    uid,
                    limit,
                    offset
                )
                .fetch_all(&self.db_pool)
                .await?
            }
            (None, Some(etype)) => {
                sqlx::query_as!(
                    AuditLogEntry,
                    r#"
                    SELECT id, user_id, event_type, description, metadata, ip_address, user_agent, created_at
                    FROM audit_log
                    WHERE event_type = $1
                    ORDER BY created_at DESC
                    LIMIT $2 OFFSET $3
                    "#,
                    etype,
                    limit,
                    offset
                )
                .fetch_all(&self.db_pool)
                .await?
            }
            (None, None) => {
                sqlx::query_as!(
                    AuditLogEntry,
                    r#"
                    SELECT id, user_id, event_type, description, metadata, ip_address, user_agent, created_at
                    FROM audit_log
                    ORDER BY created_at DESC
                    LIMIT $1 OFFSET $2
                    "#,
                    limit,
                    offset
                )
                .fetch_all(&self.db_pool)
                .await?
            }
        };
        
        Ok(logs)
    }
    
    pub async fn get_login_history(
        &self,
        user_id: Uuid,
        limit: i64,
    ) -> anyhow::Result<Vec<AuditLogEntry>> {
        let logs = sqlx::query_as!(
            AuditLogEntry,
            r#"
            SELECT id, user_id, event_type, description, metadata, ip_address, user_agent, created_at
            FROM audit_log
            WHERE user_id = $1 AND event_type IN ('login_success', 'login_failure')
            ORDER BY created_at DESC
            LIMIT $2
            "#,
            user_id,
            limit
        )
        .fetch_all(&self.db_pool)
        .await?;
        
        Ok(logs)
    }
}

#[derive(Debug, Clone)]
pub struct AuditLogEntry {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub event_type: String,
    pub description: Option<String>,
    pub metadata: Option<serde_json::Value>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
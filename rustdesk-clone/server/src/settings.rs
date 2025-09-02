use sqlx::PgPool;
use serde_json::Value;
use std::collections::HashMap;
use anyhow::Result;
use tracing::{info, error};

pub struct SettingsManager {
    db_pool: PgPool,
    cache: dashmap::DashMap<String, Value>,
}

impl SettingsManager {
    pub fn new(db_pool: PgPool) -> Self {
        Self {
            db_pool,
            cache: dashmap::DashMap::new(),
        }
    }
    
    pub async fn load_all_settings(&self) -> Result<()> {
        let settings = sqlx::query!(
            "SELECT key, value FROM settings"
        )
        .fetch_all(&self.db_pool)
        .await?;
        
        for setting in settings {
            self.cache.insert(setting.key, setting.value);
        }
        
        info!("Loaded {} settings into cache", self.cache.len());
        Ok(())
    }
    
    pub async fn get(&self, key: &str) -> Option<Value> {
        // Try cache first
        if let Some(value) = self.cache.get(key) {
            return Some(value.clone());
        }
        
        // Load from database
        match self.load_setting(key).await {
            Ok(Some(value)) => {
                self.cache.insert(key.to_string(), value.clone());
                Some(value)
            }
            Ok(None) => None,
            Err(e) => {
                error!("Failed to load setting {}: {}", key, e);
                None
            }
        }
    }
    
    pub async fn set(&self, key: &str, value: Value, updated_by: uuid::Uuid) -> Result<()> {
        // Update database
        sqlx::query!(
            r#"
            INSERT INTO settings (key, value, updated_at, updated_by)
            VALUES ($1, $2, NOW(), $3)
            ON CONFLICT (key) DO UPDATE SET 
                value = $2,
                updated_at = NOW(),
                updated_by = $3
            "#,
            key,
            value,
            updated_by
        )
        .execute(&self.db_pool)
        .await?;
        
        // Update cache
        self.cache.insert(key.to_string(), value);
        
        info!("Updated setting: {}", key);
        Ok(())
    }
    
    pub async fn get_all(&self) -> HashMap<String, Value> {
        let mut settings = HashMap::new();
        for entry in self.cache.iter() {
            settings.insert(entry.key().clone(), entry.value().clone());
        }
        settings
    }
    
    pub async fn get_bool(&self, key: &str, default: bool) -> bool {
        self.get(key)
            .await
            .and_then(|v| v.as_bool())
            .unwrap_or(default)
    }
    
    pub async fn get_string(&self, key: &str, default: &str) -> String {
        self.get(key)
            .await
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_else(|| default.to_string())
    }
    
    pub async fn get_i64(&self, key: &str, default: i64) -> i64 {
        self.get(key)
            .await
            .and_then(|v| v.as_i64())
            .unwrap_or(default)
    }
    
    pub async fn get_u64(&self, key: &str, default: u64) -> u64 {
        self.get(key)
            .await
            .and_then(|v| v.as_u64())
            .unwrap_or(default)
    }
    
    async fn load_setting(&self, key: &str) -> Result<Option<Value>> {
        let result = sqlx::query!(
            "SELECT value FROM settings WHERE key = $1",
            key
        )
        .fetch_optional(&self.db_pool)
        .await?;
        
        Ok(result.map(|r| r.value))
    }
}

// Setting keys as constants
pub mod keys {
    pub const MAX_CONNECTIONS: &str = "max_connections";
    pub const SESSION_TIMEOUT: &str = "session_timeout";
    pub const MAX_FILE_SIZE: &str = "max_file_size";
    pub const ENABLE_2FA: &str = "enable_2fa";
    pub const ENABLE_RELAY: &str = "enable_relay";
    pub const REQUIRE_APPROVAL: &str = "require_approval";
    pub const ALLOW_ANONYMOUS: &str = "allow_anonymous";
    pub const DEFAULT_VIDEO_FPS: &str = "default_video_fps";
    pub const DEFAULT_VIDEO_QUALITY: &str = "default_video_quality";
    pub const ENABLE_ENCRYPTION: &str = "enable_encryption";
    pub const MIN_PASSWORD_LENGTH: &str = "min_password_length";
    pub const REQUIRE_SPECIAL_CHARS: &str = "require_special_chars";
    pub const PASSWORD_EXPIRY_DAYS: &str = "password_expiry_days";
    pub const MAX_LOGIN_ATTEMPTS: &str = "max_login_attempts";
    pub const LOCKOUT_DURATION: &str = "lockout_duration";
}
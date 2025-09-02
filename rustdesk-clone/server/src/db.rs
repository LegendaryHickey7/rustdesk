use sqlx::{PgPool, postgres::PgPoolOptions};
use rustdesk_common::{User, UserRole, AccessPermission, PermissionType};
use uuid::Uuid;
use chrono::{DateTime, Utc};
use anyhow::Result;

pub struct Database {
    pool: PgPool,
}

impl Database {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    
    // User operations
    pub async fn create_user(
        &self,
        username: &str,
        email: &str,
        password_hash: &str,
        role: UserRole,
    ) -> Result<User> {
        let user = sqlx::query_as!(
            User,
            r#"
            INSERT INTO users (username, email, password_hash, role, created_at, updated_at)
            VALUES ($1, $2, $3, $4, NOW(), NOW())
            RETURNING id, username, email, password_hash, totp_secret, is_2fa_enabled,
                      created_at, updated_at, last_login, is_active, 
                      role as "role: UserRole"
            "#,
            username,
            email,
            password_hash,
            role as UserRole,
        )
        .fetch_one(&self.pool)
        .await?;
        
        Ok(user)
    }
    
    pub async fn get_user_by_id(&self, id: Uuid) -> Result<Option<User>> {
        let user = sqlx::query_as!(
            User,
            r#"
            SELECT id, username, email, password_hash, totp_secret, is_2fa_enabled,
                   created_at, updated_at, last_login, is_active,
                   role as "role: UserRole"
            FROM users
            WHERE id = $1
            "#,
            id
        )
        .fetch_optional(&self.pool)
        .await?;
        
        Ok(user)
    }
    
    pub async fn get_user_by_username(&self, username: &str) -> Result<Option<User>> {
        let user = sqlx::query_as!(
            User,
            r#"
            SELECT id, username, email, password_hash, totp_secret, is_2fa_enabled,
                   created_at, updated_at, last_login, is_active,
                   role as "role: UserRole"
            FROM users
            WHERE username = $1
            "#,
            username
        )
        .fetch_optional(&self.pool)
        .await?;
        
        Ok(user)
    }
    
    pub async fn update_user_last_login(&self, id: Uuid) -> Result<()> {
        sqlx::query!(
            "UPDATE users SET last_login = NOW() WHERE id = $1",
            id
        )
        .execute(&self.pool)
        .await?;
        
        Ok(())
    }
    
    pub async fn update_user_2fa(&self, id: Uuid, totp_secret: &str, enabled: bool) -> Result<()> {
        sqlx::query!(
            r#"
            UPDATE users 
            SET totp_secret = $2, is_2fa_enabled = $3, updated_at = NOW()
            WHERE id = $1
            "#,
            id,
            totp_secret,
            enabled
        )
        .execute(&self.pool)
        .await?;
        
        Ok(())
    }
    
    pub async fn list_users(&self, limit: i64, offset: i64) -> Result<Vec<User>> {
        let users = sqlx::query_as!(
            User,
            r#"
            SELECT id, username, email, password_hash, totp_secret, is_2fa_enabled,
                   created_at, updated_at, last_login, is_active,
                   role as "role: UserRole"
            FROM users
            ORDER BY created_at DESC
            LIMIT $1 OFFSET $2
            "#,
            limit,
            offset
        )
        .fetch_all(&self.pool)
        .await?;
        
        Ok(users)
    }
    
    // Device operations
    pub async fn get_device(&self, device_id: &str) -> Result<Option<Device>> {
        let device = sqlx::query_as!(
            Device,
            r#"
            SELECT id, name, os, version, last_seen, user_id, created_at, updated_at
            FROM devices
            WHERE id = $1
            "#,
            device_id
        )
        .fetch_optional(&self.pool)
        .await?;
        
        Ok(device)
    }
    
    pub async fn list_devices(&self, user_id: Option<Uuid>, limit: i64, offset: i64) -> Result<Vec<Device>> {
        let devices = if let Some(uid) = user_id {
            sqlx::query_as!(
                Device,
                r#"
                SELECT id, name, os, version, last_seen, user_id, created_at, updated_at
                FROM devices
                WHERE user_id = $1
                ORDER BY last_seen DESC
                LIMIT $2 OFFSET $3
                "#,
                uid,
                limit,
                offset
            )
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query_as!(
                Device,
                r#"
                SELECT id, name, os, version, last_seen, user_id, created_at, updated_at
                FROM devices
                ORDER BY last_seen DESC
                LIMIT $1 OFFSET $2
                "#,
                limit,
                offset
            )
            .fetch_all(&self.pool)
            .await?
        };
        
        Ok(devices)
    }
    
    pub async fn update_device_id(&self, old_id: &str, new_id: &str) -> Result<()> {
        // Use transaction to ensure consistency
        let mut tx = self.pool.begin().await?;
        
        // Update device
        sqlx::query!(
            "UPDATE devices SET id = $2, updated_at = NOW() WHERE id = $1",
            old_id,
            new_id
        )
        .execute(&mut *tx)
        .await?;
        
        // Update related tables
        sqlx::query!(
            "UPDATE permissions SET device_id = $2 WHERE device_id = $1",
            old_id,
            new_id
        )
        .execute(&mut *tx)
        .await?;
        
        sqlx::query!(
            "UPDATE address_book SET device_id = $2 WHERE device_id = $1",
            old_id,
            new_id
        )
        .execute(&mut *tx)
        .await?;
        
        tx.commit().await?;
        Ok(())
    }
    
    // Permission operations
    pub async fn grant_permission(
        &self,
        user_id: Uuid,
        device_id: &str,
        permission_type: PermissionType,
        granted_by: Uuid,
        expires_at: Option<DateTime<Utc>>,
    ) -> Result<AccessPermission> {
        let permission = sqlx::query_as!(
            AccessPermission,
            r#"
            INSERT INTO permissions (user_id, device_id, permission_type, granted_by, expires_at, created_at)
            VALUES ($1, $2, $3, $4, $5, NOW())
            RETURNING id, user_id, device_id, 
                      permission_type as "permission_type: PermissionType",
                      created_at, expires_at
            "#,
            user_id,
            device_id,
            permission_type as PermissionType,
            granted_by,
            expires_at
        )
        .fetch_one(&self.pool)
        .await?;
        
        Ok(permission)
    }
    
    pub async fn revoke_permission(&self, permission_id: Uuid) -> Result<()> {
        sqlx::query!(
            "DELETE FROM permissions WHERE id = $1",
            permission_id
        )
        .execute(&self.pool)
        .await?;
        
        Ok(())
    }
    
    pub async fn list_permissions(
        &self,
        user_id: Option<Uuid>,
        device_id: Option<&str>,
    ) -> Result<Vec<AccessPermission>> {
        let permissions = match (user_id, device_id) {
            (Some(uid), Some(did)) => {
                sqlx::query_as!(
                    AccessPermission,
                    r#"
                    SELECT id, user_id, device_id,
                           permission_type as "permission_type: PermissionType",
                           created_at, expires_at
                    FROM permissions
                    WHERE user_id = $1 AND device_id = $2
                    AND (expires_at IS NULL OR expires_at > NOW())
                    "#,
                    uid,
                    did
                )
                .fetch_all(&self.pool)
                .await?
            }
            (Some(uid), None) => {
                sqlx::query_as!(
                    AccessPermission,
                    r#"
                    SELECT id, user_id, device_id,
                           permission_type as "permission_type: PermissionType",
                           created_at, expires_at
                    FROM permissions
                    WHERE user_id = $1
                    AND (expires_at IS NULL OR expires_at > NOW())
                    "#,
                    uid
                )
                .fetch_all(&self.pool)
                .await?
            }
            (None, Some(did)) => {
                sqlx::query_as!(
                    AccessPermission,
                    r#"
                    SELECT id, user_id, device_id,
                           permission_type as "permission_type: PermissionType",
                           created_at, expires_at
                    FROM permissions
                    WHERE device_id = $1
                    AND (expires_at IS NULL OR expires_at > NOW())
                    "#,
                    did
                )
                .fetch_all(&self.pool)
                .await?
            }
            (None, None) => {
                sqlx::query_as!(
                    AccessPermission,
                    r#"
                    SELECT id, user_id, device_id,
                           permission_type as "permission_type: PermissionType",
                           created_at, expires_at
                    FROM permissions
                    WHERE expires_at IS NULL OR expires_at > NOW()
                    "#
                )
                .fetch_all(&self.pool)
                .await?
            }
        };
        
        Ok(permissions)
    }
    
    // Address book operations
    pub async fn add_to_address_book(
        &self,
        user_id: Uuid,
        device_id: &str,
        alias: Option<&str>,
        tags: Vec<String>,
    ) -> Result<AddressBookEntry> {
        let entry = sqlx::query_as!(
            AddressBookEntry,
            r#"
            INSERT INTO address_book (user_id, device_id, alias, tags, created_at, updated_at)
            VALUES ($1, $2, $3, $4, NOW(), NOW())
            ON CONFLICT (user_id, device_id) DO UPDATE SET
                alias = $3,
                tags = $4,
                updated_at = NOW()
            RETURNING id, user_id, device_id, alias, tags, created_at, updated_at
            "#,
            user_id,
            device_id,
            alias,
            &tags
        )
        .fetch_one(&self.pool)
        .await?;
        
        Ok(entry)
    }
    
    pub async fn get_address_book(&self, user_id: Uuid) -> Result<Vec<AddressBookEntry>> {
        let entries = sqlx::query_as!(
            AddressBookEntry,
            r#"
            SELECT id, user_id, device_id, alias, tags, created_at, updated_at
            FROM address_book
            WHERE user_id = $1
            ORDER BY alias, device_id
            "#,
            user_id
        )
        .fetch_all(&self.pool)
        .await?;
        
        Ok(entries)
    }
    
    pub async fn remove_from_address_book(&self, user_id: Uuid, device_id: &str) -> Result<()> {
        sqlx::query!(
            "DELETE FROM address_book WHERE user_id = $1 AND device_id = $2",
            user_id,
            device_id
        )
        .execute(&self.pool)
        .await?;
        
        Ok(())
    }
}

// Data models
#[derive(Debug, Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub os: Option<String>,
    pub version: Option<String>,
    pub last_seen: DateTime<Utc>,
    pub user_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct AddressBookEntry {
    pub id: Uuid,
    pub user_id: Uuid,
    pub device_id: String,
    pub alias: Option<String>,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
use axum::{
    extract::{State, Json},
    http::StatusCode,
    response::IntoResponse,
};
use rustdesk_common::{LoginRequest, LoginResponse, UserRole};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;
use tracing::{info, warn};

use crate::{AppState, auth::AuthService, db::Database};

#[derive(Deserialize)]
pub struct RegisterRequest {
    pub username: String,
    pub email: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct RegisterResponse {
    pub user_id: Uuid,
    pub message: String,
}

#[derive(Deserialize)]
pub struct Verify2FARequest {
    pub token: String,
    pub totp_code: String,
}

#[derive(Deserialize)]
pub struct Enable2FARequest {
    pub password: String,
}

#[derive(Serialize)]
pub struct Enable2FAResponse {
    pub secret: String,
    pub qr_code: String,
}

pub async fn login(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, StatusCode> {
    let db = Database::new(state.db_pool.clone());
    let auth_service = AuthService::new(state.config.jwt_secret.clone());
    
    // Get user
    let user = match db.get_user_by_username(&req.username).await {
        Ok(Some(user)) => user,
        Ok(None) => {
            warn!("Login attempt for non-existent user: {}", req.username);
            return Err(StatusCode::UNAUTHORIZED);
        }
        Err(e) => {
            warn!("Database error during login: {}", e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };
    
    // Verify password
    match auth_service.verify_password(&req.password, &user.password_hash) {
        Ok(true) => {},
        Ok(false) => {
            state.audit_logger.log_login(
                user.id,
                &req.username,
                None,
                false,
            ).await;
            return Err(StatusCode::UNAUTHORIZED);
        }
        Err(e) => {
            warn!("Password verification error: {}", e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
    
    // Check if 2FA is enabled
    if user.is_2fa_enabled {
        if let Some(totp_code) = req.totp_code {
            // Verify TOTP
            if let Some(secret) = &user.totp_secret {
                match auth_service.verify_totp(secret, &totp_code) {
                    Ok(true) => {},
                    Ok(false) => {
                        warn!("Invalid TOTP code for user: {}", req.username);
                        return Err(StatusCode::UNAUTHORIZED);
                    }
                    Err(e) => {
                        warn!("TOTP verification error: {}", e);
                        return Err(StatusCode::INTERNAL_SERVER_ERROR);
                    }
                }
            }
        } else {
            // Return that 2FA is required
            return Ok(Json(LoginResponse {
                token: String::new(),
                user: user.to_info(),
                requires_2fa: true,
            }));
        }
    }
    
    // Generate token
    let token = match auth_service.generate_token(&user) {
        Ok(token) => token,
        Err(e) => {
            warn!("Token generation error: {}", e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };
    
    // Update last login
    let _ = db.update_user_last_login(user.id).await;
    
    // Log successful login
    state.audit_logger.log_login(
        user.id,
        &req.username,
        None,
        true,
    ).await;
    
    info!("User {} logged in successfully", req.username);
    
    Ok(Json(LoginResponse {
        token,
        user: user.to_info(),
        requires_2fa: false,
    }))
}

pub async fn register(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RegisterRequest>,
) -> Result<Json<RegisterResponse>, StatusCode> {
    let db = Database::new(state.db_pool.clone());
    let auth_service = AuthService::new(state.config.jwt_secret.clone());
    
    // Validate input
    if req.username.len() < 3 {
        return Err(StatusCode::BAD_REQUEST);
    }
    
    if !req.email.contains('@') {
        return Err(StatusCode::BAD_REQUEST);
    }
    
    // Check password requirements
    let settings = &state.config.centralized_settings.security_settings;
    if req.password.len() < settings.min_password_length {
        return Err(StatusCode::BAD_REQUEST);
    }
    
    if settings.require_special_chars && !req.password.chars().any(|c| !c.is_alphanumeric()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    
    // Hash password
    let password_hash = match auth_service.hash_password(&req.password) {
        Ok(hash) => hash,
        Err(e) => {
            warn!("Password hashing error: {}", e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };
    
    // Create user
    let user = match db.create_user(&req.username, &req.email, &password_hash, UserRole::User).await {
        Ok(user) => user,
        Err(e) => {
            if e.to_string().contains("duplicate") {
                return Err(StatusCode::CONFLICT);
            }
            warn!("User creation error: {}", e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };
    
    // Log registration
    state.audit_logger.log_event(
        Some(user.id),
        "user_registration",
        &format!("New user registered: {}", req.username),
    ).await;
    
    info!("New user registered: {}", req.username);
    
    Ok(Json(RegisterResponse {
        user_id: user.id,
        message: "User registered successfully".to_string(),
    }))
}

pub async fn logout(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    // In a real implementation, you would invalidate the token
    // For now, just return success
    StatusCode::OK
}

pub async fn verify_2fa(
    State(state): State<Arc<AppState>>,
    Json(req): Json<Verify2FARequest>,
) -> Result<StatusCode, StatusCode> {
    let auth_service = AuthService::new(state.config.jwt_secret.clone());
    
    // Verify token to get user
    let claims = match auth_service.verify_token(&req.token) {
        Ok(claims) => claims,
        Err(_) => return Err(StatusCode::UNAUTHORIZED),
    };
    
    let user_id = Uuid::parse_str(&claims.sub).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let db = Database::new(state.db_pool.clone());
    
    // Get user
    let user = match db.get_user_by_id(user_id).await {
        Ok(Some(user)) => user,
        _ => return Err(StatusCode::NOT_FOUND),
    };
    
    // Verify TOTP
    if let Some(secret) = &user.totp_secret {
        match auth_service.verify_totp(secret, &req.totp_code) {
            Ok(true) => Ok(StatusCode::OK),
            Ok(false) => Err(StatusCode::UNAUTHORIZED),
            Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
        }
    } else {
        Err(StatusCode::BAD_REQUEST)
    }
}

pub async fn enable_2fa(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
    Json(req): Json<Enable2FARequest>,
) -> Result<Json<Enable2FAResponse>, StatusCode> {
    let db = Database::new(state.db_pool.clone());
    let auth_service = AuthService::new(state.config.jwt_secret.clone());
    
    // Get user
    let user = match db.get_user_by_id(auth_user.id).await {
        Ok(Some(user)) => user,
        _ => return Err(StatusCode::NOT_FOUND),
    };
    
    // Verify password
    match auth_service.verify_password(&req.password, &user.password_hash) {
        Ok(true) => {},
        Ok(false) => return Err(StatusCode::UNAUTHORIZED),
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
    
    // Generate TOTP secret
    let secret = auth_service.generate_totp_secret();
    let qr_code = match auth_service.generate_qr_code(&user.username, &secret) {
        Ok(qr) => qr,
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };
    
    // Update user
    match db.update_user_2fa(user.id, &secret, true).await {
        Ok(_) => {},
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
    
    // Log 2FA enablement
    state.audit_logger.log_event(
        Some(user.id),
        "2fa_enabled",
        "Two-factor authentication enabled",
    ).await;
    
    Ok(Json(Enable2FAResponse {
        secret,
        qr_code,
    }))
}

pub async fn disable_2fa(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
    Json(req): Json<Enable2FARequest>,
) -> Result<StatusCode, StatusCode> {
    let db = Database::new(state.db_pool.clone());
    let auth_service = AuthService::new(state.config.jwt_secret.clone());
    
    // Get user
    let user = match db.get_user_by_id(auth_user.id).await {
        Ok(Some(user)) => user,
        _ => return Err(StatusCode::NOT_FOUND),
    };
    
    // Verify password
    match auth_service.verify_password(&req.password, &user.password_hash) {
        Ok(true) => {},
        Ok(false) => return Err(StatusCode::UNAUTHORIZED),
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
    
    // Disable 2FA
    match db.update_user_2fa(user.id, "", false).await {
        Ok(_) => {},
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
    
    // Log 2FA disablement
    state.audit_logger.log_event(
        Some(user.id),
        "2fa_disabled",
        "Two-factor authentication disabled",
    ).await;
    
    Ok(StatusCode::OK)
}

// Auth extractor
#[derive(Clone)]
pub struct AuthUser {
    pub id: Uuid,
    pub username: String,
    pub role: UserRole,
}

// Implement auth extractor (simplified for example)
// In production, you'd implement FromRequestParts trait
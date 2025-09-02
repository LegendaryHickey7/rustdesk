use thiserror::Error;

#[derive(Error, Debug)]
pub enum RustDeskError {
    #[error("Authentication failed: {0}")]
    AuthenticationError(String),
    
    #[error("Authorization failed: {0}")]
    AuthorizationError(String),
    
    #[error("Connection error: {0}")]
    ConnectionError(String),
    
    #[error("Invalid request: {0}")]
    InvalidRequest(String),
    
    #[error("Database error: {0}")]
    DatabaseError(String),
    
    #[error("File transfer error: {0}")]
    FileTransferError(String),
    
    #[error("Configuration error: {0}")]
    ConfigError(String),
    
    #[error("Relay error: {0}")]
    RelayError(String),
    
    #[error("2FA error: {0}")]
    TwoFactorError(String),
    
    #[error("Session error: {0}")]
    SessionError(String),
    
    #[error("Internal server error: {0}")]
    InternalError(String),
}

pub type Result<T> = std::result::Result<T, RustDeskError>;
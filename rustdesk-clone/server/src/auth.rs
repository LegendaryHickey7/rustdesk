use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand::rngs::OsRng;
use rustdesk_common::{AuthToken, User, UserRole, RustDeskError, Result};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use totp_lite::{totp, Sha1};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub exp: usize,
    pub iat: usize,
    pub role: UserRole,
}

pub struct AuthService {
    jwt_secret: String,
}

impl AuthService {
    pub fn new(jwt_secret: String) -> Self {
        Self { jwt_secret }
    }
    
    pub fn hash_password(&self, password: &str) -> Result<String> {
        let salt = SaltString::generate(&mut OsRng);
        let argon2 = Argon2::default();
        
        let password_hash = argon2
            .hash_password(password.as_bytes(), &salt)
            .map_err(|e| RustDeskError::AuthenticationError(e.to_string()))?
            .to_string();
        
        Ok(password_hash)
    }
    
    pub fn verify_password(&self, password: &str, password_hash: &str) -> Result<bool> {
        let parsed_hash = PasswordHash::new(password_hash)
            .map_err(|e| RustDeskError::AuthenticationError(e.to_string()))?;
        
        let argon2 = Argon2::default();
        match argon2.verify_password(password.as_bytes(), &parsed_hash) {
            Ok(_) => Ok(true),
            Err(_) => Ok(false),
        }
    }
    
    pub fn generate_token(&self, user: &User) -> Result<String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| RustDeskError::InternalError(e.to_string()))?
            .as_secs() as usize;
        
        let claims = Claims {
            sub: user.id.to_string(),
            exp: now + 86400, // 24 hours
            iat: now,
            role: user.role.clone(),
        };
        
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(self.jwt_secret.as_ref()),
        )
        .map_err(|e| RustDeskError::AuthenticationError(e.to_string()))?;
        
        Ok(token)
    }
    
    pub fn verify_token(&self, token: &str) -> Result<Claims> {
        let token_data = decode::<Claims>(
            token,
            &DecodingKey::from_secret(self.jwt_secret.as_ref()),
            &Validation::default(),
        )
        .map_err(|e| RustDeskError::AuthenticationError(e.to_string()))?;
        
        Ok(token_data.claims)
    }
    
    pub fn generate_totp_secret(&self) -> String {
        use rand::Rng;
        let secret: Vec<u8> = (0..20).map(|_| rand::thread_rng().gen::<u8>()).collect();
        base64::encode(&secret)
    }
    
    pub fn verify_totp(&self, secret: &str, code: &str) -> Result<bool> {
        let secret_bytes = base64::decode(secret)
            .map_err(|e| RustDeskError::TwoFactorError(e.to_string()))?;
        
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| RustDeskError::InternalError(e.to_string()))?
            .as_secs() / 30;
        
        let expected = totp::<Sha1>(&secret_bytes, time);
        Ok(expected == code)
    }
    
    pub fn generate_qr_code(&self, username: &str, secret: &str) -> Result<String> {
        let uri = format!(
            "otpauth://totp/RustDesk%20Clone:{}?secret={}&issuer=RustDesk%20Clone",
            username, secret
        );
        
        let code = qrcode::QrCode::new(&uri)
            .map_err(|e| RustDeskError::TwoFactorError(e.to_string()))?;
        
        let svg = code.render::<qrcode::render::svg::Color>().build();
        Ok(svg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_password_hashing() {
        let auth = AuthService::new("test_secret".to_string());
        let password = "test_password123!";
        
        let hash = auth.hash_password(password).unwrap();
        assert!(auth.verify_password(password, &hash).unwrap());
        assert!(!auth.verify_password("wrong_password", &hash).unwrap());
    }
    
    #[test]
    fn test_totp() {
        let auth = AuthService::new("test_secret".to_string());
        let secret = auth.generate_totp_secret();
        
        // In real test, you'd use an actual TOTP generator to verify
        assert!(!secret.is_empty());
    }
}
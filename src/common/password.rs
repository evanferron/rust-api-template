//! Hachage, vérification et validation des mots de passe (bcrypt).
//!
//! bcrypt est coûteux en CPU : il s'exécute dans un thread bloquant pour ne pas bloquer le runtime.
//! Coût réduit (4) en build debug pour accélérer les tests, 12 en release.
//!
//! bcrypt ignore tout ce qui dépasse 72 octets : sans limite, deux mots de passe partageant
//! les mêmes 72 premiers octets seraient équivalents. La longueur est donc bornée en **octets**
//! ([`validate_password`]) et le hachage refuse toute entrée qui serait tronquée.

use std::borrow::Cow;

use validator::ValidationError;

use crate::common::error::ApiError;

/// Longueur minimale d'un mot de passe, en caractères.
pub const MIN_PASSWORD_CHARS: usize = 8;

/// Longueur maximale d'un mot de passe, en octets UTF-8 : au-delà, bcrypt tronquerait l'entrée
/// (72 octets, dont un réservé au terminateur nul).
pub const MAX_PASSWORD_BYTES: usize = 71;

/// Validateur des nouveaux mots de passe (inscription, changement de mot de passe).
///
/// ```rust,ignore
/// #[validate(custom(function = "crate::common::password::validate_password"))]
/// pub password: String,
/// ```
pub fn validate_password(password: &str) -> Result<(), ValidationError> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(invalid(format!(
            "Password must be at least {MIN_PASSWORD_CHARS} characters"
        )));
    }
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(invalid(format!(
            "Password must be at most {MAX_PASSWORD_BYTES} bytes"
        )));
    }
    Ok(())
}

fn invalid(message: String) -> ValidationError {
    ValidationError::new("password_length").with_message(Cow::Owned(message))
}

/// Hache un mot de passe. Erreur interne si le mot de passe dépasse [`MAX_PASSWORD_BYTES`]
/// (filet de sécurité : la validation du DTO doit l'avoir refusé avant).
pub async fn hash_password(password: &str) -> Result<String, ApiError> {
    let password = password.to_string();
    let cost = if cfg!(debug_assertions) { 4 } else { 12 };
    tokio::task::spawn_blocking(move || bcrypt::non_truncating_hash(&password, cost))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)
}

/// Retourne `true` si `password` correspond au `hash`.
/// L'appelant choisit l'erreur à renvoyer (`INVALID_CREDENTIALS`, `INVALID_CURRENT_PASSWORD`…).
///
/// Un mot de passe de plus de [`MAX_PASSWORD_BYTES`] ne correspond à aucun hash : il n'a pas pu
/// être enregistré, et bcrypt n'en comparerait que le début.
pub async fn verify_password(password: &str, hash: &str) -> Result<bool, ApiError> {
    if password.len() > MAX_PASSWORD_BYTES {
        return Ok(false);
    }
    let password = password.to_string();
    let hash = hash.to_string();
    tokio::task::spawn_blocking(move || bcrypt::verify(&password, &hash))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::error::ErrorCode;

    #[tokio::test]
    async fn hash_is_salted_and_verifiable() {
        let hash = hash_password("S3cur3P@ssword").await.unwrap();
        assert_ne!(hash, "S3cur3P@ssword");
        assert_ne!(hash, hash_password("S3cur3P@ssword").await.unwrap());
        assert!(verify_password("S3cur3P@ssword", &hash).await.unwrap());
    }

    #[tokio::test]
    async fn wrong_password_is_rejected() {
        let hash = hash_password("S3cur3P@ssword").await.unwrap();
        assert!(!verify_password("wrong", &hash).await.unwrap());
    }

    #[tokio::test]
    async fn malformed_hash_is_an_internal_error() {
        let err = verify_password("S3cur3P@ssword", "not-a-bcrypt-hash")
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::Internal);
    }

    #[tokio::test]
    async fn longest_password_is_hashed_without_truncation() {
        let max = "a".repeat(MAX_PASSWORD_BYTES);
        let hash = hash_password(&max).await.unwrap();
        assert!(verify_password(&max, &hash).await.unwrap());
        // Un caractère de plus : refusé au hachage, jamais égal au hash
        let longer = format!("{max}a");
        assert_eq!(
            hash_password(&longer).await.unwrap_err().code(),
            ErrorCode::Internal
        );
        assert!(!verify_password(&longer, &hash).await.unwrap());
    }

    #[test]
    fn validation_bounds_characters_and_bytes() {
        assert!(validate_password("12345678").is_ok());
        assert!(validate_password("1234567").is_err());
        assert!(validate_password(&"a".repeat(MAX_PASSWORD_BYTES)).is_ok());
        assert!(validate_password(&"a".repeat(MAX_PASSWORD_BYTES + 1)).is_err());
        // La limite basse compte des caractères, la limite haute des octets (« é » = 2 octets)
        assert!(validate_password("éééééééé").is_ok());
        assert!(validate_password(&"é".repeat(36)).is_err());
    }
}

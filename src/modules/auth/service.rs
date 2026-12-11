use diesel_async::AsyncPgConnection;
use uuid::Uuid;

use crate::common::error::{ApiError, ErrorCode};
use crate::common::jwt::{create_token, verify_token};
use crate::common::password::{hash_password, verify_password_or_dummy};
use crate::config::Config;
use crate::db::repository::prelude::*;
use crate::db::user::model::NewUser;
use crate::db::user::repository::UserRepository;
use crate::modules::auth::dto::{LoginRequest, RegisterRequest, RegisterResponse, TokenResponse};

// ---------------------------------------------------------------------------
// Register
// ---------------------------------------------------------------------------

pub async fn register(
    conn: &mut AsyncPgConnection,
    payload: RegisterRequest,
) -> Result<RegisterResponse, ApiError> {
    let hashed_password = hash_password(&payload.password).await?;
    let new_user = NewUser {
        email: payload.email,
        password: hashed_password,
        first_name: payload.first_name,
        last_name: payload.last_name,
    };
    // L'unicité de l'email est garantie par la base (pas de SELECT préalable : pas de course
    // entre deux inscriptions simultanées) ; la violation devient EMAIL_ALREADY_USED.
    let user = UserRepository::create(conn, new_user).await.map_err(|e| {
        e.on_unique_violation(UserRepository::EMAIL_UNIQUE, ErrorCode::EmailAlreadyUsed)
    })?;
    Ok(RegisterResponse::from(user))
}

// ---------------------------------------------------------------------------
// Login
// ---------------------------------------------------------------------------

/// Retourne l'access token ET le refresh token séparément.
/// Le handler place le refresh token dans un cookie HttpOnly.
pub async fn login(
    conn: &mut AsyncPgConnection,
    config: &Config,
    payload: LoginRequest,
) -> Result<(TokenResponse, String), ApiError> {
    let user = UserRepository::find_by_email(conn, &payload.email).await?;

    // Le mot de passe est vérifié même si l'email est inconnu (contre un hash factice) :
    // le temps de réponse ne révèle pas si un compte existe.
    let hash = user.as_ref().map(|u| u.password.as_str());
    if !verify_password_or_dummy(&payload.password, hash).await? {
        return Err(ErrorCode::InvalidCredentials.into());
    }
    let user = user.ok_or(ErrorCode::InvalidCredentials)?; // toujours présent ici

    issue_tokens(config, user.id)
}

// ---------------------------------------------------------------------------
// Refresh
// ---------------------------------------------------------------------------

/// Vérifie le refresh token et retourne un nouvel access token + un nouveau refresh token.
/// L'ancien refresh token n'est pas révoqué : il reste valide jusqu'à son expiration.
/// Un compte supprimé ne peut plus obtenir de token (`INVALID_TOKEN`).
pub async fn refresh(
    conn: &mut AsyncPgConnection,
    config: &Config,
    refresh_token: &str,
) -> Result<(TokenResponse, String), ApiError> {
    let claims = verify_token(refresh_token, &config.jwt.refresh_secret)?;
    if !UserRepository::exists(conn, claims.sub).await? {
        return Err(ApiError::new(ErrorCode::InvalidToken).with_detail("User no longer exists"));
    }
    issue_tokens(config, claims.sub)
}

/// Crée un access token (réponse) et un refresh token (cookie) pour l'utilisateur.
fn issue_tokens(config: &Config, user_id: Uuid) -> Result<(TokenResponse, String), ApiError> {
    let access_token = create_token(user_id, &config.jwt.secret, config.jwt.expiration)?;
    let refresh_token = create_token(
        user_id,
        &config.jwt.refresh_secret,
        config.jwt.refresh_expiration,
    )?;

    Ok((
        TokenResponse {
            access_token,
            expires_in: config.jwt.expiration,
            token_type: "Bearer".to_string(),
        },
        refresh_token,
    ))
}

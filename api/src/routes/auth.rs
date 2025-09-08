use axum::{Json, Extension};
use serde::{Deserialize, Serialize};
use common::{UserId, ServerLocation, now};
use std::sync::Arc;

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub user_id: UserId,
    pub token: String,
    pub server_hint: ServerLocation,
}

pub async fn login(
    Extension(server_id): Extension<String>,
    Json(payload): Json<LoginRequest>,
) -> Json<LoginResponse> {
    // Mock auth
    let user_id = format!("user-{}", uuid::Uuid::new_v4());
    let token = uuid::Uuid::new_v4().to_string();

    let hint = ServerLocation {
        server_id,
        host: "localhost".to_string(),
        port: 9000,
        last_updated: now(),
    };

    Json(LoginResponse {
        user_id,
        token,
        server_hint: hint,
    })
}



// Add to auth.rs
#[derive(Deserialize)]
pub struct UpdateProfileRequest {
    pub backup_enabled: bool,
    pub backup_key: Option<String>,
}

#[derive(Serialize)]
pub struct ProfileResponse {
    pub profile: UserProfile,
}

pub async fn update_profile(
    State(_state): State<AppState>,
    AuthenticatedUser(user_id): AuthenticatedUser,
    Json(payload): Json<UpdateProfileRequest>,
) -> Result<impl IntoResponse, ChatError> {
    let client = redis::Client::open("redis://localhost:6379")?;
    let mut conn = client.get_async_connection().await?;

    let profile = UserProfile {
        user_id: user_id.clone(),
        backup_enabled: payload.backup_enabled,
        backup_key: payload.backup_key,
        last_backup: if payload.backup_enabled { Some(now()) } else { None },
    };

    let profile_key = format!("user:{}:profile", user_id);
    let profile_json = serde_json::to_string(&profile)?;
    let _: () = conn.set(&profile_key, &profile_json).await?;

    Ok(Json(ProfileResponse { profile }))
}

pub async fn get_profile(
    State(_state): State<AppState>,
    AuthenticatedUser(user_id): AuthenticatedUser,
) -> Result<impl IntoResponse, ChatError> {
    let client = redis::Client::open("redis://localhost:6379")?;
    let mut conn = client.get_async_connection().await?;

    let profile_key = format!("user:{}:profile", user_id);
    let profile_json: Option<String> = conn.get(&profile_key).await?;
    let profile = match profile_json {
        Some(json) => serde_json::from_str(&json)?,
        None => UserProfile {
            user_id: user_id.clone(),
            backup_enabled: false,
            backup_key: None,
            last_backup: None,
        },
    };

    Ok(Json(ProfileResponse { profile }))
}
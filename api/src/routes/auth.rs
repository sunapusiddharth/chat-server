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
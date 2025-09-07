pub mod auth;
pub mod dm;
pub mod group;

use axum::Router;
use crate::routes::auth::login;
use std::sync::Arc;

pub fn create_router(server_id: String) -> Router {
    Router::new()
        .route("/auth/login", axum::routing::post(login))
        .layer(axum::Extension(server_id))
}clear
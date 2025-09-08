// api/src/routes/mod.rs
pub mod auth;
pub mod dm;
pub mod group;

use axum::Router;
use crate::AppState;

pub fn create_router(state: AppState) -> Router {
    Router::new()
        .route("/auth/login", axum::routing::post(auth::login))
        // DM routes
        .route("/dm/:user_id/send", axum::routing::post(dm::send_direct_message))
        .route("/dm/backup/restore", axum::routing::get(dm::restore_dm_backup)) // Changed
        // Group routes
        .route("/groups", axum::routing::post(group::create_group))
        .route("/groups/:group_id/send", axum::routing::post(group::send_group_message))
        .route("/groups/:group_id/backup/restore", axum::routing::get(group::restore_group_backup)) // Changed
        .route("/groups/:group_id/invite", axum::routing::post(group::invite_members_to_group))
        .route("/groups/:group_id/leave", axum::routing::post(group::leave_group))
        // In routes/mod.rs
.route("/auth/profile", axum::routing::get(auth::get_profile))
.route("/auth/profile", axum::routing::put(auth::update_profile))
        .with_state(state)
}
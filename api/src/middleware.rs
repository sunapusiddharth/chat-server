// Add AuthenticatedUser extractor
use axum::{
    async_trait,
    extract::FromRequestParts,
    http::{request::Parts, StatusCode},
};

#[async_trait]
impl<S> FromRequestParts<S> for AuthenticatedUser
where
    S: Send + Sync,
{
    type Rejection = (StatusCode, &'static str);

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        // In real app: validate JWT from Authorization header
        // For demo, get from query or hardcoded
        if let Some(query) = parts.uri.query() {
            if let Some(user_id) = query.split('&').find(|s| s.starts_with("user_id=")) {
                let id = user_id["user_id=".len()..].to_string();
                return Ok(AuthenticatedUser(id));
            }
        }

        Err((StatusCode::UNAUTHORIZED, "No user_id provided"))
    }
}

#[derive(Clone)]
pub struct AuthenticatedUser(pub String);
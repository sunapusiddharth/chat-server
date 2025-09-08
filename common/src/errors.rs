use thiserror::Error;
use fastwebsockets::WebSocketError;

#[derive(Error, Debug)]
pub enum ChatError {
    #[error("Redis error: {0}")]
    Redis(#[from] redis::RedisError),

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("WebSocket error: {0}")]
    Ws(#[from] WebSocketError),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("User not found: {0}")]
    UserNotFound(String),

    #[error("Server not found: {0}")]
    ServerNotFound(String),

    #[error("Group not found: {0}")]
    GroupNotFound(String),

    #[error("Not authorized")]
    Unauthorized,

    #[error("Internal error: {0}")]
    Internal(String),
}
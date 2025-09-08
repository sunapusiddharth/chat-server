// api/src/routes/dm.rs
use axum::{
    extract::{State, Query},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use redis::aio::ConnectionManager;
use tracing::error;
use uuid::Uuid;

use common::{
    types::{Message, Recipient, UserId, MessageStatus, MessageContent, EncryptedMessage},
    errors::ChatError,
    utils::now,
};
use crate::middleware::AuthenticatedUser;
use std::sync::Arc;

// Import BackupManager

#[derive(Deserialize)]
pub struct SendMessageRequest {
    pub to: UserId,
    pub content: String,
    pub content_type: Option<String>, // "text", "image", "video", "file"
    pub media_hash: Option<String>,
    pub media_url: Option<String>,
    pub is_encrypted: bool,
}

#[derive(Serialize)]
pub struct SendMessageResponse {
    pub message_id: Uuid,
    pub status: MessageStatus,
    pub timestamp: i64,
}

#[derive(Deserialize)]
pub struct RestoreBackupQuery {
    pub peer_id: UserId,
    pub limit: Option<u32>,
    pub before: Option<i64>,
}

#[derive(Serialize)]
pub struct BackupRestoreResponse {
    pub messages: Vec<Message>,
    pub has_more: bool,
}

pub async fn restore_dm_backup(
    State(redis_conn): State<Arc<ConnectionManager>>,
    AuthenticatedUser(user_id): AuthenticatedUser,
    Query(params): Query<RestoreBackupQuery>,
) -> Result<impl IntoResponse, ChatError> {
    let limit = params.limit.unwrap_or(50).min(100) as isize;
    let before = params.before.map(|ts| ts as u64);

    let backup_manager = BackupManager::new(redis_conn.clone());
    let messages = backup_manager
        .get_dm_backup(&user_id, &params.peer_id, limit, before)
        .await?;

    let has_more = messages.len() as u32 >= params.limit.unwrap_or(50).min(100);

    Ok(Json(BackupRestoreResponse { messages, has_more }))
}

pub async fn send_direct_message(
    State(redis_conn): State<Arc<ConnectionManager>>,
    AuthenticatedUser(user_id): AuthenticatedUser,
    Json(payload): Json<SendMessageRequest>,
) -> Result<impl IntoResponse, ChatError> {
    // Validate recipient exists
    if payload.to == user_id {
        return Err(ChatError::Internal("Cannot send message to self".into()));
    }

    // ✅ Construct MessageContent based on encryption and media
    let message_content = if payload.is_encrypted {
        // If encrypted, create EncryptedMessage
        // In real app, you'd encrypt here — for now, simulate
        let encrypted = EncryptedMessage {
            ciphertext: payload.content.as_bytes().to_vec(),
            nonce: vec![0; 12],
            sender_pubkey: vec![0; 32], // dummy
        };
        MessageContent::Encrypted(encrypted)
    } else {
        // Handle media vs text
        if let (Some(media_url), Some(media_hash)) = (payload.media_url, payload.media_hash) {
            // Create a plaintext message that includes media metadata
            // You could also create a custom struct serialized to JSON inside content
            let media_json = serde_json::json!({
                "type": payload.content_type.unwrap_or("file".to_string()),
                "url": media_url,
                "hash": media_hash,
                "caption": payload.content
            });
            MessageContent::Plaintext(media_json.to_string())
        } else {
            MessageContent::Plaintext(payload.content)
        }
    };

    let message = Message {
        id: Uuid::new_v4(),
        from: user_id.clone(),
        to: Recipient::User(payload.to.clone()),
        content: message_content,
        timestamp: now(),
        status: MessageStatus::Pending,
    };

    // Serialize with Bincode for WebSocket delivery
    let serialized = message.to_bytes()?;

    // Publish to Redis channel for target server (real-time delivery)
    let channel = format!("user:{}", payload.to);
    let _: () = redis_conn.publish(&channel, serialized).await?;

    // Get sender and receiver profiles for backup decision
    let backup_manager = BackupManager::new(redis_conn.clone());
    let sender_profile = get_user_profile(&user_id, &redis_conn).await?;
    let receiver_profile = get_user_profile(&payload.to, &redis_conn).await?;

    // Conditionally backup if either has backup enabled
    backup_manager
        .backup_dm_if_enabled(&message, &sender_profile, &receiver_profile)
        .await?;

    Ok((
        StatusCode::OK,
        Json(SendMessageResponse {
            message_id: message.id,
            status: MessageStatus::Pending,
            timestamp: message.timestamp.timestamp(),
        }),
    ))
}

// Helper function to get user profile
async fn get_user_profile(
    user_id: &UserId,
    conn: &ConnectionManager,
) -> Result<common::types::UserProfile, ChatError> {
    let key = format!("user:{}:profile", user_id);
    let profile_json: Option<String> = conn.get(&key).await?;
    match profile_json {
        Some(json) => Ok(serde_json::from_str(&json)?),
        None => Ok(common::types::UserProfile {
            user_id: user_id.clone(),
            backup_enabled: false,
            backup_key: None,
            last_backup: None,
        }),
    }
}
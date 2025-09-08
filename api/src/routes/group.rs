// api/src/routes/group.rs
use axum::{
    extract::{Path, State, Query},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use tracing::error;
use uuid::Uuid;

use common::{
    types::{Message, Recipient, GroupId, UserId, MessageStatus, MessageContent, Group, GroupBackupMetadata},
    errors::ChatError,
    utils::now,
};
use crate::middleware::AuthenticatedUser;
use redis::aio::ConnectionManager;
use std::sync::Arc;

// ✅ IMPORT BackupManager
use group::backup::BackupManager;

#[derive(Deserialize)]
pub struct CreateGroupRequest {
    pub name: String,
    pub members: Vec<UserId>,
}

#[derive(Serialize)]
pub struct CreateGroupResponse {
    pub group_id: GroupId,
    pub name: String,
}

#[derive(Deserialize)]
pub struct SendMessageRequest {
    pub content: String,
    pub content_type: Option<String>,
    pub media_hash: Option<String>,
    pub media_url: Option<String>,
    pub is_encrypted: bool,
}

#[derive(Deserialize)]
pub struct RestoreGroupBackupQuery {
    pub limit: Option<u32>,
    pub before: Option<i64>,
}

#[derive(Serialize)]
pub struct GroupBackupRestoreResponse {
    pub messages: Vec<Message>,
    pub has_more: bool,
    pub metadata: Option<GroupBackupMetadata>,
}

#[derive(Deserialize)]
pub struct InviteMembersRequest {
    pub members: Vec<UserId>,
}

pub async fn create_group(
    State(redis_conn): State<Arc<ConnectionManager>>,
    AuthenticatedUser(admin_id): AuthenticatedUser,
    Json(payload): Json<CreateGroupRequest>,
) -> Result<impl IntoResponse, ChatError> {
    if payload.members.len() < 1 {
        return Err(ChatError::Internal("Group must have at least one member".into()));
    }

    let group_id = format!("group_{}", Uuid::new_v4());
    let members = {
        let mut m = payload.members.clone();
        if !m.contains(&admin_id) {
            m.push(admin_id.clone());
        }
        m
    };

    let group = Group {
        id: group_id.clone(),
        name: payload.name.clone(),
        members: members.clone(),
        created_at: now(),
    };

    // Store group metadata
    let group_key = format!("group:{}", group_id);
    let group_json = serde_json::to_string(&group)?;
    let _: () = redis_conn.set(&group_key, &group_json).await?;

    // Add to each member's group list
    for member in &members {
        let member_groups_key = format!("user:{}:groups", member);
        let _: () = redis_conn.sadd(&member_groups_key, &group_id).await?;
    }

    Ok((
        StatusCode::CREATED,
        Json(CreateGroupResponse {
            group_id: group_id.clone(),
            name: payload.name,
        }),
    ))
}

pub async fn send_group_message(
    State(redis_conn): State<Arc<ConnectionManager>>,
    AuthenticatedUser(user_id): AuthenticatedUser,
    Path(group_id): Path<GroupId>,
    Json(payload): Json<SendMessageRequest>,
) -> Result<impl IntoResponse, ChatError> {
    // Verify user is in group
    let group_key = format!("group:{}", group_id);
    let group_json: Option<String> = redis_conn.get(&group_key).await?;
    let group: Group = match group_json {
        Some(g) => serde_json::from_str(&g)?,
        None => return Err(ChatError::GroupNotFound(group_id.clone())),
    };

    if !group.members.contains(&user_id) {
        return Err(ChatError::Unauthorized);
    }

    // ✅ Construct MessageContent based on encryption and media
    let message_content = if payload.is_encrypted {
        // Simulate encrypted message
        let encrypted = common::types::EncryptedMessage {
            ciphertext: payload.content.as_bytes().to_vec(),
            nonce: vec![0; 12],
            sender_pubkey: vec![0; 32],
        };
        MessageContent::Encrypted(encrypted)
    } else {
        // Handle media
        if let (Some(media_url), Some(media_hash)) = (payload.media_url, payload.media_hash) {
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
        to: Recipient::Group(group_id.clone()),
        content: message_content,
        timestamp: now(),
        status: MessageStatus::Pending,
    };

    // Serialize with Bincode
    let serialized = message.to_bytes()?;

    // Publish to group channel for real-time delivery
    let channel = format!("group:{}", group_id);
    let _: () = redis_conn.publish(&channel, serialized).await?;

    // ✅ CRITICAL FIX: DO NOT STORE UNCONDITIONALLY
    // Instead, conditionally backup if any member has backup enabled
    let backup_manager = BackupManager::new(redis_conn.clone());
    backup_manager
        .backup_group_if_needed(&message, &group_id, &group.members)
        .await?;

    Ok((
        StatusCode::OK,
        Json(common::types::SendMessageResponse {
            message_id: message.id,
            status: MessageStatus::Pending,
            timestamp: message.timestamp.timestamp(),
        }),
    ))
}

pub async fn restore_group_backup(
    State(redis_conn): State<Arc<ConnectionManager>>,
    AuthenticatedUser(user_id): AuthenticatedUser,
    Path(group_id): Path<GroupId>,
    Query(params): Query<RestoreGroupBackupQuery>,
) -> Result<impl IntoResponse, ChatError> {
    // Verify user is in group
    let group_key = format!("group:{}", group_id);
    let group_json: Option<String> = redis_conn.get(&group_key).await?;
    let group: Group = match group_json {
        Some(g) => serde_json::from_str(&g)?,
        None => return Err(ChatError::GroupNotFound(group_id.clone())),
    };

    if !group.members.contains(&user_id) {
        return Err(ChatError::Unauthorized);
    }

    // Check if backup exists
    let metadata_key = format!("backup:group:{}:meta", group_id);
    let metadata: Option<GroupBackupMetadata> = redis_conn
        .get(&metadata_key)
        .await
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok());

    if metadata.is_none() {
        // No backup exists
        return Ok(Json(GroupBackupRestoreResponse {
            messages: vec![],
            has_more: false,
            metadata: None,
        }));
    }

    let limit = params.limit.unwrap_or(50).min(100) as isize;
    let before = params.before.map(|ts| ts as u64);

    let backup_manager = BackupManager::new(redis_conn.clone());
    let messages = backup_manager
        .get_group_backup(&group_id, limit, before)
        .await?;

    let has_more = messages.len() as u32 >= params.limit.unwrap_or(50).min(100);

    Ok(Json(GroupBackupRestoreResponse {
        messages,
        has_more,
        metadata,
    }))
}

pub async fn invite_members_to_group(
    State(redis_conn): State<Arc<ConnectionManager>>,
    AuthenticatedUser(user_id): AuthenticatedUser,
    Path(group_id): Path<GroupId>,
    Json(payload): Json<InviteMembersRequest>,
) -> Result<impl IntoResponse, ChatError> {
    let group_key = format!("group:{}", group_id);
    let group_json: Option<String> = redis_conn.get(&group_key).await?;
    let mut group: Group = match group_json {
        Some(g) => serde_json::from_str(&g)?,
        None => return Err(ChatError::GroupNotFound(group_id)),
    };

    if group.members.contains(&user_id) {
        for member in &payload.members {
            if !group.members.contains(member) {
                group.members.push(member.clone());
                let member_groups_key = format!("user:{}:groups", member);
                let _: () = redis_conn.sadd(&member_groups_key, &group_id).await?;
            }
        }

        // Update group
        let group_json = serde_json::to_string(&group)?;
        let _: () = redis_conn.set(&group_key, &group_json).await?;

        Ok(StatusCode::OK)
    } else {
        Err(ChatError::Unauthorized)
    }
}

pub async fn leave_group(
    State(redis_conn): State<Arc<ConnectionManager>>,
    AuthenticatedUser(user_id): AuthenticatedUser,
    Path(group_id): Path<GroupId>,
) -> Result<impl IntoResponse, ChatError> {
    let group_key = format!("group:{}", group_id);
    let group_json: Option<String> = redis_conn.get(&group_key).await?;
    let mut group: Group = match group_json {
        Some(g) => serde_json::from_str(&g)?,
        None => return Err(ChatError::GroupNotFound(group_id)),
    };

    if group.members.contains(&user_id) {
        group.members.retain(|id| id != &user_id);

        // Update group
        let group_json = serde_json::to_string(&group)?;
        let _: () = redis_conn.set(&group_key, &group_json).await?;

        // Remove from user's group list
        let user_groups_key = format!("user:{}:groups", user_id);
        let _: () = redis_conn.srem(&user_groups_key, &group_id).await?;

        Ok(StatusCode::OK)
    } else {
        Err(ChatError::Unauthorized)
    }
}
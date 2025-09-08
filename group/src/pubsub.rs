use common::{GroupId, Message, ChatError};
use redis::{AsyncCommands, Client};
use tokio::sync::broadcast;
use std::collections::HashMap;
use std::sync::Arc;
use lazy_static::lazy_static;
use tracing::log::error;

lazy_static! {
    static ref GROUP_CHANNELS: Arc<tokio::sync::RwLock<HashMap<GroupId, broadcast::Sender<Message>>>> =
        Arc::new(tokio::sync::RwLock::new(HashMap::new()));
}

pub async fn subscribe_to_group(group_id: &GroupId) -> broadcast::Receiver<Message> {
    let mut channels = GROUP_CHANNELS.write().await;
    let sender = channels.entry(group_id.clone())
        .or_insert_with(|| broadcast::channel(1000).0);
    sender.subscribe()
}

pub async fn publish_to_group(group_id: &GroupId, msg: &Message) -> Result<(), ChatError> {
    // Publish to local broadcast
    {
        let channels = GROUP_CHANNELS.read().await;
        if let Some(sender) = channels.get(group_id) {
            if let Err(e) = sender.send(msg.clone()) {
                error!("Local broadcast failed for group {}: {}", group_id, e);
            }
        }
    }

    // Publish to Redis for cross-server
    let client = Client::open("redis://localhost:6379")
        .map_err(|e| ChatError::Internal(format!("Redis client error: {}", e)))?;

    let mut conn = client
        .get_async_connection()
        .await
        .map_err(|e| ChatError::Internal(format!("Redis connection error: {}", e)))?;

    let channel = format!("group:{}", group_id);
    let payload = serde_json::to_string(msg)
        .map_err(|e| ChatError::Internal(format!("Serialization error: {}", e)))?;

    conn.publish(&channel, payload)
        .await
        .map_err(|e| ChatError::Internal(format!("Redis publish error: {}", e)))?;

    Ok(())
}

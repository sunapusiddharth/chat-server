pub mod pubsub;
pub mod storage;
pub mod manager;
pub mod backup;

pub use pubsub::*;
pub use storage::GroupStorage;
pub use manager::GroupManager;

use common::{GroupId, Message, ChatError};
use config::Config;
use uuid::Uuid;
use tracing::log::error;

pub async fn subscribe_to_groups() -> Result<(), ChatError> {
    let settings = Config::builder()
        .add_source(config::File::with_name("../config/config.toml"))
        .build()
        .map_err(|e| ChatError::Internal(format!("Config load error: {}", e)))?;

    let redis_url: String = settings
        .get("redis.url")
        .map_err(|e| ChatError::Internal(format!("Missing redis.url: {}", e)))?;

    let _manager = GroupManager::new(&redis_url)
        .await
        .map_err(|e| ChatError::Internal(format!("GroupManager init failed: {}", e)))?;

    // TODO: Subscribe to active groups from DB
    Ok(())
}

pub async fn publish_to_group(group_id: &GroupId, msg: &Message) -> Result<(), ChatError> {
    pubsub::publish_to_group(group_id, msg).await
}

pub fn fallback_to_redis(msg: &Message) {
    let msg = msg.clone();
    tokio::spawn(async move {
        let fallback_id = format!("fallback-{}", Uuid::new_v4());
        if let Err(e) = publish_to_group(&fallback_id, &msg).await {
            error!("Failed to fallback to Redis: {}", e);
        }
    });
}

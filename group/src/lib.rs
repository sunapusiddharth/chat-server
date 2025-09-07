pub mod pubsub;
pub mod storage;
pub mod manager;

pub use pubsub::*;
pub use storage::GroupStorage;
pub use manager::GroupManager;

use common::{GroupId, Message, ChatError};
use config::Config;

pub async fn subscribe_to_groups() -> Result<(), ChatError> {
    let settings = Config::builder()
        .add_source(config::File::with_name("../config/config.toml"))
        .build()?;

    let redis_url: String = settings.get("redis.url")?;
    let manager = manager::GroupManager::new(&redis_url).await?;

    // TODO: Subscribe to active groups from DB
    // For now, just return
    Ok(())
}

pub async fn publish_to_group(group_id: &GroupId, msg: &Message) -> Result<(), ChatError> {
    pubsub::publish_to_group(group_id, msg).await
}


pub fn fallback_to_redis(msg: &Message) -> Result<(), ChatError> {
    tokio::spawn(async move {
        if let Err(e) = publish_to_group(&format!("fallback-{}", uuid::Uuid::new_v4()), msg).await {
            error!("Failed to fallback to Redis: {}", e);
        }
    });
    Ok(())
}
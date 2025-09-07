use common::{GroupId, ChatError};
use crate::pubsub;
use crate::storage::GroupStorage;
use std::sync::Arc;
use tokio::task;

pub struct GroupManager {
    storage: Arc<GroupStorage>,
}

impl GroupManager {
    pub async fn new(redis_url: &str) -> Result<Self, ChatError> {
        let storage = GroupStorage::new(redis_url).await?;
        Ok(Self {
            storage: Arc::new(storage),
        })
    }

    pub async fn join_group(&self, group_id: &GroupId) -> Result<(), ChatError> {
        // Subscribe to Redis channel in background
        let group_id = group_id.to_string();
        let storage = self.storage.clone();

        task::spawn(async move {
            if let Ok(client) = redis::Client::open("redis://localhost:6379") {
                if let Ok(mut conn) = client.get_async_connection().await {
                    let channel = format!("group:{}", group_id);
                    let mut pubsub = conn.as_pubsub();
                    let _ = pubsub.subscribe(&channel).await;

                    while let Ok(msg) = pubsub.get_message().await {
                        let payload: String = msg.get_payload().unwrap_or_default();
                        if let Ok(message) = serde_json::from_str::<common::Message>(&payload) {
                            // Save to storage
                            let _ = storage.save_message(&group_id, &message).await;
                            // Broadcast locally
                            let _ = pubsub::publish_to_group(&group_id, &message).await;
                        }
                    }
                }
            }
        });

        Ok(())
    }
}
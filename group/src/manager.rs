use common::{GroupId, ChatError};
use crate::pubsub;
use crate::storage::GroupStorage;
use std::sync::Arc;
use tokio::task;
use redis::AsyncCommands;
use redis::aio::PubSub;
use serde_json;
use uuid::Uuid;
use tracing::log::error;
use futures_util::StreamExt;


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
        let group_id = group_id.to_string();
        let storage = self.storage.clone();

        task::spawn(async move {
            match redis::Client::open("redis://localhost:6379") {
                Ok(client) => match client.get_async_connection().await {
                    Ok(mut conn) => {
                        let channel = format!("group:{}", group_id);
                        let mut pubsub = conn.into_pubsub();
                        if let Err(e) = pubsub.subscribe(&channel).await {
                            error!("Failed to subscribe to channel {}: {}", channel, e);
                            return;
                        }

                        let mut stream = pubsub.on_message();
                        while let Some(msg) = stream.next().await {
                            match msg.get_payload::<String>() {
                                Ok(payload) => match serde_json::from_str::<common::Message>(&payload) {
                                    Ok(message) => {
                                        if let Err(e) = storage.save_message(&group_id, &message).await {
                                            error!("Failed to save message: {}", e);
                                        }
                                        if let Err(e) = pubsub::publish_to_group(&group_id, &message).await {
                                            error!("Failed to broadcast message: {}", e);
                                        }
                                    }
                                    Err(e) => error!("Failed to parse message JSON: {}", e),
                                },
                                Err(e) => error!("Failed to get payload: {}", e),
                            }
                        }
                    }
                    Err(e) => error!("Failed to get Redis connection: {}", e),
                },
                Err(e) => error!("Failed to open Redis client: {}", e),
            }
        });

        Ok(())
    }
}

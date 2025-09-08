use tokio::sync::Mutex;
use std::sync::Arc;

use common::{now, ChatError, GroupId, Message};
use redis::{aio::ConnectionManager, AsyncCommands, Client};
use serde_json;
use tracing::error;

pub struct GroupStorage {
    conn: Arc<Mutex<ConnectionManager>>,
}

impl GroupStorage {
    pub async fn new(redis_url: &str) -> Result<Self, ChatError> {
        let client = Client::open(redis_url)
            .map_err(|e| ChatError::Internal(format!("Redis client error: {}", e)))?;

        let conn = client
            .get_connection_manager()
            .await
            .map_err(|e| ChatError::Internal(format!("Redis connection error: {}", e)))?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub async fn save_message(&self, group_id: &GroupId, msg: &Message) -> Result<(), ChatError> {
        let key = format!("group:{}:messages", group_id);
        let msg_json = serde_json::to_string(msg)
            .map_err(|e| ChatError::Internal(format!("Serialization error: {}", e)))?;

        let ts = now().timestamp();

        let mut conn = self.conn.lock().await;

        conn.zadd(&key, msg_json, ts)
            .await
            .map_err(|e| ChatError::Internal(format!("Redis zadd error: {}", e)))?;

        conn.zremrangebyrank(&key, 0, -1001)
            .await
            .map_err(|e| ChatError::Internal(format!("Redis zremrangebyrank error: {}", e)))?;

        Ok(())
    }

    pub async fn get_history(
        &self,
        group_id: &GroupId,
        limit: isize,
    ) -> Result<Vec<Message>, ChatError> {
        let key = format!("group:{}:messages", group_id);

        let mut conn = self.conn.lock().await;

        let raw_msgs: Vec<String> = conn
            .zrevrange(&key, 0, limit - 1)
            .await
            .map_err(|e| ChatError::Internal(format!("Redis zrevrange error: {}", e)))?;

        let mut result = Vec::with_capacity(raw_msgs.len());

        for msg_str in raw_msgs {
            match serde_json::from_str::<Message>(&msg_str) {
                Ok(msg) => result.push(msg),
                Err(e) => {
                    error!("Failed to deserialize message from Redis: {}", e);
                }
            }
        }

        Ok(result)
    }
}

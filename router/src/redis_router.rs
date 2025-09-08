use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use common::{ServerId, UserId, ServerLocation, ChatError};
use redis::{AsyncCommands, Client, aio::ConnectionManager};
use tokio::sync::Mutex;
use tracing::error;

pub struct RedisRouter {
    conn: Arc<Mutex<ConnectionManager>>,
    local_cache: Arc<Mutex<HashMap<UserId, ServerLocation>>>,
    ttl: Duration,
}

impl RedisRouter {
    pub async fn new(redis_url: &str, ttl_seconds: u64) -> Result<Self, ChatError> {
        let client = Client::open(redis_url)
            .map_err(|e| ChatError::Internal(format!("Redis client error: {}", e)))?;

        let conn = client
            .get_connection_manager()
            .await
            .map_err(|e| ChatError::Internal(format!("Redis connection error: {}", e)))?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            local_cache: Arc::new(Mutex::new(HashMap::new())),
            ttl: Duration::from_secs(ttl_seconds),
        })
    }

    pub async fn get_server_for_user(&self, user_id: &UserId) -> Result<ServerLocation, ChatError> {
        // Check local cache
        {
            let cache = self.local_cache.lock().await;
            if let Some(loc) = cache.get(user_id) {
                return Ok(loc.clone());
            }
        }

        // Check Redis
        let key = format!("user:{}:server", user_id);
        let mut conn = self.conn.lock().await;

        let loc_str: Option<String> = conn
            .get(&key)
            .await
            .map_err(|e| ChatError::Internal(format!("Redis get error: {}", e)))?;

        if let Some(loc_str) = loc_str {
            match serde_json::from_str::<ServerLocation>(&loc_str) {
                Ok(loc) => {
                    let mut cache = self.local_cache.lock().await;
                    cache.insert(user_id.clone(), loc.clone());
                    Ok(loc)
                }
                Err(e) => {
                    error!("Failed to deserialize ServerLocation: {}", e);
                    Err(ChatError::Internal(format!("Deserialization error: {}", e)))
                }
            }
        } else {
            Err(ChatError::UserNotFound(user_id.clone()))
        }
    }

    pub async fn set_user_server(&self, user_id: &UserId, loc: &ServerLocation) -> Result<(), ChatError> {
        let key = format!("user:{}:server", user_id);
        let value = serde_json::to_string(loc)
            .map_err(|e| ChatError::Internal(format!("Serialization error: {}", e)))?;

        let mut conn = self.conn.lock().await;

        conn.set_ex(&key, value, self.ttl.as_secs())
            .await
            .map_err(|e| ChatError::Internal(format!("Redis set_ex error: {}", e)))?;

        let mut cache = self.local_cache.lock().await;
        cache.insert(user_id.clone(), loc.clone());

        Ok(())
    }
}

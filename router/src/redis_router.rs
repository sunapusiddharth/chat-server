use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use common::{ServerId, UserId, ServerLocation, ChatError};
use redis::{AsyncCommands, Client, aio::ConnectionManager};
use tokio::sync::Mutex;
use tracing::error;

pub struct RedisRouter {
    conn: ConnectionManager,
    local_cache: Arc<Mutex<HashMap<UserId, ServerLocation>>>,
    ttl: Duration,
}

impl RedisRouter {
    pub async fn new(redis_url: &str, ttl_seconds: u64) -> Result<Self, ChatError> {
        let client = Client::open(redis_url)?;
        let conn = client.get_connection_manager().await?;
        Ok(Self {
            conn,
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
        let loc_str: Option<String> = self.conn.get(&key).await?;
        if let Some(loc_str) = loc_str {
            if let Ok(loc) = serde_json::from_str::<ServerLocation>(&loc_str) {
                // Update local cache
                let mut cache = self.local_cache.lock().await;
                cache.insert(user_id.clone(), loc.clone());
                return Ok(loc);
            }
        }

        Err(ChatError::UserNotFound(user_id.clone()))
    }

    pub async fn set_user_server(&self, user_id: &UserId, loc: &ServerLocation) -> Result<(), ChatError> {
        let key = format!("user:{}:server", user_id);
        let value = serde_json::to_string(loc)?;
        let _: () = self.conn.set_ex(&key, value, self.ttl.as_secs() as usize).await?;
        
        // Update local cache
        let mut cache = self.local_cache.lock().await;
        cache.insert(user_id.clone(), loc.clone());

        Ok(())
    }
}
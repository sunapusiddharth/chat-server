use std::sync::Arc;
use common::{ChatError, UserId, ServerId};
use redis::{AsyncCommands, Client, aio::ConnectionManager};
use serde::{Serialize, Deserialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct CacheEntry {
    pub value: String,
    pub expires_at: i64,
}

pub struct RedisCache {
    conn: Arc<ConnectionManager>,
}

impl RedisCache {
    pub async fn new(redis_url: &str) -> Result<Self, ChatError> {
        let client = Client::open(redis_url)?;
        let conn = client.get_connection_manager().await?;
        Ok(Self {
            conn: Arc::new(conn),
        })
    }

    pub async fn get<T: for<'de> serde::Deserialize<'de>>(&self, key: &str) -> Result<Option<T>, ChatError> {
        let val: Option<String> = self.conn.get(key).await?;
        match val {
            Some(v) => Ok(Some(serde_json::from_str(&v)?)),
            None => Ok(None),
        }
    }

    pub async fn set<T: serde::Serialize>(&self, key: &str, value: &T, ttl: usize) -> Result<(), ChatError> {
        let json = serde_json::to_string(value)?;
        let _: () = self.conn.set_ex(key, json, ttl).await?;
        Ok(())
    }
}
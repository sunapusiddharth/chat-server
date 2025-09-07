use common::{GroupId, Message, ChatError, now};
use redis::{AsyncCommands, Client, aio::ConnectionManager};
use serde_json::json;

pub struct GroupStorage {
    conn: ConnectionManager,
}

impl GroupStorage {
    pub async fn new(redis_url: &str) -> Result<Self, ChatError> {
        let client = Client::open(redis_url)?;
        let conn = client.get_connection_manager().await?;
        Ok(Self { conn })
    }

    pub async fn save_message(&self, group_id: &GroupId, msg: &Message) -> Result<(), ChatError> {
        let key = format!("group:{}:messages", group_id);
        let msg_json = serde_json::to_string(msg)?;
        let ts = now().timestamp();

        // Store in sorted set by timestamp
        let _: () = self.conn.zadd(&key, msg_json, ts).await?;
        // Trim to last 1000
        let _: () = self.conn.zremrangebyrank(&key, 0, -1001).await?;

        Ok(())
    }

    pub async fn get_history(&self, group_id: &GroupId, limit: isize) -> Result<Vec<Message>, ChatError> {
        let key = format!("group:{}:messages", group_id);
        let msgs: Vec<String> = self.conn.zrevrange(&key, 0, limit - 1).await?;
        let mut result = Vec::with_capacity(msgs.len());
        for msg_str in msgs {
            if let Ok(msg) = serde_json::from_str(&msg_str) {
                result.push(msg);
            }
        }
        Ok(result)
    }
}
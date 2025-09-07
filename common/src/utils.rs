use once_cell::sync::Lazy;
use std::time::Duration;

pub static HEARTBEAT_INTERVAL: Lazy<Duration> = Lazy::new(|| Duration::from_secs(10));
pub static ZOMBIE_TIMEOUT: Lazy<Duration> = Lazy::new(|| Duration::from_secs(30));

pub fn generate_message_id() -> uuid::Uuid {
    uuid::Uuid::new_v4()
}

pub fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}
use std::collections::HashMap;
use tracing_subscriber;
use config::Config;
use router::redis_router::RedisRouter;
use router::consistent_hash::ConsistentHash;
use common::{ServerId, UserId, ServerLocation, now};

mod consistent_hash;
mod redis_router;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt::init();

    let settings = Config::builder()
        .add_source(config::File::with_name("../config/config.toml"))
        .build()?;

    let redis_url: String = settings.get("redis.url")?;
    let ttl: u64 = settings.get("cache.ttl_seconds")?;
    let server_id: ServerId = settings.get("server.server_id")?;

    let router = RedisRouter::new(&redis_url, ttl).await?;

    // Example: assign user to server
    let user_id = "user-123".to_string();
    let loc = ServerLocation {
        server_id: server_id.clone(),
        host: "localhost".to_string(),
        port: 9000,
        last_updated: now(),
    };

    router.set_user_server(&user_id, &loc).await?;

    let retrieved = router.get_server_for_user(&user_id).await?;
    println!("User {} assigned to {:?}", user_id, retrieved);

    Ok(())
}
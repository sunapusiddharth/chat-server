// Add to imports
use redis::Client;
use std::sync::Arc;

mod middleware;
mod routes;
// Update main
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt::init();

    let settings = Config::builder()
        .add_source(config::File::with_name("../config/config.toml"))
        .build()?;

    let host: String = settings.get("api.host")?;
    let port: u16 = settings.get("api.port")?;
    let server_id: String = settings.get("server.server_id")?;
    let redis_url: String = settings.get("redis.url")?;

    // Create Redis connection manager
    let redis_client = Client::open(redis_url)?;
    let redis_conn = redis_client.get_connection_manager().await?;

    let state = AppState {
        server_id,
        redis_conn: Arc::new(redis_conn),
    };

    let app = create_router(state)
        .layer(axum::middleware::from_fn(middleware::trace_requests));

    let listener = tokio::net::TcpListener::bind(format!("{}:{}", host, port)).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

// Define AppState
#[derive(Clone)]
pub struct AppState {
    pub server_id: String,
    pub redis_conn: Arc<redis::aio::ConnectionManager>,
}
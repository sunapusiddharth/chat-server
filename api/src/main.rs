use axum::Router;
use tracing_subscriber;
use config::Config;
use api::routes::create_router;
use api::middleware::trace_requests;

mod middleware;
mod routes;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt::init();

    let settings = Config::builder()
        .add_source(config::File::with_name("../config/config.toml"))
        .build()?;

    let host: String = settings.get("api.host")?;
    let port: u16 = settings.get("api.port")?;
    let server_id: String = settings.get("server.server_id")?;

    let app = create_router(server_id)
        .layer(axum::middleware::from_fn(trace_requests));

    let listener = tokio::net::TcpListener::bind(format!("{}:{}", host, port)).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
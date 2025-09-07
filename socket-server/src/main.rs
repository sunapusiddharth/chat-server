use std::net::SocketAddr;
use std::sync::Arc;
use tracing_subscriber;
use config::Config;
use socket_server::connection::ConnectionManager;
use socket_server::server::start_server;

mod connection;
mod handler;
mod server;
use tokio::signal;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt::init();

    let settings = Config::builder()
        .add_source(config::File::with_name("../config/config.toml"))
        .build()?;

    let host: String = settings.get("server.host")?;
    let port: u16 = settings.get("server.port")?;
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    let cm = Arc::new(ConnectionManager::new(1000, 300)); // max 1000 pending, 5min TTL

    // Start group subscription
    group::subscribe_to_groups().await?;

    // // Spawn server
    // let server_handle = tokio::spawn(async move {
    //     if let Err(e) = start_server(addr, cm.clone()).await {
    //         error!("Server error: {}", e);
    //     }
    // });

    // Start WebSocket server
    let ws_handle = tokio::spawn(start_server(addr, cm.clone()));

    // Start WebTransport server
    let wt_handle = tokio::spawn(webtransport::start_webtransport_server(wt_addr, cm.clone()));


    // Wait for shutdown signal
    tokio::select! {
        _ = signal::ctrl_c() => {
            info!("Shutting down...");
        }
        _ = ws_handle => {},
        _ = wt_handle => {},
    }
    // Graceful shutdown: flush all pending messages to Redis
    for entry in cm.user_to_conn.iter() {
        let user_id = entry.value().clone();
        let pending_msgs = cm.pending_manager.flush_all_for_user(&user_id);
        for msg in pending_msgs {
            group::fallback_to_redis(&msg).ok();
        }
    }

    // Give 5 seconds for cleanup
    tokio::time::sleep(Duration::from_secs(5)).await;

    info!("Shutdown complete.");
    Ok(())
}
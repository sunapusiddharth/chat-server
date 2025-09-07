use quinn::{Endpoint, ServerConfig};
use quinn_h3::server::Server as H3Server;
use std::sync::Arc;
use tracing::info;

pub async fn start_webtransport_server(addr: std::net::SocketAddr, cm: Arc<crate::connection::ConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
    let (server_config, _cert) = configure_server()?;

    let endpoint = Endpoint::server(server_config, addr)?;
    info!("WebTransport server listening on {}", addr);

    while let Some(connecting) = endpoint.accept().await {
        let cm = cm.clone();
        tokio::spawn(async move {
            if let Ok(conn) = connecting.await {
                info!("WebTransport connection from: {:?}", conn.remote_address());
                // Handle H3 or datagram
                let _ = handle_connection(conn, cm).await;
            }
        });
    }

    Ok(())
}

fn configure_server() -> Result<(ServerConfig, rustls::Certificate), Box<dyn std::error::Error>> {
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let key = rustls::PrivateKey(cert.serialize_private_key_der());
    let cert = rustls::Certificate(cert.serialize_der().unwrap());

    let mut server_config = ServerConfig::with_crypto(Arc::new(
        rustls::ServerConfig::builder()
            .with_safe_defaults()
            .with_no_client_auth()
            .with_single_cert(vec![cert.clone()], key)
            .unwrap(),
    ));

    server_config.transport_config(Arc::new({
        let mut cfg = quinn::TransportConfig::default();
        cfg.max_idle_timeout(Some(std::time::Duration::from_secs(60).try_into().unwrap()));
        cfg
    }));

    Ok((server_config, cert))
}

async fn handle_connection(_conn: quinn::Connection, _cm: Arc<crate::connection::ConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
    // Full WebTransport handler with H3 + datagrams goes here
    // For now, stub — you can extend with:
    // - Bidirectional streams for reliable messages
    // - Datagrams for unreliable (e.g., typing indicators)
    Ok(())
}
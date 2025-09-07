use std::net::TcpListener;
use std::process::Command;
use std::time::Duration;
use tokio::time::sleep;
use redis::{Client, AsyncCommands};
use tracing::info;

pub async fn wait_for_redis() {
    let client = Client::open("redis://127.0.0.1:6379").unwrap();
    loop {
        match client.get_async_connection().await {
            Ok(_) => break,
            Err(e) => {
                info!("Waiting for Redis: {}", e);
                sleep(Duration::from_secs(1)).await;
            }
        }
    }
}

pub async fn clear_redis() {
    let client = Client::open("redis://127.0.0.1:6379").unwrap();
    let mut conn = client.get_async_connection().await.unwrap();
    let _: () = conn.flushall().await.unwrap();
}

pub fn get_available_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

pub async fn spawn_server(port: u16, server_id: &str) -> tokio::task::JoinHandle<()> {
    let server_id = server_id.to_string();
    tokio::spawn(async move {
        std::env::set_var("SERVER_ID", &server_id);
        std::env::set_var("PORT", port.to_string());
        socket_server::main().await.unwrap();
    })
}

pub async fn spawn_api(port: u16) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        std::env::set_var("API_PORT", port.to_string());
        api::main().await.unwrap();
    })
}

pub async fn login_user(api_port: u16, username: &str) -> (String, String, common::ServerLocation) {
    let client = reqwest::Client::new();
    let res = client
        .post(&format!("http://127.0.0.1:{}/auth/login", api_port))
        .json(&serde_json::json!({
            "username": username,
            "password": "pass"
        }))
        .send()
        .await
        .unwrap();

    let json: serde_json::Value = res.json().await.unwrap();
    let user_id = json["user_id"].as_str().unwrap().to_string();
    let token = json["token"].as_str().unwrap().to_string();
    let server_hint = serde_json::from_value::<common::ServerLocation>(json["server_hint"].clone()).unwrap();

    (user_id, token, server_hint)
}
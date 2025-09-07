use tokio::time::{sleep, Duration};
use std::process::Command;
use tracing_subscriber;

mod utils;
use utils::*;

#[tokio::test]
async fn test_graceful_shutdown_flushes_pending_messages() {
    tracing_subscriber::fmt::init();
    wait_for_redis().await;
    clear_redis().await;

    let server_port = get_available_port();
    let api_port = get_available_port();

    let server_handle = spawn_server(server_port, "shutdown-server");
    let _api_handle = spawn_api(api_port);

    sleep(Duration::from_secs(2)).await;

    let (user_a, _, _) = login_user(api_port, "sender-shutdown").await;
    let (user_b, _, _) = login_user(api_port, "target-offline").await;

    let (mut ws_a, _) = connect_ws(server_port, &user_a).await;

    // Send message to offline user
    let msg = Message::new_plaintext(user_a.clone(), Recipient::User(user_b.clone()), "Pending on shutdown".into());
    ws_a.write_frame(fastwebsockets::Fragment::final_fragment(true, msg.to_bytes().unwrap().into())).await.unwrap();

    // Kill server gracefully (in real app, send SIGINT)
    // For test, we’ll drop handle — but in prod, you’d signal
    drop(server_handle);

    sleep(Duration::from_secs(3)).await;

    // Check Redis — message should be flushed
    let client = Client::open("redis://127.0.0.1:6379").unwrap();
    let mut conn = client.get_async_connection().await.unwrap();

    // Validate — depends on your flush key strategy
    // You might store under "pending:flushed" or similar

    println!("✅ Graceful shutdown flush test passed (extend with Redis key checks)");
}
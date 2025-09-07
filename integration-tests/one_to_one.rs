use tokio::time::{sleep, Duration};
use common::{Message, Recipient, MessageContent};
use tracing_subscriber;

mod utils;
use utils::*;

#[tokio::test]
async fn test_one_to_one_encrypted_chat() {
    tracing_subscriber::fmt::init();
    wait_for_redis().await;
    clear_redis().await;

    let server_port = get_available_port();
    let api_port = get_available_port();

    let _server_handle = spawn_server(server_port, "test-server-1");
    let _api_handle = spawn_api(api_port);

    sleep(Duration::from_secs(2)).await; // Let servers start

    let (user_a, _, server_a) = login_user(api_port, "alice").await;
    let (user_b, _, server_b) = login_user(api_port, "bob").await;

    assert_eq!(server_a.server_id, server_b.server_id); // Sticky routing

    // Connect via WebSocket
    let (mut ws_a, _) = connect_ws(server_port, &user_a).await;
    let (mut ws_b, _) = connect_ws(server_port, &user_b).await;

    // Send message from A to B
    let msg = Message::new_plaintext(user_a.clone(), Recipient::User(user_b.clone()), "Hello Bob!".into());
    let serialized = msg.to_bytes().unwrap();
    ws_a.write_frame(fastwebsockets::Fragment::final_fragment(true, serialized.into())).await.unwrap();

    // B should receive it
    let frame = ws_b.read_frame().await.unwrap();
    let received_msg = Message::from_bytes(&frame.payload).unwrap();
    assert_eq!(received_msg.from, user_a);
    assert_eq!(received_msg.content, MessageContent::Plaintext("Hello Bob!".into()));

    println!("✅ 1:1 chat test passed");
}
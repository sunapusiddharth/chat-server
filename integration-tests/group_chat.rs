use tokio::time::{sleep, Duration};
use common::{Message, Recipient, GroupId};
use redis::{Client, AsyncCommands};
use tracing_subscriber;

mod utils;
use utils::*;

#[tokio::test]
async fn test_group_chat_redis_storage() {
    tracing_subscriber::fmt::init();
    wait_for_redis().await;
    clear_redis().await;

    let server_port = get_available_port();
    let api_port = get_available_port();

    let _server_handle = spawn_server(server_port, "test-server-1");
    let _api_handle = spawn_api(api_port);

    sleep(Duration::from_secs(2)).await;

    let (user_a, _, _) = login_user(api_port, "alice").await;
    let (user_b, _, _) = login_user(api_port, "bob").await;

    let group_id = "test-group-1".to_string();

    // Connect both
    let (mut ws_a, _) = connect_ws(server_port, &user_a).await;
    let (mut ws_b, _) = connect_ws(server_port, &user_b).await;

    // A sends to group
    let msg = Message::new_plaintext(user_a.clone(), Recipient::Group(group_id.clone()), "Group hello!".into());
    let serialized = msg.to_bytes().unwrap();
    ws_a.write_frame(fastwebsockets::Fragment::final_fragment(true, serialized.into())).await.unwrap();

    // B receives
    let frame = ws_b.read_frame().await.unwrap();
    let received_msg = Message::from_bytes(&frame.payload).unwrap();
    assert_eq!(received_msg.content, MessageContent::Plaintext("Group hello!".into()));

    // Check Redis storage
    let client = Client::open("redis://127.0.0.1:6379").unwrap();
    let mut conn = client.get_async_connection().await.unwrap();
    let key = format!("group:{}:messages", group_id);
    let msgs: Vec<String> = conn.zrevrange(&key, 0, 0).await.unwrap();
    assert_eq!(msgs.len(), 1);

    let stored_msg: Message = serde_json::from_str(&msgs[0]).unwrap();
    assert_eq!(stored_msg.content, MessageContent::Plaintext("Group hello!".into()));

    println!("✅ Group chat + Redis storage test passed");
}
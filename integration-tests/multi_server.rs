use tokio::time::{sleep, Duration};
use common::{Message, Recipient};
use tracing_subscriber;

mod utils;
use utils::*;

#[tokio::test]
async fn test_cross_server_message_routing() {
    tracing_subscriber::fmt::init();
    wait_for_redis().await;
    clear_redis().await;

    let server1_port = get_available_port();
    let server2_port = get_available_port();
    let api_port = get_available_port();

    let _server1 = spawn_server(server1_port, "server-1");
    let _server2 = spawn_server(server2_port, "server-2");
    let _api_handle = spawn_api(api_port);

    sleep(Duration::from_secs(3)).await;

    let (user_a, _, _) = login_user(api_port, "user-on-server1").await;
    let (user_b, _, _) = login_user(api_port, "user-on-server2").await;

    // We assume routing logic assigns A→server1, B→server2 via consistent hash
    // Connect A to server1, B to server2
    let (mut ws_a, _) = connect_ws(server1_port, &user_a).await;
    let (mut ws_b, _) = connect_ws(server2_port, &user_b).await;

    // A sends to B (cross-server)
    let msg = Message::new_plaintext(user_a.clone(), Recipient::User(user_b.clone()), "Cross-server hello!".into());
    ws_a.write_frame(fastwebsockets::Fragment::final_fragment(true, msg.to_bytes().unwrap().into())).await.unwrap();

    // B should receive it via Redis Pub/Sub
    let frame = tokio::time::timeout(Duration::from_secs(5), ws_b.read_frame()).await.unwrap().unwrap();
    let received_msg = Message::from_bytes(&frame.payload).unwrap();
    assert_eq!(received_msg.from, user_a);
    assert_eq!(received_msg.content, MessageContent::Plaintext("Cross-server hello!".into()));

    println!("✅ Cross-server message routing test passed");
}
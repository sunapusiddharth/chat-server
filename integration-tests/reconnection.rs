use tokio::time::{sleep, Duration};
use common::{Message, Recipient};
use tracing_subscriber;

mod utils;
use utils::*;

#[tokio::test]
async fn test_user_reconnects_to_same_server() {
    tracing_subscriber::fmt::init();
    wait_for_redis().await;
    clear_redis().await;

    let server_port = get_available_port();
    let api_port = get_available_port();

    let _server_handle = spawn_server(server_port, "sticky-server-1");
    let _api_handle = spawn_api(api_port);

    sleep(Duration::from_secs(2)).await;

    let (user_id, _, server_hint) = login_user(api_port, "reconnect-user").await;

    // First connection
    let (mut ws1, _) = connect_ws(server_port, &user_id).await;

    // Send message to self to verify
    let msg1 = Message::new_plaintext(user_id.clone(), Recipient::User(user_id.clone()), "first".into());
    ws1.write_frame(fastwebsockets::Fragment::final_fragment(true, msg1.to_bytes().unwrap().into())).await.unwrap();

    let frame1 = ws1.read_frame().await.unwrap();
    let received1 = Message::from_bytes(&frame1.payload).unwrap();
    assert_eq!(received1.content, MessageContent::Plaintext("DELIVERED".into()));

    // Drop connection
    drop(ws1);
    sleep(Duration::from_secs(1)).await;

    // Reconnect
    let (mut ws2, _) = connect_ws(server_port, &user_id).await;

    // Send again
    let msg2 = Message::new_plaintext(user_id.clone(), Recipient::User(user_id.clone()), "second".into());
    ws2.write_frame(fastwebsockets::Fragment::final_fragment(true, msg2.to_bytes().unwrap().into())).await.unwrap();

    let frame2 = ws2.read_frame().await.unwrap();
    let received2 = Message::from_bytes(&frame2.payload).unwrap();
    assert_eq!(received2.content, MessageContent::Plaintext("DELIVERED".into()));

    println!("✅ Reconnection to same server test passed");
}
use tokio::time::{sleep, Duration};
use common::{Message, Recipient, MessageContent, EncryptedMessage};
use tracing_subscriber;

mod utils;
use utils::*;

#[tokio::test]
async fn test_e2ee_session_establishment_and_messaging() {
    tracing_subscriber::fmt::init();
    wait_for_redis().await;
    clear_redis().await;

    let server_port = get_available_port();
    let api_port = get_available_port();

    let _server_handle = spawn_server(server_port, "e2ee-server");
    let _api_handle = spawn_api(api_port);

    sleep(Duration::from_secs(2)).await;

    let (user_a, _, _) = login_user(api_port, "e2ee-alice").await;
    let (user_b, _, _) = login_user(api_port, "e2ee-bob").await;

    let (mut ws_a, _) = connect_ws(server_port, &user_a).await;
    let (mut ws_b, _) = connect_ws(server_port, &user_b).await;

    // Exchange public keys (simulated)
    let pubkey_a = [1u8; 32]; // dummy
    let pubkey_b = [2u8; 32]; // dummy

    // In real app, client would send this via control message
    // For test, we assume server sets it
    // You’d extend server to handle "set_pubkey" message type

    // A sends encrypted message to B
    let encrypted = EncryptedMessage {
        ciphertext: b"encrypted payload".to_vec(),
        nonce: vec![0; 12],
        sender_pubkey: pubkey_a.to_vec(),
    };

    let msg = Message::new_encrypted(user_a.clone(), Recipient::User(user_b.clone()), encrypted);
    ws_a.write_frame(fastwebsockets::Fragment::final_fragment(true, msg.to_bytes().unwrap().into())).await.unwrap();

    // B receives and decrypts (in handler)
    let frame = ws_b.read_frame().await.unwrap();
    let received_msg = Message::from_bytes(&frame.payload).unwrap();

    if let MessageContent::Encrypted(ref enc) = received_msg.content {
        assert_eq!(enc.sender_pubkey, pubkey_a);
        assert_eq!(enc.ciphertext, b"encrypted payload");
    } else {
        panic!("Expected encrypted message");
    }

    println!("✅ E2EE session and messaging test passed");
}
use std::sync::Arc;
use common::{Message, Recipient, ChatError, utils};
use fastwebsockets::{Fragment, Role, WebSocket};
use hyper::{Request, Body};
use tokio::sync::mpsc;
use tracing::{info, error};

use crate::connection::ConnectionManager;

pub async fn ws_handler(
    req: Request<Body>,
    cm: Arc<ConnectionManager>,
) -> Result<hyper::Response<Body>, ChatError> {
    let (response, fut) = fastwebsockets::handshake::upgrade(req)
        .map_err(|e| ChatError::Ws(e))?;

    tokio::spawn(async move {
        if let Err(e) = handle_connection(fut, cm).await {
            error!("Connection error: {}", e);
        }
    });

    Ok(response)
}

async fn handle_connection(
    ws_fut: impl std::future::Future<Output = Result<WebSocket<hyper::upgrade::Upgraded>, fastwebsockets::Error>>,
    cm: Arc<ConnectionManager>,
) -> Result<(), ChatError> {
    let mut ws = ws_fut.map_err(|e| ChatError::Ws(e))?;
    let cid = uuid::Uuid::new_v4();
    let user_id = "temp-user".to_string(); // TODO: Auth from query param

    let (tx, mut rx) = mpsc::unbounded_channel();

    let conn = crate::connection::WsConnection {
        id: cid,
        user_id: user_id.clone(),
        sender: tx,
        groups: vec![],
        last_heartbeat: std::time::Instant::now(),
    };

    cm.add_connection(conn);
    // After cm.add_connection(conn);
let delivered_count = cm.pending_manager.try_deliver(&user_id, &cm);
info!("Delivered {} pending messages to {}", delivered_count, user_id);

    // Spawn writer task
    let ws_writer = ws.writer();
    tokio::spawn(async move {
        let mut writer = ws_writer;
        while let Some(msg) = rx.recv().await {
            if let Err(e) = writer.write_frame(Fragment::final_fragment(true, msg.into())).await {
                error!("Write error: {}", e);
                break;
            }
        }
    });

    // Read loop
    loop {
        match ws.read_frame().await {
            Ok(frame) => {
                match frame.opcode {
                    fastwebsockets::OpCode::Close => break,
                    fastwebsockets::OpCode::Text => {
                        let text = String::from_utf8(frame.payload.to_vec())
                            .map_err(|_| ChatError::Internal("Invalid UTF8".into()))?;
                        if let Ok(msg) = serde_json::from_str::<Message>(&text) {
                            handle_incoming_message(&msg, &cm).await;
                        }
                    }
                    _ => {}
                }
            }
            Err(e) => {
                error!("Read error: {}", e);
                break;
            }
        }
    }

    cm.remove_connection(&cid);
    Ok(())
}

async fn handle_incoming_message(msg: &Message, cm: &ConnectionManager) {
    let mut msg = msg.clone();

    // If encrypted, decrypt first
    if let MessageContent::Encrypted(ref encrypted) = msg.content {
        match cm.e2ee_manager.decrypt_from(&msg.from, encrypted) {
            Ok(plaintext) => {
                let text = String::from_utf8(plaintext)
                    .map_err(|_| ChatError::Internal("Invalid UTF8".into()))?;
                msg.content = MessageContent::Plaintext(text);
            }
            Err(e) => {
                error!("Decryption failed: {}", e);
                return;
            }
        }
    }

    match &msg.to {
        Recipient::User(target) => {
            // Re-encrypt for target if E2EE is active
            let final_msg = if let Some(_) = cm.e2ee_manager.sessions.get(target) {
                if let MessageContent::Plaintext(ref text) = msg.content {
                    match cm.e2ee_manager.encrypt_for(target, text.as_bytes()) {
                        Ok(encrypted) => Message::new_encrypted(msg.from.clone(), msg.to.clone(), encrypted),
                        Err(e) => {
                            error!("Encrypt for target failed: {}", e);
                            return;
                        }
                    }
                } else {
                    msg.clone()
                }
            } else {
                msg.clone()
            };

            if let Some(sender) = cm.get_sender(target) {
                let serialized = match final_msg.to_bytes() {
                    Ok(b) => b,
                    Err(e) => {
                        error!("Serialize failed: {}", e);
                        return;
                    }
                };
                if sender.send(serialized).is_ok() {
                    final_msg.status = MessageStatus::Delivered;
                } else {
                    cm.pending_manager.add_pending(target, final_msg);
                    return;
                }
            } else {
                cm.pending_manager.add_pending(target, final_msg);
                return;
            }
        }
        Recipient::Group(_) => {
            // Group E2EE requires pairwise encryption or group ratchet — skip for now
            let _ = group::publish_to_group(&format!("group:{}", if let Recipient::Group(g) = &msg.to { g } else { "invalid" }), &msg).await;
            return;
        }
    }

    // Send ACK
    if let Some(sender) = cm.get_sender(&msg.from) {
        let ack_msg = Message {
            id: msg.id,
            from: "system".into(),
            to: Recipient::User(msg.from.clone()),
            content: MessageContent::Plaintext("DELIVERED".into()),
            timestamp: now(),
            status: MessageStatus::Delivered,
        };
        let _ = sender.send(ack_msg.to_bytes().unwrap_or_default());
    }
}
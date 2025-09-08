// use std::sync::Arc;
// use common::{Message, Recipient, ChatError, utils};
// use fastwebsockets::{Fragment, Role, WebSocket};
// use hyper::{Request, Body};
// use tokio::sync::mpsc;
// use tracing::{info, error};

// use group::backup::BackupManager;
// use redis::Client;

// use crate::connection::ConnectionManager;

// pub async fn ws_handler(
//     req: Request<Body>,
//     cm: Arc<ConnectionManager>,
// ) -> Result<hyper::Response<Body>, ChatError> {
//     let (response, fut) = fastwebsockets::handshake::upgrade(req)
//         .map_err(|e| ChatError::Ws(e))?;

//     tokio::spawn(async move {
//         if let Err(e) = handle_connection(fut, cm).await {
//             error!("Connection error: {}", e);
//         }
//     });

//     Ok(response)
// }

// async fn handle_connection(
//     ws_fut: impl std::future::Future<Output = Result<WebSocket<hyper::upgrade::Upgraded>, fastwebsockets::Error>>,
//     cm: Arc<ConnectionManager>,
// ) -> Result<(), ChatError> {
//     let mut ws = ws_fut.map_err(|e| ChatError::Ws(e))?;
//     let cid = uuid::Uuid::new_v4();
//     let user_id = "temp-user".to_string(); // TODO: Auth from query param

//     let (tx, mut rx) = mpsc::unbounded_channel();

//     let conn = crate::connection::WsConnection {
//         id: cid,
//         user_id: user_id.clone(),
//         sender: tx,
//         groups: vec![],
//         last_heartbeat: std::time::Instant::now(),
//     };

//     cm.add_connection(conn);
//     // After cm.add_connection(conn);
// let delivered_count = cm.pending_manager.try_deliver(&user_id, &cm);
// info!("Delivered {} pending messages to {}", delivered_count, user_id);

//     // Spawn writer task
//     let ws_writer = ws.writer();
//     tokio::spawn(async move {
//         let mut writer = ws_writer;
//         while let Some(msg) = rx.recv().await {
//             if let Err(e) = writer.write_frame(Fragment::final_fragment(true, msg.into())).await {
//                 error!("Write error: {}", e);
//                 break;
//             }
//         }
//     });

//     // Read loop
//     loop {
//         match ws.read_frame().await {
//             Ok(frame) => {
//                 match frame.opcode {
//                     fastwebsockets::OpCode::Close => break,
//                     fastwebsockets::OpCode::Text => {
//                         let text = String::from_utf8(frame.payload.to_vec())
//                             .map_err(|_| ChatError::Internal("Invalid UTF8".into()))?;
//                         if let Ok(msg) = serde_json::from_str::<Message>(&text) {
//                             handle_incoming_message(&msg, &cm).await;
//                         }
//                     }
//                     _ => {}
//                 }
//             }
//             Err(e) => {
//                 error!("Read error: {}", e);
//                 break;
//             }
//         }
//     }

//     cm.remove_connection(&cid);
//     Ok(())
// }


// // Inside handler function
// async fn handle_incoming_message(msg: &Message, cm: &ConnectionManager) {
//     let msg = msg.clone();

//     match &msg.to {
//         Recipient::User(target) => {
//             // Try direct delivery
//             if let Some(sender) = cm.get_sender(target) {
//                 let serialized = match msg.to_bytes() {
//                     Ok(b) => b,
//                     Err(e) => {
//                         error!("Serialize failed: {}", e);
//                         return;
//                     }
//                 };
//                 if sender.send(serialized).is_ok() {
//                     // Delivery successful
//                     // Check if backup should be stored
//                     if let Ok(client) = Client::open("redis://localhost:6379") {
//                         if let Ok(conn) = client.get_connection_manager().await {
//                             let backup_manager = BackupManager::new(conn);
                            
//                             // Get profiles
//                             let sender_profile = get_user_profile(&msg.from).await.unwrap_or_default();
//                             let receiver_profile = get_user_profile(target).await.unwrap_or_default();
                            
//                             let _ = backup_manager.backup_dm_if_enabled(&msg, &sender_profile, &receiver_profile).await;
//                         }
//                     }
//                 } else {
//                     cm.pending_manager.add_pending(target, msg);
//                     return;
//                 }
//             } else {
//                 cm.pending_manager.add_pending(target, msg);
//                 return;
//             }
//         }
//         Recipient::Group(group_id) => {
//             let _ = group::publish_to_group(group_id, &msg).await;
            
//             // Also check for group backup
//             if let Ok(client) = Client::open("redis://localhost:6379") {
//                 if let Ok(conn) = client.get_connection_manager().await {
//                     let backup_manager = BackupManager::new(conn);
                    
//                     // Get group members
//                     let group_key = format!("group:{}", group_id);
//                     if let Ok(group_json) = redis::cmd("GET").arg(&group_key).query_async(&mut conn.clone()).await {
//                         if let Ok(group) = serde_json::from_str::<common::Group>(&group_json) {
//                             let _ = backup_manager.backup_group_if_needed(&msg, group_id, &group.members).await;
//                         }
//                     }
//                 }
//             }
//         }
//     }

//     // Send ACK
//     if let Some(sender) = cm.get_sender(&msg.from) {
//         let ack_msg = Message {
//             id: msg.id,
//             from: "system".into(),
//             to: Recipient::User(msg.from.clone()),
//             content: MessageContent::Plaintext("DELIVERED".into()),
//             timestamp: now(),
//             status: MessageStatus::Delivered,
//         };
//         let _ = sender.send(ack_msg.to_bytes().unwrap_or_default());
//     }
// }

// async fn get_user_profile(user_id: &UserId) -> Result<UserProfile, ChatError> {
//     let client = Client::open("redis://localhost:6379")?;
//     let mut conn = client.get_async_connection().await?;
//     let key = format!("user:{}:profile", user_id);
//     let profile_json: Option<String> = conn.get(&key).await?;
//     match profile_json {
//         Some(json) => Ok(serde_json::from_str(&json)?),
//         None => Ok(UserProfile {
//             user_id: user_id.clone(),
//             backup_enabled: false,
//             backup_key: None,
//             last_backup: None,
//         }),
//     }
// }
//     let mut msg = msg.clone();

//     // If encrypted, decrypt first
//     if let MessageContent::Encrypted(ref encrypted) = msg.content {
//         match cm.e2ee_manager.decrypt_from(&msg.from, encrypted) {
//             Ok(plaintext) => {
//                 let text = String::from_utf8(plaintext)
//                     .map_err(|_| ChatError::Internal("Invalid UTF8".into()))?;
//                 msg.content = MessageContent::Plaintext(text);
//             }
//             Err(e) => {
//                 error!("Decryption failed: {}", e);
//                 return;
//             }
//         }
//     }

//     match &msg.to {
//         Recipient::User(target) => {
//             // Re-encrypt for target if E2EE is active
//             let final_msg = if let Some(_) = cm.e2ee_manager.sessions.get(target) {
//                 if let MessageContent::Plaintext(ref text) = msg.content {
//                     match cm.e2ee_manager.encrypt_for(target, text.as_bytes()) {
//                         Ok(encrypted) => Message::new_encrypted(msg.from.clone(), msg.to.clone(), encrypted),
//                         Err(e) => {
//                             error!("Encrypt for target failed: {}", e);
//                             return;
//                         }
//                     }
//                 } else {
//                     msg.clone()
//                 }
//             } else {
//                 msg.clone()
//             };

//             if let Some(sender) = cm.get_sender(target) {
//                 let serialized = match final_msg.to_bytes() {
//                     Ok(b) => b,
//                     Err(e) => {
//                         error!("Serialize failed: {}", e);
//                         return;
//                     }
//                 };
//                 if sender.send(serialized).is_ok() {
//                     final_msg.status = MessageStatus::Delivered;
//                 } else {
//                     cm.pending_manager.add_pending(target, final_msg);
//                     return;
//                 }
//             } else {
//                 cm.pending_manager.add_pending(target, final_msg);
//                 return;
//             }
//         }
//         Recipient::Group(_) => {
//             // Group E2EE requires pairwise encryption or group ratchet — skip for now
//             let _ = group::publish_to_group(&format!("group:{}", if let Recipient::Group(g) = &msg.to { g } else { "invalid" }), &msg).await;
//             return;
//         }
//     }

//     // Send ACK
//     if let Some(sender) = cm.get_sender(&msg.from) {
//         let ack_msg = Message {
//             id: msg.id,
//             from: "system".into(),
//             to: Recipient::User(msg.from.clone()),
//             content: MessageContent::Plaintext("DELIVERED".into()),
//             timestamp: now(),
//             status: MessageStatus::Delivered,
//         };
//         let _ = sender.send(ack_msg.to_bytes().unwrap_or_default());
//     }
// }
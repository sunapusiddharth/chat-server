use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};
use bincode::{serialize, deserialize};
use rand::RngCore;
use rand::rngs::OsRng;
use blake3;
use x25519_dalek::{PublicKey, StaticSecret, SharedSecret};
use aes_gcm_siv::{
    Aes256GcmSiv,
    aead::{Aead, KeyInit, generic_array::GenericArray},
};
use zeroize::Zeroize;
use std::ops::Drop;
use crate::ChatError;

// Type aliases
pub type UserId = String;
pub type ServerId = String;
pub type GroupId = String;
pub type ConnectionId = Uuid;

// Core models
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: UserId,
    pub username: String,
    pub last_seen: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Message {
    pub id: Uuid,
    pub from: UserId,
    pub to: Recipient,
    pub content: MessageContent,
    pub timestamp: DateTime<Utc>,
    pub status: MessageStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MessageContent {
    Plaintext(String),
    Encrypted(EncryptedMessage),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub enum MessageStatus {
    #[default]
    Pending,
    Delivered,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize,PartialEq)]
pub enum Recipient {
    User(UserId),
    Group(GroupId),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
    pub members: Vec<UserId>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerLocation {
    pub server_id: ServerId,
    pub host: String,
    pub port: u16,
    pub last_updated: DateTime<Utc>,
}

// Encryption models
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EncryptedMessage {
    pub ciphertext: Vec<u8>,
    pub nonce: Vec<u8>,
    pub sender_pubkey: Vec<u8>,
}

#[derive(Clone, Zeroize)]
#[zeroize(drop)]
pub struct SessionKey {
    key: [u8; 32],
}

impl SessionKey {
    pub fn new() -> Self {
        let mut key = [0u8; 32];
        let mut rng = OsRng;
        rng.fill_bytes(&mut key);
        Self { key }
    }

    pub fn from_shared_secret(shared: &[u8]) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(shared);
        let key = *hasher.finalize().as_bytes();
        Self { key }
    }

    pub fn encrypt(&self, plaintext: &[u8]) -> Result<(Vec<u8>, Vec<u8>), ChatError> {
        let cipher = Aes256GcmSiv::new_from_slice(&self.key)
            .map_err(|_| ChatError::Internal("Cipher init failed".into()))?;

let mut nonce_bytes = [0u8; 12]; // 96-bit nonce
OsRng.fill_bytes(&mut nonce_bytes);
let nonce = GenericArray::from_slice(&nonce_bytes);

        let ciphertext = cipher.encrypt(&nonce, plaintext)
            .map_err(|_| ChatError::Internal("Encryption failed".into()))?;
        Ok((ciphertext, nonce.to_vec()))
    }

    pub fn decrypt(&self, ciphertext: &[u8], nonce: &[u8]) -> Result<Vec<u8>, ChatError> {
        let cipher = Aes256GcmSiv::new_from_slice(&self.key)
            .map_err(|_| ChatError::Internal("Cipher init failed".into()))?;
        let plaintext = cipher.decrypt(nonce.into(), ciphertext)
            .map_err(|_| ChatError::Internal("Decryption failed".into()))?;
        Ok(plaintext)
    }
}

#[derive(Clone)]
pub struct E2EESession {
    my_secret: StaticSecret,
    their_pubkey: Option<PublicKey>,
    session_key: Option<SessionKey>,
}

impl E2EESession {
    pub fn new() -> Self {
        Self {
            my_secret: StaticSecret::new(&mut OsRng),
            their_pubkey: None,
            session_key: None,
        }
    }

    pub fn my_pubkey(&self) -> PublicKey {
        PublicKey::from(&self.my_secret)
    }

    pub fn set_their_pubkey(&mut self, pubkey_bytes: &[u8]) -> Result<(), ChatError> {
        let pubkey_array: [u8; 32] = pubkey_bytes
    .try_into()
    .map_err(|_| ChatError::Internal("Invalid public key length".into()))?;

let pubkey = PublicKey::from(pubkey_array);
        self.their_pubkey = Some(pubkey);
        self.derive_session_key();
        Ok(())
    }

    fn derive_session_key(&mut self) {
        if let Some(their_pubkey) = &self.their_pubkey {
            let shared_secret = self.my_secret.diffie_hellman(their_pubkey);
            self.session_key = Some(SessionKey::from_shared_secret(shared_secret.as_bytes()));
        }
    }

    pub fn encrypt(&self, plaintext: &[u8]) -> Result<EncryptedMessage, ChatError> {
        if let Some(key) = &self.session_key {
            let (ciphertext, nonce) = key.encrypt(plaintext)?;
            Ok(EncryptedMessage {
                ciphertext,
                nonce,
                sender_pubkey: self.my_pubkey().to_bytes().to_vec(),
            })
        } else {
            Err(ChatError::Internal("Session key not derived".into()))
        }
    }

    pub fn decrypt(&self, encrypted: &EncryptedMessage) -> Result<Vec<u8>, ChatError> {
        if let Some(key) = &self.session_key {
            key.decrypt(&encrypted.ciphertext, &encrypted.nonce)
        } else {
            Err(ChatError::Internal("Session key not derived".into()))
        }
    }
}

// Message serialization helpers
impl Message {
    pub fn to_bytes(&self) -> Result<Vec<u8>, ChatError> {
        serialize(self).map_err(|e| ChatError::Internal(format!("Bincode serialize: {}", e)))
    }

    pub fn from_bytes(data: &[u8]) -> Result<Self, ChatError> {
        deserialize(data).map_err(|e| ChatError::Internal(format!("Bincode deserialize: {}", e)))
    }

    pub fn new_plaintext(from: UserId, to: Recipient, content: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            from,
            to,
            content: MessageContent::Plaintext(content),
            timestamp: Utc::now(),
            status: MessageStatus::Pending,
        }
    }

    pub fn new_encrypted(from: UserId, to: Recipient, encrypted: EncryptedMessage) -> Self {
        Self {
            id: Uuid::new_v4(),
            from,
            to,
            content: MessageContent::Encrypted(encrypted),
            timestamp: Utc::now(),
            status: MessageStatus::Pending,
        }
    }
}



#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct UserProfile {
    pub user_id: UserId,
    pub backup_enabled: bool,
    pub backup_key: Option<String>, // Optional E2EE key for backup encryption
    pub last_backup: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GroupBackupMetadata {
    pub group_id: GroupId,
    pub backup_owner: UserId, // Who triggered the backup
    pub last_backup: DateTime<Utc>,
    pub message_count: u64,
}


#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MediaPayload {
    pub r#type: String, // "image", "video", "file"
    pub url: String,
    pub hash: String,
    pub caption: Option<String>,
    pub size: Option<u64>,
    pub duration: Option<u32>, // for video/audio
}

// // Then in send_direct_message:
// if let (Some(media_url), Some(media_hash)) = (payload.media_url, payload.media_hash) {
//     let media_payload = MediaPayload {
//         r#type: payload.content_type.unwrap_or("file".to_string()),
//         url: media_url,
//         hash: media_hash,
//         caption: if !payload.content.is_empty() { Some(payload.content) } else { None },
//         size: None,
//         duration: None,
//     };
//     let json = serde_json::to_string(&media_payload).unwrap_or_default();
//     MessageContent::Plaintext(json)
// } else {
//     MessageContent::Plaintext(payload.content)
// }
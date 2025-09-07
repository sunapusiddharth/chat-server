use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};

pub type UserId = String;
pub type ServerId = String;
pub type GroupId = String;
pub type ConnectionId = Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: UserId,
    pub username: String,
    pub last_seen: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: Uuid,
    pub from: UserId,
    pub to: Recipient,
    pub content: String,
    pub timestamp: DateTime<Utc>,
        pub status: MessageStatus,

}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MessageContent {
    Plaintext(String),
    Encrypted(EncryptedMessage),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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


use serde::{Deserialize, Serialize};
use bincode::{serialize, deserialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Message {
    pub id: Uuid,
    pub from: UserId,
    pub to: Recipient,
    pub content: String,
    pub timestamp: DateTime<Utc>,
    pub status: MessageStatus, // NEW
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub enum MessageStatus {
    #[default]
    Pending,
    Delivered,
    Failed,
}

// Helper for Bincode
impl Message {
    pub fn to_bytes(&self) -> Result<Vec<u8>, ChatError> {
        serialize(self).map_err(|e| ChatError::Internal(format!("Bincode serialize: {}", e)))
    }

    pub fn from_bytes( &[u8]) -> Result<Self, ChatError> {
        deserialize(data).map_err(|e| ChatError::Internal(format!("Bincode deserialize: {}", e)))
    }
     pub fn new_plaintext(from: UserId, to: Recipient, content: String) -> Self {
        Self {
            id: generate_message_id(),
            from,
            to,
            content: MessageContent::Plaintext(content),
            timestamp: now(),
            status: MessageStatus::Pending,
        }
    }

    pub fn new_encrypted(from: UserId, to: Recipient, encrypted: EncryptedMessage) -> Self {
        Self {
            id: generate_message_id(),
            from,
            to,
            content: MessageContent::Encrypted(encrypted),
            timestamp: now(),
            status: MessageStatus::Pending,
        }
    }
}


//encryption
use x25519_dalek::{PublicKey, StaticSecret};
use aes_gcm_siv::{
    Aes256GcmSiv,
    aead::{Aead, KeyInit, OsRng},
};
use zeroize::Zeroize;
use std::ops::Drop;

#[derive(Clone, Serialize, Deserialize)]
pub struct EncryptedMessage {
    pub ciphertext: Vec<u8>,
    pub nonce: Vec<u8>,
    pub sender_pubkey: Vec<u8>, // X25519 public key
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
        rand::RngCore::fill_bytes(&mut rng, &mut key);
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
        let nonce = Aes256GcmSiv::generate_nonce(&mut OsRng);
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
        let pubkey = PublicKey::from(pubkey_bytes);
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
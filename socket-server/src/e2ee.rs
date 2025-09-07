use dashmap::DashMap;
use common::{UserId, E2EESession, EncryptedMessage, ChatError};
use std::sync::Arc;

pub struct E2EESessionManager {
    sessions: Arc<DashMap<UserId, E2EESession>>,
}

impl E2EESessionManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(DashMap::new()),
        }
    }

    pub fn get_or_create_session(&self, user_id: &UserId) -> E2EESession {
        self.sessions.entry(user_id.clone()).or_insert_with(E2EESession::new).clone()
    }

    pub fn set_peer_pubkey(&self, user_id: &UserId, pubkey: &[u8]) -> Result<(), ChatError> {
        if let Some(mut session) = self.sessions.get_mut(user_id) {
            session.set_their_pubkey(pubkey)?;
        } else {
            let mut session = E2EESession::new();
            session.set_their_pubkey(pubkey)?;
            self.sessions.insert(user_id.clone(), session);
        }
        Ok(())
    }

    pub fn encrypt_for(&self, user_id: &UserId, plaintext: &[u8]) -> Result<EncryptedMessage, ChatError> {
        if let Some(session) = self.sessions.get(user_id) {
            session.encrypt(plaintext)
        } else {
            Err(ChatError::Internal("No E2EE session".into()))
        }
    }

    pub fn decrypt_from(&self, user_id: &UserId, encrypted: &EncryptedMessage) -> Result<Vec<u8>, ChatError> {
        if let Some(session) = self.sessions.get(user_id) {
            session.decrypt(encrypted)
        } else {
            Err(ChatError::Internal("No E2EE session".into()))
        }
    }
}
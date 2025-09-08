// group/src/backup.rs
use common::{
    GroupId, UserId, Message, UserProfile, GroupBackupMetadata, ChatError, now,
    types::Message as CommonMessage, // Avoid confusion
};
use redis::{AsyncCommands, aio::ConnectionManager};
use std::sync::Arc;
use tracing::{info, warn, error};

pub struct BackupManager {
    conn: Arc<ConnectionManager>,
}

impl BackupManager {
    pub fn new(conn: Arc<ConnectionManager>) -> Self {
        Self { conn }
    }

    // For DM: if sender OR receiver has backup enabled → store
    pub async fn backup_dm_if_enabled(
        &self,
        msg: &CommonMessage,
        sender_profile: &UserProfile,
        receiver_profile: &UserProfile,
    ) -> Result<(), ChatError> {
        if !sender_profile.backup_enabled && !receiver_profile.backup_enabled {
            info!(
                "Skipping DM backup: neither {} nor {} has backup enabled",
                msg.from, msg.to
            );
            return Ok(());
        }

        let key = format!("backup:dm:{}:{}", msg.from, msg.to);
        let reverse_key = format!("backup:dm:{}:{}", msg.to, msg.from);

        let msg_json = serde_json::to_string(msg)
            .map_err(|e| ChatError::Internal(format!("Failed to serialize message: {}", e)))?;

        let ts = msg.timestamp.timestamp();

        // Store in both directions
        let _: () = self.conn.zadd(&key, &msg_json, ts).await
            .map_err(|e| ChatError::Redis(e))?;
        let _: () = self.conn.zadd(&reverse_key, &msg_json, ts).await
            .map_err(|e| ChatError::Redis(e))?;

        // Trim to last 10000 messages
        let _: () = self.conn.zremrangebyrank(&key, 0, -10001).await
            .map_err(|e| ChatError::Redis(e))?;
        let _: () = self.conn.zremrangebyrank(&reverse_key, 0, -10001).await
            .map_err(|e| ChatError::Redis(e))?;

        info!(
            "DM backed up: from={} to={} backup_enabled_sender={} backup_enabled_receiver={}",
            msg.from,
            msg.to,
            sender_profile.backup_enabled,
            receiver_profile.backup_enabled
        );

        Ok(())
    }

    // For Group: only store if at least one member has backup enabled
    // And only store once (canonical backup)
    pub async fn backup_group_if_needed(
        &self,
        msg: &CommonMessage,
        group_id: &GroupId,
        members: &[UserId],
    ) -> Result<(), ChatError> {
        // Check if any member has backup enabled
        let mut backup_enabled_members = Vec::new();
        
        for member in members {
            let profile_key = format!("user:{}:profile", member);
            match self.conn.get::<_, Option<String>>(&profile_key).await {
                Ok(Some(profile_json)) => {
                    match serde_json::from_str::<UserProfile>(&profile_json) {
                        Ok(profile) if profile.backup_enabled => {
                            backup_enabled_members.push(member.clone());
                        }
                        Ok(_) => {} // backup not enabled
                        Err(e) => {
                            warn!("Failed to parse profile for {}: {}", member, e);
                        }
                    }
                }
                Ok(None) => {
                    // No profile — assume backup disabled
                }
                Err(e) => {
                    error!("Redis error getting profile for {}: {}", member, e);
                }
            }
        }

        if backup_enabled_members.is_empty() {
            info!("Skipping group backup: no member has backup enabled for group {}", group_id);
            return Ok(());
        }

        // Choose canonical backup owner (lexicographically smallest user_id)
        let backup_owner = backup_enabled_members
            .iter()
            .min()
            .unwrap() // Safe because we checked is_empty()
            .clone();

        // Store under group backup key
        let backup_key = format!("backup:group:{}", group_id);
        
        let msg_json = serde_json::to_string(msg)
            .map_err(|e| ChatError::Internal(format!("Failed to serialize group message: {}", e)))?;
        
        let ts = msg.timestamp.timestamp();

        let _: () = self.conn.zadd(&backup_key, &msg_json, ts).await
            .map_err(|e| ChatError::Redis(e))?;
        let _: () = self.conn.zremrangebyrank(&backup_key, 0, -10001).await
            .map_err(|e| ChatError::Redis(e))?;

        // Update metadata
        let metadata_key = format!("backup:group:{}:meta", group_id);
        
        let current_meta: Option<GroupBackupMetadata> = match self.conn.get(&metadata_key).await {
            Ok(Some(meta_json)) => {
                match serde_json::from_str(&meta_json) {
                    Ok(meta) => Some(meta),
                    Err(e) => {
                        warn!("Failed to parse group backup metadata: {}", e);
                        None
                    }
                }
            }
            Ok(None) => None,
            Err(e) => {
                error!("Redis error getting group metadata: {}", e);
                None
            }
        };

        let new_meta = if let Some(mut meta) = current_meta {
            meta.last_backup = now();
            meta.message_count += 1;
            meta
        } else {
            GroupBackupMetadata {
                group_id: group_id.clone(),
                backup_owner,
                last_backup: now(),
                message_count: 1,
            }
        };

        let meta_json = serde_json::to_string(&new_meta)
            .map_err(|e| ChatError::Internal(format!("Failed to serialize metadata: {}", e)))?;
        
        let _: () = self.conn.set(&metadata_key, &meta_json).await
            .map_err(|e| ChatError::Redis(e))?;

        info!(
            "Group message backed up: group={} from={} backup_owner={}",
            group_id, msg.from, backup_owner
        );

        Ok(())
    }

    pub async fn get_dm_backup(
        &self,
        user_id: &UserId,
        peer_id: &UserId,
        limit: isize,
        before: Option<u64>,
    ) -> Result<Vec<CommonMessage>, ChatError> {
        let key = format!("backup:dm:{}:{}", user_id, peer_id);
        let before_score = before.unwrap_or(u64::MAX);

        let msgs: Vec<String> = self.conn
            .zrevrangebyscore(&key, before_score, 0)
            .await
            .map_err(|e| ChatError::Redis(e))?;

        let mut messages = Vec::with_capacity(msgs.len());
        for msg_str in msgs.into_iter().take(limit as usize) {
            match serde_json::from_str::<CommonMessage>(&msg_str) {
                Ok(msg) => messages.push(msg),
                Err(e) => {
                    warn!("Failed to deserialize DM backup message: {}", e);
                    continue;
                }
            }
        }

        messages.reverse();
        Ok(messages)
    }

    pub async fn get_group_backup(
        &self,
        group_id: &GroupId,
        limit: isize,
        before: Option<u64>,
    ) -> Result<Vec<CommonMessage>, ChatError> {
        let key = format!("backup:group:{}", group_id);
        let before_score = before.unwrap_or(u64::MAX);

        let msgs: Vec<String> = self.conn
            .zrevrangebyscore(&key, before_score, 0)
            .await
            .map_err(|e| ChatError::Redis(e))?;

        let mut messages = Vec::with_capacity(msgs.len());
        for msg_str in msgs.into_iter().take(limit as usize) {
            match serde_json::from_str::<CommonMessage>(&msg_str) {
                Ok(msg) => messages.push(msg),
                Err(e) => {
                    warn!("Failed to deserialize group backup message: {}", e);
                    continue;
                }
            }
        }

        messages.reverse();
        Ok(messages)
    }
}
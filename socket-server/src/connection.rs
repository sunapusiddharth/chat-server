use std::sync::Arc;
use std::time::Instant;
use dashmap::DashMap;
use common::{ConnectionId, UserId, GroupId, Message, Recipient, ChatError};
use fastwebsockets::{WebSocket, Role};
use tokio::sync::mpsc;
use tracing::error;

pub type WsSender = mpsc::UnboundedSender<Vec<u8>>;

#[derive(Clone)]
pub struct ConnectionManager {
    connections: Arc<DashMap<ConnectionId, WsConnection>>,
    user_to_conn: Arc<DashMap<UserId, ConnectionId>>,
    pending_manager: PendingMessageManager, // NEW

}

impl ConnectionManager {
    pub fn new(max_pending_per_user: usize, pending_ttl: u64) -> Self {
        Self {
            connections: Arc::new(DashMap::new()),
            user_to_conn: Arc::new(DashMap::new()),
                        pending_manager: PendingMessageManager::new(max_pending_per_user, pending_ttl),
                                    e2ee_manager: Arc::new(E2EESessionManager::new()), // NEW


        }
    }

    pub fn add_connection(&self, conn: WsConnection) {
        let cid = conn.id;
        let uid = conn.user_id.clone();
        self.connections.insert(cid, conn);
        self.user_to_conn.insert(uid, cid);
    }

    pub fn remove_connection(&self, cid: &ConnectionId) {
        if let Some(conn) = self.connections.remove(cid) {
            self.user_to_conn.remove(&conn.1.user_id);
        }
    }

    pub fn get_sender(&self, user_id: &UserId) -> Option<WsSender> {
        self.user_to_conn
            .get(user_id)
            .and_then(|cid| self.connections.get(&cid.value()).map(|c| c.sender.clone()))
            .map(|c| c.sender.clone())
    }

    pub fn add_user_to_group(&self, user_id: &UserId, group_id: GroupId) {
        if let Some(mut conn) = self.user_to_conn
            .get(user_id)
            .and_then(|cid| self.connections.get_mut(&cid.value()))
        {
            if !conn.groups.contains(&group_id) {
                conn.groups.push(group_id);
            }
        }
    }
}

pub struct WsConnection {
    pub id: ConnectionId,
    pub user_id: UserId,
    pub sender: WsSender,
    pub groups: Vec<GroupId>,
    pub last_heartbeat: Instant,
}


use tokio::time::{interval, Duration};
use dashmap::DashMap;
use std::collections::VecDeque;

#[derive(Clone)]
pub struct PendingMessageManager {
    // user_id → deque of pending messages + timestamp
    pending: Arc<DashMap<UserId, VecDeque<(Message, Instant)>>>,
    max_per_user: usize,
    ttl: Duration,
}

impl PendingMessageManager {
    pub fn new(max_per_user: usize, ttl_seconds: u64) -> Self {
        let pmm = Self {
            pending: Arc::new(DashMap::new()),
            max_per_user,
            ttl: Duration::from_secs(ttl_seconds),
        };

        // Spawn cleanup task
        let pending = pmm.pending.clone();
        tokio::spawn(async move {
            let mut interval = interval(Duration::from_secs(10));
            loop {
                interval.tick().await;
                pmm.cleanup_expired(&pending).await;
            }
        });

        pmm
    }

    async fn cleanup_expired(&self, pending: &DashMap<UserId, VecDeque<(Message, Instant)>>) {
        let now = Instant::now();
        for mut entry in pending.iter_mut() {
            entry.retain(|(_, ts)| now.duration_since(*ts) < self.ttl);
        }
    }

    pub fn add_pending(&self, user_id: &UserId, msg: Message) {
        let mut queue = self.pending.entry(user_id.clone()).or_default();
        if queue.len() >= self.max_per_user {
            // Flush oldest to Redis
            if let Some((old_msg, _)) = queue.pop_front() {
                let _ = group::fallback_to_redis(&old_msg);
            }
        }
        queue.push_back((msg, Instant::now()));
    }

    pub fn flush_all_for_user(&self, user_id: &UserId) -> Vec<Message> {
        self.pending.remove(user_id)
            .map(|(_, q)| q.into_iter().map(|(m, _)| m).collect())
            .unwrap_or_default()
    }

    pub fn try_deliver(&self, user_id: &UserId, cm: &ConnectionManager) -> usize {
        let mut delivered = 0;
        if let Some(mut queue) = self.pending.remove(user_id) {
            let mut still_pending = VecDeque::new();
            for (msg, ts) in queue.into_iter() {
                if let Some(sender) = cm.get_sender(user_id) {
                    let serialized = match msg.to_bytes() {
                        Ok(b) => b,
                        Err(_) => continue,
                    };
                    if sender.send(serialized).is_ok() {
                        delivered += 1;
                    } else {
                        still_pending.push_back((msg, ts));
                    }
                } else {
                    still_pending.push_back((msg, ts));
                }
            }
            if !still_pending.is_empty() {
                self.pending.insert(user_id.clone(), still_pending);
            }
        }
        delivered
    }
}
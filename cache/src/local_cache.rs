use std::time::{Instant, Duration};
use dashmap::DashMap;
use lru::LruCache;
use common::ChatError;

pub struct LocalCache<K, V> {
    cache: DashMap<K, (V, Instant)>,
    max_size: usize,
    ttl: Duration,
}

impl<K: std::hash::Hash + Eq + Clone, V: Clone> LocalCache<K, V> {
    pub fn new(max_size: usize, ttl_seconds: u64) -> Self {
        Self {
            cache: DashMap::new(),
            max_size,
            ttl: Duration::from_secs(ttl_seconds),
        }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        self.cache.get(key).and_then(|entry| {
            let (value, timestamp) = entry.value().clone();
            if Instant::now().duration_since(timestamp) < self.ttl {
                Some(value)
            } else {
                self.cache.remove(key);
                None
            }
        })
    }

    pub fn insert(&self, key: K, value: V) {
        if self.cache.len() >= self.max_size {
            // Simple eviction (could use LRU separately)
            if let Some(k) = self.cache.iter().next().map(|r| r.key().clone()) {
                self.cache.remove(&k);
            }
        }
        self.cache.insert(key, (value, Instant::now()));
    }
}
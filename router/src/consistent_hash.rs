use std::collections::BTreeMap;

pub struct ConsistentHash {
    ring: BTreeMap<u64, String>,
    replicas: usize,
}

impl ConsistentHash {
    pub fn new(servers: &[String], replicas: usize) -> Self {
        let mut ring = BTreeMap::new();
        for server in servers {
            for i in 0..replicas {
                let key = Self::hash(&format!("{}:{}", server, i));
                ring.insert(key, server.clone());
            }
        }
        Self { ring, replicas }
    }

    pub fn get_server(&self, key: &str) -> Option<&String> {
        let hash = Self::hash(key);
        self.ring.range(hash..).next().map(|(_, v)| v)
            .or_else(|| self.ring.iter().next().map(|(_, v)| v))
    }

    fn hash(key: &str) -> u64 {
        farmhash::fingerprint64(key.as_bytes())
    }
}
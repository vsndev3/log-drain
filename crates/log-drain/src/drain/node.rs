use std::collections::HashMap;

/// Internal node in the prefix tree (trie) used for log clustering
#[derive(Debug, Clone)]
pub struct Node {
    /// Child nodes keyed by token (or parameter placeholder)
    pub children: HashMap<String, Node>,
    /// Cluster IDs stored at this node
    pub cluster_ids: Vec<u64>,
}

impl Node {
    pub fn new() -> Self {
        Self {
            children: HashMap::new(),
            cluster_ids: Vec::new(),
        }
    }
}

impl Default for Node {
    fn default() -> Self {
        Self::new()
    }
}

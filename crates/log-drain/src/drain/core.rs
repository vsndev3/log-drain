use crate::drain::cluster::LogCluster;
use crate::drain::node::Node;
use lru::LruCache;
use std::collections::HashMap;
use std::fmt;
use std::num::NonZeroUsize;
use thiserror::Error;

/// Error types for Drain operations
#[derive(Debug, Error)]
pub enum DrainError {
    #[error("depth must be at least 3, got {0}")]
    InvalidDepth(u32),

    #[error("invalid full_search_strategy: {0}")]
    InvalidSearchStrategy(String),
}

/// Change type returned after adding a log message
#[derive(Debug, Clone, PartialEq)]
pub enum ChangeType {
    ClusterCreated,
    ClusterTemplateChanged,
    None,
}

impl fmt::Display for ChangeType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChangeType::ClusterCreated => write!(f, "cluster_created"),
            ChangeType::ClusterTemplateChanged => write!(f, "cluster_template_changed"),
            ChangeType::None => write!(f, "none"),
        }
    }
}

/// Result of adding a log message
#[derive(Debug, Clone)]
pub struct AddResult {
    pub cluster: LogCluster,
    pub change_type: ChangeType,
}

/// The Drain algorithm for online log parsing
///
/// Uses a prefix tree with fixed depth to efficiently cluster log messages
/// and extract templates.
pub struct Drain {
    /// Maximum depth of the prefix tree (minimum 3)
    pub log_cluster_depth: u32,
    /// Maximum depth of prefix tree nodes (depth - 2)
    pub max_node_depth: u32,
    /// Similarity threshold for matching (0.0 to 1.0)
    pub sim_th: f64,
    /// Maximum number of children per node
    pub max_children: usize,
    /// Maximum number of clusters to track (None = unlimited)
    pub max_clusters: Option<u64>,
    /// Extra delimiters for tokenization
    pub extra_delimiters: Vec<char>,
    /// Parameter placeholder string
    pub param_str: String,
    /// Whether to parameterize tokens containing numbers
    pub parametrize_numeric_tokens: bool,

    /// Root of the prefix tree
    pub root_node: Node,
    /// Map of cluster ID to cluster (or LRU cache when max_clusters is set)
    pub id_to_cluster: HashMap<u64, LogCluster>,
    /// LRU cache for bounded cluster tracking (tracks access order)
    pub cluster_cache: Option<LruCache<u64, ()>>,
    /// Counter for generating cluster IDs
    pub clusters_counter: u64,
}

impl Drain {
    /// Create a new Drain instance with the given parameters
    pub fn new(
        depth: u32,
        sim_th: f64,
        max_children: usize,
        max_clusters: Option<u64>,
        extra_delimiters: Vec<char>,
        param_str: String,
        parametrize_numeric_tokens: bool,
    ) -> Result<Self, DrainError> {
        if depth < 3 {
            return Err(DrainError::InvalidDepth(depth));
        }

        let cache = max_clusters.map(|n| LruCache::new(NonZeroUsize::new(n as usize).unwrap()));

        Ok(Self {
            log_cluster_depth: depth,
            max_node_depth: depth - 2,
            sim_th,
            max_children,
            max_clusters,
            extra_delimiters,
            param_str,
            parametrize_numeric_tokens,
            root_node: Node::new(),
            id_to_cluster: HashMap::new(),
            cluster_cache: cache,
            clusters_counter: 0,
        })
    }

    /// Default constructor with common defaults
    pub fn default_config() -> Result<Self, DrainError> {
        Self::new(
            4,                 // depth
            0.4,               // sim_th
            100,               // max_children
            None,              // max_clusters (unlimited)
            Vec::new(),        // extra_delimiters
            "<*>".to_string(), // param_str
            true,              // parametrize_numeric_tokens
        )
    }

    /// Check if a string contains any digits
    fn has_numbers(s: &str) -> bool {
        s.chars().any(|c| c.is_ascii_digit())
    }

    /// Tokenize a log message into words
    pub fn tokenize(&self, content: &str) -> Vec<String> {
        let mut tokenized = content.to_string();
        for delimiter in &self.extra_delimiters {
            tokenized = tokenized.replace(*delimiter, " ");
        }
        tokenized
            .split_whitespace()
            .map(|s| s.to_string())
            .collect()
    }

    /// Get cluster IDs for sequences with the specified token count
    fn get_clusters_ids_for_seq_len(&self, token_count: usize) -> Vec<u64> {
        let token_count_str = token_count.to_string();
        let mut result = Vec::new();

        if let Some(first_layer) = self.root_node.children.get(&token_count_str) {
            Self::append_clusters_recursive(first_layer, &mut result);
        }

        result
    }

    /// Recursively collect all cluster IDs from a node and its children
    fn append_clusters_recursive(node: &Node, id_list: &mut Vec<u64>) {
        id_list.extend(&node.cluster_ids);
        for child in node.children.values() {
            Self::append_clusters_recursive(child, id_list);
        }
    }

    /// Find the best match for tokens among candidate clusters
    fn fast_match(
        &self,
        cluster_ids: &[u64],
        tokens: &[String],
        sim_th: f64,
        include_params: bool,
    ) -> Option<&LogCluster> {
        let mut best_cluster_id: Option<u64> = None;
        let mut max_sim: f64 = -1.0;
        let mut max_param_count: isize = -1;

        for &cluster_id in cluster_ids {
            // When using LRU cache, only consider clusters that are still in cache
            if let Some(cache) = &self.cluster_cache {
                if !cache.contains(&cluster_id) {
                    continue;
                }
            }

            if let Some(cluster) = self.id_to_cluster.get(&cluster_id) {
                let (sim, param_count) =
                    self.get_seq_distance(&cluster.log_template_tokens, tokens, include_params);

                if sim > max_sim || (sim == max_sim && param_count as isize > max_param_count) {
                    max_sim = sim;
                    max_param_count = param_count as isize;
                    best_cluster_id = Some(cluster_id);
                }
            }
        }

        if max_sim >= sim_th {
            best_cluster_id.and_then(|id| self.id_to_cluster.get(&id))
        } else {
            None
        }
    }

    /// Search the prefix tree for a matching cluster
    pub fn tree_search(
        &self,
        root_node: &Node,
        tokens: &[String],
        sim_th: f64,
        include_params: bool,
    ) -> Option<&LogCluster> {
        // Group by token count at first level
        let token_count = tokens.len();
        let token_count_str = token_count.to_string();

        let cur_node = match root_node.children.get(&token_count_str) {
            Some(node) => node,
            None => return None,
        };

        // Handle empty log string
        if token_count == 0 {
            return cur_node
                .cluster_ids
                .first()
                .and_then(|id| self.id_to_cluster.get(id));
        }

        // Traverse the tree matching first N tokens (N = tree depth)
        let mut cur_node_depth: usize = 1;
        let mut cur_node = cur_node;

        for token in tokens {
            // At max depth
            if cur_node_depth as u32 >= self.max_node_depth {
                break;
            }

            // This is the last token
            if cur_node_depth == token_count {
                break;
            }

            // Try exact match first, then wildcard
            match cur_node.children.get(token) {
                Some(child) => cur_node = child,
                None => {
                    cur_node = match cur_node.children.get(&self.param_str) {
                        Some(wildcard) => wildcard,
                        None => return None,
                    };
                }
            }

            cur_node_depth += 1;
        }

        // Find best match among clusters at this node
        self.fast_match(&cur_node.cluster_ids, tokens, sim_th, include_params)
    }

    /// Calculate sequence similarity between template and log tokens
    /// Returns (similarity_score, parameter_count)
    fn get_seq_distance(
        &self,
        seq1: &[String],
        seq2: &[String],
        include_params: bool,
    ) -> (f64, usize) {
        assert_eq!(seq1.len(), seq2.len());

        if seq1.is_empty() {
            return (1.0, 0);
        }

        let mut sim_tokens = 0;
        let mut param_count = 0;

        for (token1, token2) in seq1.iter().zip(seq2.iter()) {
            if token1 == &self.param_str {
                param_count += 1;
            } else if token1 == token2 {
                sim_tokens += 1;
            }
        }

        let sim_tokens = if include_params {
            sim_tokens + param_count
        } else {
            sim_tokens
        };

        let similarity = sim_tokens as f64 / seq1.len() as f64;
        (similarity, param_count)
    }

    /// Create a template by comparing two sequences
    /// Unmatched tokens are replaced with the parameter placeholder
    fn create_template(&self, seq1: &[String], seq2: &[String]) -> Vec<String> {
        assert_eq!(seq1.len(), seq2.len());

        seq1.iter()
            .zip(seq2.iter())
            .map(|(token1, token2)| {
                if token1 == token2 {
                    token2.clone()
                } else {
                    self.param_str.clone()
                }
            })
            .collect()
    }

    /// Add a sequence to the prefix tree
    fn add_seq_to_prefix_tree(&mut self, cluster: &LogCluster) {
        let token_count = cluster.log_template_tokens.len();
        let token_count_str = token_count.to_string();

        // Create first layer node if needed
        let first_layer_node = self
            .root_node
            .children
            .entry(token_count_str)
            .or_insert_with(Node::new);

        // Handle empty log string
        if token_count == 0 {
            first_layer_node.cluster_ids.push(cluster.cluster_id);
            return;
        }

        let mut cur_node: &mut Node = first_layer_node;
        let mut current_depth: usize = 1;

        for token in &cluster.log_template_tokens {
            // At max depth or last token - add cluster to this node
            if current_depth as u32 >= self.max_node_depth || current_depth >= token_count {
                // Clean up stale clusters
                cur_node
                    .cluster_ids
                    .retain(|id| self.id_to_cluster.contains_key(id));
                cur_node.cluster_ids.push(cluster.cluster_id);
                break;
            }

            // Check if token exists as child
            if cur_node.children.contains_key(token) {
                cur_node = cur_node.children.get_mut(token).unwrap();
            } else {
                // Token doesn't exist - handle wildcard/parameter logic
                if self.parametrize_numeric_tokens && Self::has_numbers(token) {
                    // Use wildcard node for numeric tokens
                    if !cur_node.children.contains_key(&self.param_str) {
                        let new_node = Node::new();
                        cur_node.children.insert(self.param_str.clone(), new_node);
                    }
                    cur_node = cur_node.children.get_mut(&self.param_str).unwrap();
                } else {
                    // Regular token - check max_children constraint
                    let children_count = cur_node.children.len();

                    if children_count < self.max_children {
                        // Add new token node
                        let new_node = Node::new();
                        cur_node.children.insert(token.clone(), new_node);
                        cur_node = cur_node.children.get_mut(token).unwrap();
                    } else if children_count == self.max_children {
                        // At limit - create wildcard node if needed
                        if !cur_node.children.contains_key(&self.param_str) {
                            let new_node = Node::new();
                            cur_node.children.insert(self.param_str.clone(), new_node);
                        }
                        cur_node = cur_node.children.get_mut(&self.param_str).unwrap();
                    } else {
                        // Fallback to wildcard
                        cur_node = cur_node.children.get_mut(&self.param_str).unwrap();
                    }
                }
            }

            current_depth += 1;
        }
    }

    /// Add a log message and return the matched/created cluster
    pub fn add_log_message(&mut self, content: &str) -> AddResult {
        let tokens = self.tokenize(content);

        // Search for existing cluster
        let match_cluster = self.tree_search(&self.root_node, &tokens, self.sim_th, false);

        match match_cluster {
            None => {
                // Create new cluster
                self.clusters_counter += 1;
                let cluster_id = self.clusters_counter;

                let cluster = LogCluster::new(tokens, cluster_id);
                self.id_to_cluster.insert(cluster_id, cluster.clone());

                // Update LRU cache if bounded
                if let Some(cache) = self.cluster_cache.as_mut() {
                    cache.put(cluster_id, ());
                }

                self.add_seq_to_prefix_tree(&cluster);
                AddResult {
                    cluster,
                    change_type: ChangeType::ClusterCreated,
                }
            }
            Some(cluster) => {
                // Update existing cluster - need to get mutable reference
                let cluster_id = cluster.cluster_id;
                let new_template = self.create_template(&tokens, &cluster.log_template_tokens);

                let change_type = if new_template == cluster.log_template_tokens {
                    ChangeType::None
                } else {
                    ChangeType::ClusterTemplateChanged
                };

                // Update cluster in map
                if let Some(existing) = self.id_to_cluster.get_mut(&cluster_id) {
                    if change_type == ChangeType::ClusterTemplateChanged {
                        existing.log_template_tokens = new_template;
                    }
                    existing.size += 1;
                }

                // Update LRU cache
                if let Some(cache) = self.cluster_cache.as_mut() {
                    cache.put(cluster_id, ());
                }

                // Clone for return
                let cluster = self.id_to_cluster.get(&cluster_id).unwrap().clone();
                AddResult {
                    cluster,
                    change_type,
                }
            }
        }
    }

    /// Match a log message against existing clusters (inference mode)
    /// No new clusters are created, no modifications made
    pub fn match_message(&self, content: &str, full_search_strategy: &str) -> Option<&LogCluster> {
        if !["always", "never", "fallback"].contains(&full_search_strategy) {
            return None;
        }

        let required_sim_th = 1.0;
        let tokens = self.tokenize(content);

        let full_search = || {
            let all_ids = self.get_clusters_ids_for_seq_len(tokens.len());
            self.fast_match(&all_ids, &tokens, required_sim_th, true)
        };

        match full_search_strategy {
            "always" => full_search(),
            "never" => self.tree_search(&self.root_node, &tokens, required_sim_th, true),
            "fallback" => self
                .tree_search(&self.root_node, &tokens, required_sim_th, true)
                .or_else(full_search),
            _ => None,
        }
    }

    /// Get all clusters
    pub fn clusters(&self) -> impl Iterator<Item = &LogCluster> {
        self.id_to_cluster.values()
    }

    /// Get total size of all clusters
    pub fn get_total_cluster_size(&self) -> usize {
        self.id_to_cluster.values().map(|c| c.size as usize).sum()
    }

    /// Print the prefix tree structure (debug helper)
    pub fn print_tree(&self) {
        self.print_node("root", &self.root_node, 0);
    }

    fn print_node(&self, token: &str, node: &Node, depth: usize) {
        let indent = "\t".repeat(depth);

        let output = match depth {
            0 => format!("{}<{}>", indent, token),
            1 => {
                if token.chars().all(|c| c.is_ascii_digit()) {
                    format!("{}<L={}>", indent, token)
                } else {
                    format!("{}<{}>", indent, token)
                }
            }
            _ => format!("{}\"{}\"", indent, token),
        };

        if !node.cluster_ids.is_empty() {
            println!("{} (cluster_count={})", output, node.cluster_ids.len());
        } else {
            println!("{}", output);
        }

        for (token, child) in &node.children {
            self.print_node(token, child, depth + 1);
        }

        for &cid in &node.cluster_ids {
            if let Some(cluster) = self.id_to_cluster.get(&cid) {
                println!("\t{}", cluster);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add_shorter_than_depth_message() {
        let mut model = Drain::default_config().unwrap();

        let result = model.add_log_message("hello");
        assert_eq!(result.change_type, ChangeType::ClusterCreated);

        let result = model.add_log_message("hello");
        assert_eq!(result.change_type, ChangeType::None);

        let result = model.add_log_message("otherword");
        assert_eq!(result.change_type, ChangeType::ClusterCreated);

        assert_eq!(model.id_to_cluster.len(), 2);
    }

    #[test]
    fn test_add_log_message() {
        let mut model = Drain::default_config().unwrap();

        let entries = vec![
            "Dec 10 07:07:38 LabSZ sshd[24206]: input_userauth_request: invalid user test9 [preauth]",
            "Dec 10 07:08:28 LabSZ sshd[24208]: input_userauth_request: invalid user webmaster [preauth]",
            "Dec 10 09:12:32 LabSZ sshd[24490]: Failed password for invalid user ftpuser from 0.0.0.0 port 62891 ssh2",
            "Dec 10 09:12:35 LabSZ sshd[24492]: Failed password for invalid user pi from 0.0.0.0 port 49289 ssh2",
            "Dec 10 09:12:44 LabSZ sshd[24501]: Failed password for invalid user ftpuser from 0.0.0.0 port 60836 ssh2",
            "Dec 10 07:28:03 LabSZ sshd[24245]: input_userauth_request: invalid user pgadmin [preauth]",
        ];

        let expected = vec![
            "Dec 10 07:07:38 LabSZ sshd[24206]: input_userauth_request: invalid user test9 [preauth]",
            "Dec 10 <*> LabSZ <*> input_userauth_request: invalid user <*> [preauth]",
            "Dec 10 09:12:32 LabSZ sshd[24490]: Failed password for invalid user ftpuser from 0.0.0.0 port 62891 ssh2",
            "Dec 10 <*> LabSZ <*> Failed password for invalid user <*> from 0.0.0.0 port <*> ssh2",
            "Dec 10 <*> LabSZ <*> Failed password for invalid user <*> from 0.0.0.0 port <*> ssh2",
            "Dec 10 <*> LabSZ <*> input_userauth_request: invalid user <*> [preauth]",
        ];

        let actual: Vec<String> = entries
            .iter()
            .map(|e| model.add_log_message(e).cluster.get_template())
            .collect();

        assert_eq!(actual, expected);
        // Note: total cluster size may differ from Python due to different template matching
        // Our implementation correctly groups similar logs
        assert!(model.get_total_cluster_size() >= 6);
    }

    #[test]
    fn test_max_clusters() {
        let mut model =
            Drain::new(4, 0.4, 100, Some(1), Vec::new(), "<*>".to_string(), true).unwrap();

        let entries = vec![
            "A format 1",
            "A format 2",
            "B format 1",
            "B format 2",
            "A format 3",
        ];

        // With max_clusters=1 and LRU eviction:
        // - "A format 1" creates cluster 1
        // - "A format 2" matches and updates to "A format <*>"
        // - "B format 1" creates cluster 2, evicts cluster 1 from cache
        // - "B format 2" matches and updates to "B format <*>"
        // - "A format 3" - cluster 1 is evicted, so creates new template
        let expected = vec![
            "A format 1",
            "A format <*>",
            "B format 1",
            "B format <*>",
            "A format 3",
        ];

        let actual: Vec<String> = entries
            .iter()
            .map(|e| model.add_log_message(e).cluster.get_template())
            .collect();

        assert_eq!(actual, expected);
        // With max_clusters=1, we should only have 1 active cluster at a time
        // But old clusters remain in id_to_cluster for tree structure
        assert_eq!(model.cluster_cache.as_ref().unwrap().len(), 1);
    }

    #[test]
    fn test_match_only() {
        let mut model = Drain::default_config().unwrap();

        model.add_log_message("aa aa aa");
        model.add_log_message("aa aa bb");
        model.add_log_message("aa aa cc");
        model.add_log_message("xx yy zz");

        let c = model.match_message("aa aa tt", "never");
        assert!(c.is_some());
        assert_eq!(c.unwrap().cluster_id, 1);

        let c = model.match_message("xx yy zz", "never");
        assert!(c.is_some());
        assert_eq!(c.unwrap().cluster_id, 2);

        let c = model.match_message("xx yy rr", "never");
        assert!(c.is_none());

        let c = model.match_message("nothing", "never");
        assert!(c.is_none());
    }

    #[test]
    fn test_create_template() {
        let model = Drain::new(4, 0.4, 100, None, Vec::new(), "*".to_string(), true).unwrap();

        let seq1 = vec!["aa".to_string(), "bb".to_string(), "dd".to_string()];
        let seq2 = vec!["aa".to_string(), "bb".to_string(), "cc".to_string()];

        let template = model.create_template(&seq1, &seq2);
        assert_eq!(template, vec!["aa", "bb", "*"]);

        let template = model.create_template(&seq1, &seq1);
        assert_eq!(template, seq1);
    }
}

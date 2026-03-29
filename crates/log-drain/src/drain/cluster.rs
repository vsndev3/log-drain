use std::fmt;

/// Represents a cluster of log messages with a common template
#[derive(Debug, Clone)]
pub struct LogCluster {
    /// Template tokens (with parameters replaced by placeholder)
    pub log_template_tokens: Vec<String>,
    /// Unique cluster identifier
    pub cluster_id: u64,
    /// Number of log messages in this cluster
    pub size: u64,
}

impl LogCluster {
    pub fn new(log_template_tokens: Vec<String>, cluster_id: u64) -> Self {
        Self {
            log_template_tokens,
            cluster_id,
            size: 1,
        }
    }

    /// Get the template as a space-separated string
    pub fn get_template(&self) -> String {
        self.log_template_tokens.join(" ")
    }
}

impl fmt::Display for LogCluster {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ID={:<5} : size={:<10}: {}",
            self.cluster_id,
            self.size,
            self.get_template()
        )
    }
}

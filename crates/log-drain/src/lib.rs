//! # Log Drain
//!
//! An online log template mining library using the Drain algorithm.
//!
//! ## Features
//!
//! - **Drain algorithm**: Efficient prefix tree-based log clustering
//! - **JaccardDrain**: Alternative similarity metric for better matching
//! - **Masking**: Pre-process logs to mask variable patterns (IPs, numbers, etc.)
//! - **Persistence**: Save and load mined templates to/from files
//!
//! ## Basic Usage
//!
//! ```rust
//! use log_drain::drain::{Drain, AddResult};
//!
//! let mut drain = Drain::default_config().unwrap();
//!
//! let result: AddResult = drain.add_log_message("Connected to 192.168.1.1");
//! println!("Template: {}", result.cluster.get_template());
//! println!("Change type: {}", result.change_type);
//!
//! let result = drain.add_log_message("Connected to 10.0.0.1");
//! println!("Template: {}", result.cluster.get_template());
//! // Output: Template: Connected to <*>
//! ```
//!
//! ## JaccardDrain
//!
//! ```rust
//! use log_drain::drain::JaccardDrain;
//!
//! let mut drain = JaccardDrain::default_config().unwrap();
//! let result = drain.add_log_message("check pass; user unknown");
//! let result = drain.add_log_message("check pass; user Lisa");
//! // Groups by first token, better for variable-length messages
//! ```

pub mod drain;
pub mod masking;
pub mod persistence;

pub use drain::{Drain, JaccardDrain, LogCluster};
pub use masking::LogMasker;
pub use persistence::FilePersistence;

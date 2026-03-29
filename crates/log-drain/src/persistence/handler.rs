use std::fs;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PersistenceError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("Deserialization error: {0}")]
    Deserialization(String),
}

/// Trait for persisting drain state
pub trait PersistenceHandler {
    fn save_state(&self, state: &[u8]) -> Result<(), PersistenceError>;
    fn load_state(&self) -> Result<Option<Vec<u8>>, PersistenceError>;
}

/// File-based persistence handler
pub struct FilePersistence {
    pub path: String,
    pub compress: bool,
}

impl FilePersistence {
    pub fn new<P: AsRef<Path>>(path: P, compress: bool) -> Self {
        Self {
            path: path.as_ref().to_string_lossy().to_string(),
            compress,
        }
    }
}

impl PersistenceHandler for FilePersistence {
    fn save_state(&self, state: &[u8]) -> Result<(), PersistenceError> {
        let data = if self.compress {
            // Simple compression using flate2 would go here
            // For now, just use the raw data
            state.to_vec()
        } else {
            state.to_vec()
        };

        fs::write(&self.path, data)?;
        Ok(())
    }

    fn load_state(&self) -> Result<Option<Vec<u8>>, PersistenceError> {
        if !Path::new(&self.path).exists() {
            return Ok(None);
        }

        let data = fs::read(&self.path)?;

        let result = if self.compress {
            // Simple decompression would go here
            data
        } else {
            data
        };

        Ok(Some(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn test_file_persistence() {
        let temp_dir = env::temp_dir();
        let path = temp_dir.join("log-drain-test-state.bin");

        let handler = FilePersistence::new(&path, false);

        let state = b"test state data";
        handler.save_state(state).unwrap();

        let loaded = handler.load_state().unwrap();
        assert_eq!(loaded, Some(state.to_vec()));

        // Cleanup
        let _ = fs::remove_file(&path);

        // Test non-existent file
        let non_existent = temp_dir.join("log-drain-nonexistent.bin");
        let handler2 = FilePersistence::new(&non_existent, false);
        assert_eq!(handler2.load_state().unwrap(), None);
    }
}

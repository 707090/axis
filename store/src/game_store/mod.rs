//! Durable game persistence backends (Tigris/S3, filesystem, or in-memory).
//!
//! Lobby players/rooms/sessions/game seat rosters are stored beside games as JSON blobs
//! (`lobby/players/`, `lobby/rooms/`, `lobby/sessions/`, `lobby/game_seats/`) via [`GameStore::put_bytes`].

mod fs;
mod memory;
mod record;
mod s3;

pub use fs::FsGameStore;
pub use memory::MemoryGameStore;
pub use record::{PersistedDraft, PersistedGame};
pub use s3::S3GameStore;

use async_trait::async_trait;
use uuid::Uuid;

/// Reject empty keys, absolute paths, and `..` segments so blob keys cannot escape the store root.
pub(crate) fn validate_blob_key(key: &str) -> Result<(), String> {
    if key.is_empty() || key.starts_with('/') || key.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return Err(format!("invalid object key {key:?}"));
    }
    Ok(())
}

#[async_trait]
pub trait GameStore: Send + Sync {
    async fn put(&self, game: &PersistedGame) -> Result<(), String>;
    async fn get(&self, id: Uuid) -> Result<Option<PersistedGame>, String>;
    async fn delete(&self, id: Uuid) -> Result<(), String>;
    async fn list_ids(&self) -> Result<Vec<Uuid>, String>;

    /// Write an opaque JSON (or other) blob at `key` (relative, `/`-separated).
    async fn put_bytes(&self, key: &str, bytes: &[u8]) -> Result<(), String>;
    async fn get_bytes(&self, key: &str) -> Result<Option<Vec<u8>>, String>;
    async fn delete_bytes(&self, key: &str) -> Result<(), String>;
    /// Keys under `prefix` (typically a directory prefix ending in `/`).
    async fn list_keys(&self, prefix: &str) -> Result<Vec<String>, String>;
}

/// Prefer Tigris/S3 when bucket + credentials are present; else filesystem; else memory.
pub async fn open_from_env() -> Result<std::sync::Arc<dyn GameStore>, String> {
    let has_bucket = std::env::var_os("BUCKET_NAME").is_some() || std::env::var_os("AWS_BUCKET_NAME").is_some();
    let has_keys = std::env::var_os("AWS_ACCESS_KEY_ID").is_some() && std::env::var_os("AWS_SECRET_ACCESS_KEY").is_some();

    if has_bucket && has_keys {
        let store = S3GameStore::from_env()?;
        tracing::info!(bucket = %std::env::var("BUCKET_NAME").or_else(|_| std::env::var("AWS_BUCKET_NAME")).unwrap_or_default(), "using S3/Tigris game store");
        return Ok(std::sync::Arc::new(store));
    }

    if let Some(dir) = std::env::var_os("AXIS_GAME_STORE_DIR") {
        let path = std::path::PathBuf::from(dir);
        tracing::info!(path = %path.display(), "using filesystem game store");
        return Ok(std::sync::Arc::new(FsGameStore::new(path)));
    }

    tracing::info!("using in-memory game store (set AXIS_GAME_STORE_DIR or Tigris/S3 env to persist)");
    Ok(std::sync::Arc::new(MemoryGameStore::new()))
}

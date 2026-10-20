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

use std::fmt;
use std::sync::Arc;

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

/// Backend selected by `AXIS_STORE` / CLI `--store`, or tried in [`OPEN_FROM_ENV_FALLBACK`] order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoreKind {
    /// Tigris / S3 via `BUCKET_NAME` / `AWS_*`.
    Tigris,
    /// Filesystem under `AXIS_GAME_STORE_DIR`.
    Fs,
    /// Process-local memory (no durable env).
    Memory,
}

impl StoreKind {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "tigris" | "s3" => Ok(Self::Tigris),
            "fs" | "filesystem" => Ok(Self::Fs),
            "memory" | "mem" => Ok(Self::Memory),
            other => Err(format!("unknown store kind {other:?}; expected tigris, fs, or memory")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tigris => "tigris",
            Self::Fs => "fs",
            Self::Memory => "memory",
        }
    }
}

impl fmt::Display for StoreKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Historic `open_from_env` priority when `AXIS_STORE` is unset: Tigris → fs → memory.
pub const OPEN_FROM_ENV_FALLBACK: &[StoreKind] = &[StoreKind::Tigris, StoreKind::Fs, StoreKind::Memory];

/// Successfully opened store plus a human-readable label (`tigris:<bucket>`, path, or `memory`).
pub struct OpenedStore {
    pub store: Arc<dyn GameStore>,
    pub kind: StoreKind,
    pub label: String,
}

/// Construct one backend. Returns `Err` when that kind's required env is missing (or S3 client setup fails).
pub fn open_store(kind: StoreKind) -> Result<OpenedStore, String> {
    match kind {
        StoreKind::Tigris => {
            let store = S3GameStore::from_env()?;
            let bucket = std::env::var("BUCKET_NAME").or_else(|_| std::env::var("AWS_BUCKET_NAME")).unwrap_or_else(|_| "unknown".into());
            Ok(OpenedStore {
                store: Arc::new(store),
                kind,
                label: format!("tigris:{bucket}"),
            })
        }
        StoreKind::Fs => {
            let store = FsGameStore::from_env()?;
            let label = store.root_display();
            Ok(OpenedStore {
                store: Arc::new(store),
                kind,
                label,
            })
        }
        StoreKind::Memory => Ok(OpenedStore {
            store: Arc::new(MemoryGameStore::new()),
            kind,
            label: "memory".into(),
        }),
    }
}

/// Open via `AXIS_STORE` when set; otherwise try [`OPEN_FROM_ENV_FALLBACK`] and take the first `Ok`.
pub fn open_from_env() -> Result<Arc<dyn GameStore>, String> {
    Ok(open_from_env_opened()?.store)
}

/// Same as [`open_from_env`] but returns the label/kind used (for CLI / logging).
pub fn open_from_env_opened() -> Result<OpenedStore, String> {
    if let Some(raw) = std::env::var_os("AXIS_STORE") {
        let raw = raw.to_string_lossy();
        let kind = StoreKind::parse(raw.as_ref())?;
        let opened = open_store(kind)?;
        tracing::info!(kind = %opened.kind, label = %opened.label, "using game store from AXIS_STORE");
        return Ok(opened);
    }

    let mut errors = Vec::new();
    for &kind in OPEN_FROM_ENV_FALLBACK {
        match open_store(kind) {
            Ok(opened) => {
                tracing::info!(kind = %opened.kind, label = %opened.label, "using game store (auto)");
                return Ok(opened);
            }
            Err(err) => errors.push(format!("{kind}: {err}")),
        }
    }
    Err(format!("no game store available ({})", errors.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_store_kind() {
        assert_eq!(StoreKind::parse("fs").unwrap(), StoreKind::Fs);
        assert_eq!(StoreKind::parse("Tigris").unwrap(), StoreKind::Tigris);
        assert_eq!(StoreKind::parse("memory").unwrap(), StoreKind::Memory);
        assert!(StoreKind::parse("disk").is_err());
    }

    #[test]
    fn open_memory_always_ok() {
        let opened = open_store(StoreKind::Memory).unwrap();
        assert_eq!(opened.kind, StoreKind::Memory);
        assert_eq!(opened.label, "memory");
    }

    #[test]
    fn open_fs_requires_dir_env() {
        // SAFETY: test process; we restore afterward.
        let prev = std::env::var_os("AXIS_GAME_STORE_DIR");
        unsafe { std::env::remove_var("AXIS_GAME_STORE_DIR") };
        let Err(err) = open_store(StoreKind::Fs) else {
            panic!("expected fs open to fail without AXIS_GAME_STORE_DIR");
        };
        assert!(err.contains("AXIS_GAME_STORE_DIR"), "{err}");
        match prev {
            Some(v) => unsafe { std::env::set_var("AXIS_GAME_STORE_DIR", v) },
            None => unsafe { std::env::remove_var("AXIS_GAME_STORE_DIR") },
        }
    }
}

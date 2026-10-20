//! Filesystem game store under `AXIS_GAME_STORE_DIR`.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use tokio::fs;
use uuid::Uuid;

use super::GameStore;
use super::record::{PersistedGame, object_key};
use super::validate_blob_key;

#[derive(Clone, Debug)]
pub struct FsGameStore {
    root: PathBuf,
}

impl FsGameStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Filesystem store rooted at `AXIS_GAME_STORE_DIR`.
    pub fn from_env() -> Result<Self, String> {
        let dir = std::env::var_os("AXIS_GAME_STORE_DIR").ok_or_else(|| "AXIS_GAME_STORE_DIR must be set for filesystem game store".to_string())?;
        Ok(Self::new(PathBuf::from(dir)))
    }

    pub fn root_display(&self) -> String {
        self.root.display().to_string()
    }

    fn path_for(&self, id: Uuid) -> PathBuf {
        self.root.join(object_key(id))
    }

    async fn ensure_parent(path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await.map_err(|err| format!("failed to create store dir {}: {err}", parent.display()))?;
        }
        Ok(())
    }
}

#[async_trait]
impl GameStore for FsGameStore {
    async fn put(&self, game: &PersistedGame) -> Result<(), String> {
        let id = game.parse_id()?;
        let path = self.path_for(id);
        Self::ensure_parent(&path).await?;
        let json = serde_json::to_vec_pretty(game).map_err(|err| format!("failed to serialize game: {err}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &json).await.map_err(|err| format!("failed to write {}: {err}", tmp.display()))?;
        fs::rename(&tmp, &path).await.map_err(|err| format!("failed to rename {} -> {}: {err}", tmp.display(), path.display()))?;
        Ok(())
    }

    async fn get(&self, id: Uuid) -> Result<Option<PersistedGame>, String> {
        let path = self.path_for(id);
        match fs::read(&path).await {
            Ok(bytes) => {
                let game: PersistedGame = serde_json::from_slice(&bytes).map_err(|err| format!("failed to parse {}: {err}", path.display()))?;
                Ok(Some(game))
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(format!("failed to read {}: {err}", path.display())),
        }
    }

    async fn delete(&self, id: Uuid) -> Result<(), String> {
        let path = self.path_for(id);
        match fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("failed to delete {}: {err}", path.display())),
        }
    }

    async fn list_ids(&self) -> Result<Vec<Uuid>, String> {
        let dir = self.root.join("games");
        let mut ids = Vec::new();
        let mut entries = match fs::read_dir(&dir).await {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(ids),
            Err(err) => return Err(format!("failed to list {}: {err}", dir.display())),
        };
        while let Some(entry) = entries.next_entry().await.map_err(|err| format!("failed to read dir entry under {}: {err}", dir.display()))? {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let Some(stem) = name.strip_suffix(".json") else {
                continue;
            };
            if let Ok(id) = Uuid::parse_str(stem) {
                ids.push(id);
            }
        }
        Ok(ids)
    }

    async fn put_bytes(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        validate_blob_key(key)?;
        let path = self.root.join(key);
        Self::ensure_parent(&path).await?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, bytes).await.map_err(|err| format!("failed to write {}: {err}", tmp.display()))?;
        fs::rename(&tmp, &path).await.map_err(|err| format!("failed to rename {} -> {}: {err}", tmp.display(), path.display()))?;
        Ok(())
    }

    async fn get_bytes(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        validate_blob_key(key)?;
        let path = self.root.join(key);
        match fs::read(&path).await {
            Ok(bytes) => Ok(Some(bytes)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(format!("failed to read {}: {err}", path.display())),
        }
    }

    async fn delete_bytes(&self, key: &str) -> Result<(), String> {
        validate_blob_key(key)?;
        let path = self.root.join(key);
        match fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("failed to delete {}: {err}", path.display())),
        }
    }

    async fn list_keys(&self, prefix: &str) -> Result<Vec<String>, String> {
        let dir = self.root.join(prefix.trim_end_matches('/'));
        let mut keys = Vec::new();
        let mut entries = match fs::read_dir(&dir).await {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(keys),
            Err(err) => return Err(format!("failed to list {}: {err}", dir.display())),
        };
        while let Some(entry) = entries.next_entry().await.map_err(|err| format!("failed to read dir entry under {}: {err}", dir.display()))? {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if name.ends_with(".tmp") {
                continue;
            }
            let key = format!("{}{name}", if prefix.ends_with('/') { prefix.to_string() } else { format!("{prefix}/") });
            keys.push(key);
        }
        Ok(keys)
    }
}

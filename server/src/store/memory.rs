//! In-process game store (default when no Tigris / filesystem backend is configured).

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::RwLock;
use uuid::Uuid;

use super::GameStore;
use super::record::PersistedGame;
use super::validate_blob_key;

#[derive(Clone, Default)]
pub struct MemoryGameStore {
    games: Arc<RwLock<HashMap<Uuid, PersistedGame>>>,
    blobs: Arc<RwLock<HashMap<String, Vec<u8>>>>,
}

impl MemoryGameStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl GameStore for MemoryGameStore {
    async fn put(&self, game: &PersistedGame) -> Result<(), String> {
        let id = game.parse_id()?;
        self.games.write().await.insert(id, game.clone());
        Ok(())
    }

    async fn get(&self, id: Uuid) -> Result<Option<PersistedGame>, String> {
        Ok(self.games.read().await.get(&id).cloned())
    }

    async fn delete(&self, id: Uuid) -> Result<(), String> {
        self.games.write().await.remove(&id);
        Ok(())
    }

    async fn list_ids(&self) -> Result<Vec<Uuid>, String> {
        Ok(self.games.read().await.keys().copied().collect())
    }

    async fn put_bytes(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        validate_blob_key(key)?;
        self.blobs.write().await.insert(key.to_string(), bytes.to_vec());
        Ok(())
    }

    async fn get_bytes(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        validate_blob_key(key)?;
        Ok(self.blobs.read().await.get(key).cloned())
    }

    async fn delete_bytes(&self, key: &str) -> Result<(), String> {
        validate_blob_key(key)?;
        self.blobs.write().await.remove(key);
        Ok(())
    }

    async fn list_keys(&self, prefix: &str) -> Result<Vec<String>, String> {
        Ok(self.blobs.read().await.keys().filter(|key| key.starts_with(prefix)).cloned().collect())
    }
}

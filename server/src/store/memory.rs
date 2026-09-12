//! In-process game store (default when no Tigris / filesystem backend is configured).

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::RwLock;
use uuid::Uuid;

use super::GameStore;
use super::record::PersistedGame;

#[derive(Clone, Default)]
pub struct MemoryGameStore {
    games: Arc<RwLock<HashMap<Uuid, PersistedGame>>>,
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
}

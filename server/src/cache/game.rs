//! [`EntityBackend`] for live [`GameEntry`] values over [`GameStore`].

use std::sync::Arc;

use async_trait::async_trait;
use axis_engine::domain::api::compose::ComponentLibrary;
use uuid::Uuid;

use super::{EntityBackend, ReadThroughCache};
use crate::game_entry::GameEntry;
use crate::store::{GameStore, PersistedGame};

pub(crate) type GameCache = ReadThroughCache<GameBackend>;

/// Production game cache: Cheap Fly defaults via `AXIS_GAME_CACHE_*`.
pub(crate) fn game_cache_from_env(backend: Arc<GameBackend>) -> GameCache {
    ReadThroughCache::from_env(backend, "AXIS_GAME_CACHE_MAX_CAPACITY", "AXIS_GAME_CACHE_TTI_SECS")
}

/// Loads/saves [`GameEntry`] via event-log blobs on a [`GameStore`].
pub(crate) struct GameBackend {
    store: Arc<dyn GameStore>,
    library: Arc<ComponentLibrary>,
}

impl GameBackend {
    pub(crate) fn new(store: Arc<dyn GameStore>, library: Arc<ComponentLibrary>) -> Self {
        Self { store, library }
    }
}

#[async_trait]
impl EntityBackend for GameBackend {
    type Key = Uuid;
    type Value = GameEntry;

    async fn load(&self, key: &Uuid) -> Result<Option<GameEntry>, String> {
        let Some(record) = self.store.get(*key).await? else {
            return Ok(None);
        };
        let (loaded_id, entry) = GameEntry::try_from_persisted(&self.library, record)?;
        if loaded_id != *key {
            return Err(format!("persisted id {loaded_id} does not match requested {key}"));
        }
        Ok(Some(entry))
    }

    async fn save(&self, key: &Uuid, value: &GameEntry) -> Result<(), String> {
        self.store.put(&PersistedGame::from((*key, value))).await
    }

    async fn delete(&self, key: &Uuid) -> Result<(), String> {
        self.store.delete(*key).await
    }

    async fn list_keys(&self) -> Result<Vec<Uuid>, String> {
        self.store.list_ids().await
    }
}

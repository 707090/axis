//! [`EntityBackend`] for lobby [`PersistedPlayer`] blobs.

use std::sync::Arc;

use async_trait::async_trait;
use uuid::Uuid;

use super::EntityBackend;
use crate::lobby::persist::{PLAYER_PREFIX, player_blob_key, uuid_from_prefixed_json_key};
use crate::lobby::types::PersistedPlayer;
use crate::store::GameStore;

/// Loads/saves [`PersistedPlayer`] via `lobby/players/{uuid}.json`.
pub(crate) struct PlayerBackend {
    store: Arc<dyn GameStore>,
}

impl PlayerBackend {
    pub(crate) fn new(store: Arc<dyn GameStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl EntityBackend for PlayerBackend {
    type Key = Uuid;
    type Value = PersistedPlayer;

    async fn load(&self, key: &Uuid) -> Result<Option<PersistedPlayer>, String> {
        let Some(bytes) = self.store.get_bytes(&player_blob_key(*key)).await? else {
            return Ok(None);
        };
        let player: PersistedPlayer = serde_json::from_slice(&bytes).map_err(|err| format!("failed to parse player {key}: {err}"))?;
        if player.id != *key {
            return Err(format!("persisted player id {} does not match requested {key}", player.id));
        }
        Ok(Some(player))
    }

    async fn save(&self, key: &Uuid, value: &PersistedPlayer) -> Result<(), String> {
        if value.id != *key {
            return Err(format!("player id {} does not match key {key}", value.id));
        }
        let json = serde_json::to_vec_pretty(value).map_err(|err| format!("failed to serialize player: {err}"))?;
        self.store.put_bytes(&player_blob_key(*key), &json).await
    }

    async fn delete(&self, key: &Uuid) -> Result<(), String> {
        self.store.delete_bytes(&player_blob_key(*key)).await
    }

    async fn list_keys(&self) -> Result<Vec<Uuid>, String> {
        let mut ids = Vec::new();
        for key in self.store.list_keys(PLAYER_PREFIX).await? {
            if let Some(id) = uuid_from_prefixed_json_key(&key, PLAYER_PREFIX) {
                ids.push(id);
            }
        }
        Ok(ids)
    }
}

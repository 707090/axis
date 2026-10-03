//! [`EntityBackend`] for lobby [`Room`] blobs.

use std::sync::Arc;

use async_trait::async_trait;
use uuid::Uuid;

use super::EntityBackend;
use crate::lobby::persist::{ROOM_PREFIX, room_blob_key, uuid_from_prefixed_json_key};
use crate::lobby::types::Room;
use crate::store::GameStore;

/// Loads/saves [`Room`] via `lobby/rooms/{uuid}.json`.
pub(crate) struct RoomBackend {
    store: Arc<dyn GameStore>,
}

impl RoomBackend {
    pub(crate) fn new(store: Arc<dyn GameStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl EntityBackend for RoomBackend {
    type Key = Uuid;
    type Value = Room;

    async fn load(&self, key: &Uuid) -> Result<Option<Room>, String> {
        let Some(bytes) = self.store.get_bytes(&room_blob_key(*key)).await? else {
            return Ok(None);
        };
        let room: Room = serde_json::from_slice(&bytes).map_err(|err| format!("failed to parse room {key}: {err}"))?;
        let room_id = Uuid::parse_str(&room.id).map_err(|err| format!("invalid room id in blob {key}: {err}"))?;
        if room_id != *key {
            return Err(format!("persisted room id {room_id} does not match requested {key}"));
        }
        Ok(Some(room))
    }

    async fn save(&self, key: &Uuid, value: &Room) -> Result<(), String> {
        let room_id = Uuid::parse_str(&value.id).map_err(|err| format!("invalid room id: {err}"))?;
        if room_id != *key {
            return Err(format!("room id {room_id} does not match key {key}"));
        }
        let json = serde_json::to_vec_pretty(value).map_err(|err| format!("failed to serialize room: {err}"))?;
        self.store.put_bytes(&room_blob_key(*key), &json).await
    }

    async fn delete(&self, key: &Uuid) -> Result<(), String> {
        self.store.delete_bytes(&room_blob_key(*key)).await
    }

    async fn list_keys(&self) -> Result<Vec<Uuid>, String> {
        let mut ids = Vec::new();
        for key in self.store.list_keys(ROOM_PREFIX).await? {
            if let Some(id) = uuid_from_prefixed_json_key(&key, ROOM_PREFIX) {
                ids.push(id);
            }
        }
        Ok(ids)
    }
}

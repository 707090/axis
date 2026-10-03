//! [`EntityBackend`] for lobby [`PersistedSession`] blobs.

use std::sync::Arc;

use async_trait::async_trait;
use uuid::Uuid;

use super::EntityBackend;
use crate::lobby::persist::{SESSION_PREFIX, session_blob_key, uuid_from_prefixed_json_key};
use crate::lobby::types::PersistedSession;
use crate::store::GameStore;

/// Loads/saves [`PersistedSession`] via `lobby/sessions/{uuid}.json`.
pub(crate) struct SessionBackend {
    store: Arc<dyn GameStore>,
}

impl SessionBackend {
    pub(crate) fn new(store: Arc<dyn GameStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl EntityBackend for SessionBackend {
    type Key = Uuid;
    type Value = PersistedSession;

    async fn load(&self, key: &Uuid) -> Result<Option<PersistedSession>, String> {
        let blob_key = session_blob_key(*key);
        let Some(bytes) = self.store.get_bytes(&blob_key).await? else {
            return Ok(None);
        };
        let session: PersistedSession = serde_json::from_slice(&bytes).map_err(|err| format!("failed to parse session {key}: {err}"))?;
        if session.id != *key {
            return Err(format!("persisted session id {} does not match requested {key}", session.id));
        }
        if session.expired() {
            let _ = self.store.delete_bytes(&blob_key).await;
            return Ok(None);
        }
        Ok(Some(session))
    }

    async fn save(&self, key: &Uuid, value: &PersistedSession) -> Result<(), String> {
        if value.id != *key {
            return Err(format!("session id {} does not match key {key}", value.id));
        }
        let json = serde_json::to_vec_pretty(value).map_err(|err| format!("failed to serialize session: {err}"))?;
        self.store.put_bytes(&session_blob_key(*key), &json).await
    }

    async fn delete(&self, key: &Uuid) -> Result<(), String> {
        self.store.delete_bytes(&session_blob_key(*key)).await
    }

    async fn list_keys(&self) -> Result<Vec<Uuid>, String> {
        let mut ids = Vec::new();
        for key in self.store.list_keys(SESSION_PREFIX).await? {
            if let Some(id) = uuid_from_prefixed_json_key(&key, SESSION_PREFIX) {
                ids.push(id);
            }
        }
        Ok(ids)
    }
}

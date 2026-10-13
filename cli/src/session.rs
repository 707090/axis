//! CRUD for `lobby/sessions/{uuid}.json`.

use axis_store::{GameStore, PersistedSession, SESSION_PREFIX, session_blob_key};
use uuid::Uuid;

use crate::crud::{self, CrudAction, CrudEntity};

impl CrudEntity for PersistedSession {
    const NAME: &'static str = "session";
    const PREFIX: &'static str = SESSION_PREFIX;

    fn blob_key(id: Uuid) -> String {
        session_blob_key(id)
    }

    async fn persist_entity(store: &dyn GameStore, entity: &Self) -> Result<(), Box<dyn std::error::Error>> {
        let json = serde_json::to_vec_pretty(entity).map_err(|err| format!("failed to serialize session: {err}"))?;
        store.put_bytes(&session_blob_key(entity.id), &json).await?;
        Ok(())
    }
}

pub async fn run(store: &dyn GameStore, action: CrudAction) -> Result<(), Box<dyn std::error::Error>> {
    crud::run::<PersistedSession>(store, action).await
}

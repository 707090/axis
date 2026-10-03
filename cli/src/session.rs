//! CRUD for `lobby/sessions/{uuid}.json`.

use axis_store::{GameStore, PersistedSession, SESSION_PREFIX, session_blob_key, uuid_from_prefixed_json_key};
use uuid::Uuid;

use crate::entity::{EntityAction, assign_create_id, from_value, print_json, print_parsed_or_raw, read_json_value, reconcile_id_value};

async fn load_session(store: &dyn GameStore, id: Uuid) -> Result<Option<PersistedSession>, String> {
    let Some(bytes) = store.get_bytes(&session_blob_key(id)).await? else {
        return Ok(None);
    };
    let session: PersistedSession = serde_json::from_slice(&bytes).map_err(|err| format!("failed to parse session {id}: {err}"))?;
    Ok(Some(session))
}

async fn persist_session(store: &dyn GameStore, session: &PersistedSession) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(session).map_err(|err| format!("failed to serialize session: {err}"))?;
    store.put_bytes(&session_blob_key(session.id), &json).await
}

pub async fn run(store: &dyn GameStore, action: EntityAction) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        EntityAction::List => {
            let mut ids: Vec<Uuid> =
                store.list_keys(SESSION_PREFIX).await?.into_iter().filter_map(|key| uuid_from_prefixed_json_key(&key, SESSION_PREFIX)).collect();
            ids.sort_unstable();
            for id in ids {
                println!("{id}");
            }
        }
        EntityAction::Get { id } => {
            let bytes = store.get_bytes(&session_blob_key(id)).await?.ok_or_else(|| format!("session {id} not found"))?;
            print_parsed_or_raw::<PersistedSession>(&bytes)?;
        }
        EntityAction::Create { file } => {
            let mut value = read_json_value(&file)?;
            assign_create_id(&mut value)?;
            let session: PersistedSession = from_value(value)?;
            persist_session(store, &session).await?;
            print_json(&session)?;
        }
        EntityAction::Put { id, file } => {
            let mut value = read_json_value(&file)?;
            reconcile_id_value(&mut value, id)?;
            let session: PersistedSession = from_value(value)?;
            persist_session(store, &session).await?;
            print_json(&session)?;
        }
        EntityAction::Delete { id } => {
            if load_session(store, id).await?.is_none() {
                return Err(format!("session {id} not found").into());
            }
            store.delete_bytes(&session_blob_key(id)).await?;
            println!("{id}");
        }
    }
    Ok(())
}

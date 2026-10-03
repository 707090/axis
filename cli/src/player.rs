//! CRUD for `lobby/players/{uuid}.json`.

use axis_store::{GameStore, PLAYER_PREFIX, PersistedPlayer, persist_player, player_blob_key, uuid_from_prefixed_json_key};
use uuid::Uuid;

use crate::entity::{EntityAction, assign_create_id, from_value, print_json, print_parsed_or_raw, read_json_value, reconcile_id_value};

pub async fn run(store: &dyn GameStore, action: EntityAction) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        EntityAction::List => {
            let mut ids: Vec<Uuid> =
                store.list_keys(PLAYER_PREFIX).await?.into_iter().filter_map(|key| uuid_from_prefixed_json_key(&key, PLAYER_PREFIX)).collect();
            ids.sort_unstable();
            for id in ids {
                println!("{id}");
            }
        }
        EntityAction::Get { id } => {
            let bytes = store.get_bytes(&player_blob_key(id)).await?.ok_or_else(|| format!("player {id} not found"))?;
            print_parsed_or_raw::<PersistedPlayer>(&bytes)?;
        }
        EntityAction::Create { file } => {
            let mut value = read_json_value(&file)?;
            assign_create_id(&mut value)?;
            let player: PersistedPlayer = from_value(value)?;
            persist_player(store, &player).await?;
            print_json(&player)?;
        }
        EntityAction::Put { id, file } => {
            let mut value = read_json_value(&file)?;
            reconcile_id_value(&mut value, id)?;
            let player: PersistedPlayer = from_value(value)?;
            persist_player(store, &player).await?;
            print_json(&player)?;
        }
        EntityAction::Delete { id } => {
            if store.get_bytes(&player_blob_key(id)).await?.is_none() {
                return Err(format!("player {id} not found").into());
            }
            store.delete_bytes(&player_blob_key(id)).await?;
            println!("{id}");
        }
    }
    Ok(())
}

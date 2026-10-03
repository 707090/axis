//! CRUD for `lobby/rooms/{uuid}.json`.

use axis_store::{GameStore, ROOM_PREFIX, Room, room_blob_key, uuid_from_prefixed_json_key};
use uuid::Uuid;

use crate::entity::{EntityAction, assign_create_id, from_value, print_json, print_parsed_or_raw, read_json_value, reconcile_id_value};

async fn load_room(store: &dyn GameStore, id: Uuid) -> Result<Option<Room>, String> {
    let Some(bytes) = store.get_bytes(&room_blob_key(id)).await? else {
        return Ok(None);
    };
    let room: Room = serde_json::from_slice(&bytes).map_err(|err| format!("failed to parse room {id}: {err}"))?;
    Ok(Some(room))
}

async fn persist_room(store: &dyn GameStore, room: &Room) -> Result<(), String> {
    let id = Uuid::parse_str(&room.id).map_err(|err| format!("invalid room id: {err}"))?;
    let json = serde_json::to_vec_pretty(room).map_err(|err| format!("failed to serialize room: {err}"))?;
    store.put_bytes(&room_blob_key(id), &json).await
}

pub async fn run(store: &dyn GameStore, action: EntityAction) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        EntityAction::List => {
            let mut ids: Vec<Uuid> = store.list_keys(ROOM_PREFIX).await?.into_iter().filter_map(|key| uuid_from_prefixed_json_key(&key, ROOM_PREFIX)).collect();
            ids.sort_unstable();
            for id in ids {
                println!("{id}");
            }
        }
        EntityAction::Get { id } => {
            let bytes = store.get_bytes(&room_blob_key(id)).await?.ok_or_else(|| format!("room {id} not found"))?;
            print_parsed_or_raw::<Room>(&bytes)?;
        }
        EntityAction::Create { file } => {
            let mut value = read_json_value(&file)?;
            assign_create_id(&mut value)?;
            let room: Room = from_value(value)?;
            persist_room(store, &room).await?;
            print_json(&room)?;
        }
        EntityAction::Put { id, file } => {
            let mut value = read_json_value(&file)?;
            reconcile_id_value(&mut value, id)?;
            let room: Room = from_value(value)?;
            persist_room(store, &room).await?;
            print_json(&room)?;
        }
        EntityAction::Delete { id } => {
            if load_room(store, id).await?.is_none() {
                return Err(format!("room {id} not found").into());
            }
            store.delete_bytes(&room_blob_key(id)).await?;
            println!("{id}");
        }
    }
    Ok(())
}

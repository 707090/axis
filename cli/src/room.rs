//! CRUD for `lobby/rooms/{uuid}.json`.

use axis_store::{GameStore, ROOM_PREFIX, Room, room_blob_key};
use uuid::Uuid;

use crate::crud::{self, CrudAction, CrudEntity};

impl CrudEntity for Room {
    const NAME: &'static str = "room";
    const PREFIX: &'static str = ROOM_PREFIX;

    fn blob_key(id: Uuid) -> String {
        room_blob_key(id)
    }

    async fn persist_entity(store: &dyn GameStore, entity: &Self) -> Result<(), Box<dyn std::error::Error>> {
        let id = Uuid::parse_str(&entity.id).map_err(|err| format!("invalid room id: {err}"))?;
        let json = serde_json::to_vec_pretty(entity).map_err(|err| format!("failed to serialize room: {err}"))?;
        store.put_bytes(&room_blob_key(id), &json).await?;
        Ok(())
    }
}

pub async fn run(store: &dyn GameStore, action: CrudAction) -> Result<(), Box<dyn std::error::Error>> {
    crud::run::<Room>(store, action).await
}

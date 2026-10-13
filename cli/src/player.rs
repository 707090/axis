//! CRUD for `lobby/players/{uuid}.json`.

use axis_store::{GameStore, PLAYER_PREFIX, PersistedPlayer, persist_player, player_blob_key};
use uuid::Uuid;

use crate::crud::{self, CrudAction, CrudEntity};

impl CrudEntity for PersistedPlayer {
    const NAME: &'static str = "player";
    const PREFIX: &'static str = PLAYER_PREFIX;

    fn blob_key(id: Uuid) -> String {
        player_blob_key(id)
    }

    async fn persist_entity(store: &dyn GameStore, entity: &Self) -> Result<(), Box<dyn std::error::Error>> {
        persist_player(store, entity).await?;
        Ok(())
    }
}

pub async fn run(store: &dyn GameStore, action: CrudAction) -> Result<(), Box<dyn std::error::Error>> {
    crud::run::<PersistedPlayer>(store, action).await
}

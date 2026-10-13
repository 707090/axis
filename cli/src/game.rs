//! CRUD for `games/{uuid}.json` ([`PersistedGame`](axis_store::PersistedGame)).

use axis_store::{GameStore, PersistedGame};
use uuid::Uuid;

use crate::crud::{self, CrudAction, CrudEntity};

impl CrudEntity for PersistedGame {
    const NAME: &'static str = "game";
    const PREFIX: &'static str = "games/";

    fn blob_key(id: Uuid) -> String {
        format!("games/{id}.json")
    }

    async fn list_ids(store: &dyn GameStore) -> Result<Vec<Uuid>, Box<dyn std::error::Error>> {
        let mut ids = store.list_ids().await?;
        ids.sort_unstable();
        Ok(ids)
    }

    async fn persist_entity(store: &dyn GameStore, entity: &Self) -> Result<(), Box<dyn std::error::Error>> {
        store.put(entity).await?;
        Ok(())
    }
}

pub async fn run(store: &dyn GameStore, action: CrudAction) -> Result<(), Box<dyn std::error::Error>> {
    crud::run::<PersistedGame>(store, action).await
}

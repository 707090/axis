//! CRUD for `games/{uuid}.json` ([`PersistedGame`](axis_store::PersistedGame)).

use axis_store::{GameStore, PersistedGame};

use crate::entity::{EntityAction, assign_create_id, from_value, print_json, read_json_value, reconcile_id_value};

pub async fn run(store: &dyn GameStore, action: EntityAction) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        EntityAction::List => {
            let mut ids = store.list_ids().await?;
            ids.sort_unstable();
            for id in ids {
                println!("{id}");
            }
        }
        EntityAction::Get { id } => {
            let record = store.get(id).await?.ok_or_else(|| format!("game {id} not found"))?;
            print_json(&record)?;
        }
        EntityAction::Create { file } => {
            let mut value = read_json_value(&file)?;
            assign_create_id(&mut value)?;
            let record: PersistedGame = from_value(value)?;
            store.put(&record).await?;
            print_json(&record)?;
        }
        EntityAction::Put { id, file } => {
            let mut value = read_json_value(&file)?;
            reconcile_id_value(&mut value, id)?;
            let record: PersistedGame = from_value(value)?;
            store.put(&record).await?;
            print_json(&record)?;
        }
        EntityAction::Delete { id } => {
            if store.get(id).await?.is_none() {
                return Err(format!("game {id} not found").into());
            }
            store.delete(id).await?;
            println!("{id}");
        }
    }
    Ok(())
}

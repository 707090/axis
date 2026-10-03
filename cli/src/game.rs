//! CRUD for `games/{uuid}.json` ([`PersistedGame`](axis_store::PersistedGame)).

use axis_store::{GameStore, PersistedGame};

use crate::entity::{EntityAction, assign_create_id, from_value, print_json, print_parsed_or_raw, read_json_value, reconcile_id_value};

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
            let bytes = store.get_bytes(&format!("games/{id}.json")).await?.ok_or_else(|| format!("game {id} not found"))?;
            print_parsed_or_raw::<PersistedGame>(&bytes)?;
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
            let key = format!("games/{id}.json");
            if store.get_bytes(&key).await?.is_none() {
                return Err(format!("game {id} not found").into());
            }
            store.delete_bytes(&key).await?;
            println!("{id}");
        }
    }
    Ok(())
}

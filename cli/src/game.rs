//! CRUD for `games/{uuid}.json` ([`PersistedGame`](axis_store::PersistedGame)).

use axis_store::{GameStore, PLAYER_PREFIX, PersistedGame, load_player, persist_player, uuid_from_prefixed_json_key};
use uuid::Uuid;

use crate::crud::{self, CrudCmd, CrudEntity};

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

pub async fn run(store: &dyn GameStore, action: CrudCmd) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        CrudCmd::Delete { id } => delete_game(store, id).await,
        other => crud::run::<PersistedGame>(store, other).await,
    }
}

/// Delete the game blob and drop matching seat entries from every lobby player.
///
/// Mirrors the player half of the server's `forget_game` path so CLI deletes do not leave
/// stale rows on `/lobby/me/games`. Uses [`GameStore::get`] / [`GameStore::delete`] (not raw
/// blob keys) so the memory backend's separate game map is covered the same as fs/S3.
async fn delete_game(store: &dyn GameStore, id: Uuid) -> Result<(), Box<dyn std::error::Error>> {
    if store.get(id).await?.is_none() {
        return Err(format!("game {id} not found").into());
    }
    store.delete(id).await?;
    detach_game_from_players(store, &id.to_string()).await?;
    println!("{id}");
    Ok(())
}

async fn detach_game_from_players(store: &dyn GameStore, game_id: &str) -> Result<(), Box<dyn std::error::Error>> {
    for key in store.list_keys(PLAYER_PREFIX).await? {
        let Some(player_id) = uuid_from_prefixed_json_key(&key, PLAYER_PREFIX) else {
            continue;
        };
        let Some(mut player) = load_player(store, player_id).await? else {
            continue;
        };
        let before = player.games.len();
        player.games.retain(|game| game.game_id != game_id);
        if player.games.len() != before {
            persist_player(store, &player).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axis_engine::domain::api::openapi_gen::GameConfigDerivation;
    use axis_store::{MemoryGameStore, PersistedPlayer, PlayerGame, persist_player};

    fn player_with_games(name: &str, game_ids: &[&str]) -> PersistedPlayer {
        let mut player = PersistedPlayer::new(name.into());
        for (i, game_id) in game_ids.iter().enumerate() {
            player.games.push(PlayerGame {
                game_id: (*game_id).to_string(),
                power_id: (i + 1) as u16,
                power_name: format!("Power{}", i + 1),
                ruleset_id: "scenario".into(),
                public_key: "pk".into(),
                private_key: "sk".into(),
            });
        }
        player
    }

    #[tokio::test]
    async fn delete_game_removes_seats_from_all_players() {
        let store = MemoryGameStore::new();
        let game_id = Uuid::new_v4();
        let keep_id = Uuid::new_v4().to_string();
        let gone = game_id.to_string();

        let record = PersistedGame::new(game_id, [0u8; 32], vec!["pk".into()], vec![], &[], GameConfigDerivation { layers: vec![] });
        store.put(&record).await.unwrap();

        let mut alice = player_with_games("Alice", &[&gone, &keep_id]);
        let mut bob = player_with_games("Bob", &[&gone]);
        let carol = player_with_games("Carol", &[&keep_id]);
        persist_player(&store, &alice).await.unwrap();
        persist_player(&store, &bob).await.unwrap();
        persist_player(&store, &carol).await.unwrap();

        delete_game(&store, game_id).await.unwrap();

        assert!(store.get(game_id).await.unwrap().is_none());

        alice = load_player(&store, alice.id).await.unwrap().unwrap();
        bob = load_player(&store, bob.id).await.unwrap().unwrap();
        let carol = load_player(&store, carol.id).await.unwrap().unwrap();

        assert_eq!(alice.games.len(), 1);
        assert_eq!(alice.games[0].game_id, keep_id);
        assert!(bob.games.is_empty());
        assert_eq!(carol.games.len(), 1);
        assert_eq!(carol.games[0].game_id, keep_id);
    }

    #[tokio::test]
    async fn delete_missing_game_errors_without_touching_players() {
        let store = MemoryGameStore::new();
        let missing = Uuid::new_v4();
        let mut player = player_with_games("Scott", &[&missing.to_string()]);
        persist_player(&store, &player).await.unwrap();

        let err = delete_game(&store, missing).await.unwrap_err();
        assert!(err.to_string().contains("not found"), "{err}");

        player = load_player(&store, player.id).await.unwrap().unwrap();
        assert_eq!(player.games.len(), 1);
    }
}

//! CRUD for `games/{uuid}.json` ([`PersistedGame`](axis_store::PersistedGame)).

use std::collections::BTreeSet;

use axis_store::{
    GameStore, PLAYER_PREFIX, PersistedGame, delete_game_seat_roster, load_game_seat_roster, load_player, persist_player, uuid_from_prefixed_json_key,
};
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

/// Delete the game blob, detach matching seats from lobby players, and drop the seat roster.
///
/// Player ids come from the game's `GameSeatRoster` when present (lobby-started games).
/// Scenario-run games have no roster, so those fall back to scanning every player. Uses
/// [`GameStore::get`] / [`GameStore::delete`] so the memory backend's separate game map is
/// covered the same as fs/S3.
async fn delete_game(store: &dyn GameStore, id: Uuid) -> Result<(), Box<dyn std::error::Error>> {
    if store.get(id).await?.is_none() {
        return Err(format!("game {id} not found").into());
    }
    store.delete(id).await?;
    detach_game_from_players(store, id).await?;
    delete_game_seat_roster(store, id).await?;
    println!("{id}");
    Ok(())
}

async fn detach_game_from_players(store: &dyn GameStore, game_id: Uuid) -> Result<(), Box<dyn std::error::Error>> {
    let game_id_str = game_id.to_string();
    let player_ids = match load_game_seat_roster(store, game_id).await? {
        Some(roster) => roster.seats.values().map(|seat| seat.player_id).collect::<BTreeSet<_>>(),
        None => {
            let mut ids = BTreeSet::new();
            for key in store.list_keys(PLAYER_PREFIX).await? {
                if let Some(player_id) = uuid_from_prefixed_json_key(&key, PLAYER_PREFIX) {
                    ids.insert(player_id);
                }
            }
            ids
        }
    };

    for player_id in player_ids {
        let Some(mut player) = load_player(store, player_id).await? else {
            continue;
        };
        let before = player.games.len();
        player.games.retain(|game| game.game_id != game_id_str);
        if player.games.len() != before {
            persist_player(store, &player).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use axis_engine::domain::api::openapi_gen::GameConfigDerivation;
    use axis_store::{GameSeat, GameSeatRoster, MemoryGameStore, PersistedPlayer, PlayerGame, load_game_seat_roster, persist_game_seat_roster, persist_player};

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

    async fn put_game(store: &MemoryGameStore, game_id: Uuid) {
        let record = PersistedGame::new(game_id, [0u8; 32], vec!["pk".into()], vec![], &[], GameConfigDerivation { layers: vec![] });
        store.put(&record).await.unwrap();
    }

    #[tokio::test]
    async fn delete_game_uses_roster_player_ids_and_deletes_roster() {
        let store = MemoryGameStore::new();
        let game_id = Uuid::new_v4();
        let keep_id = Uuid::new_v4().to_string();
        let gone = game_id.to_string();
        put_game(&store, game_id).await;

        let mut alice = player_with_games("Alice", &[&gone, &keep_id]);
        let mut bob = player_with_games("Bob", &[&gone]);
        // Unrelated player with a seat for this game id but not on the roster — must stay attached
        // so we can prove the roster path does not scan every player.
        let mut carol = player_with_games("Carol", &[&gone, &keep_id]);
        persist_player(&store, &alice).await.unwrap();
        persist_player(&store, &bob).await.unwrap();
        persist_player(&store, &carol).await.unwrap();

        let mut seats = BTreeMap::new();
        seats.insert(
            1,
            GameSeat {
                player_id: alice.id,
                player_name: alice.name.clone(),
            },
        );
        seats.insert(
            2,
            GameSeat {
                player_id: bob.id,
                player_name: bob.name.clone(),
            },
        );
        persist_game_seat_roster(&store, &GameSeatRoster { game_id: gone.clone(), seats }).await.unwrap();

        delete_game(&store, game_id).await.unwrap();

        assert!(store.get(game_id).await.unwrap().is_none());
        assert!(load_game_seat_roster(&store, game_id).await.unwrap().is_none());

        alice = load_player(&store, alice.id).await.unwrap().unwrap();
        bob = load_player(&store, bob.id).await.unwrap().unwrap();
        carol = load_player(&store, carol.id).await.unwrap().unwrap();

        assert_eq!(alice.games.len(), 1);
        assert_eq!(alice.games[0].game_id, keep_id);
        assert!(bob.games.is_empty());
        // Carol was not on the roster, so her stale seat was not cleaned up.
        assert_eq!(carol.games.len(), 2);
        assert!(carol.games.iter().any(|g| g.game_id == gone));
    }

    #[tokio::test]
    async fn delete_game_without_roster_scans_all_players() {
        let store = MemoryGameStore::new();
        let game_id = Uuid::new_v4();
        let keep_id = Uuid::new_v4().to_string();
        let gone = game_id.to_string();
        put_game(&store, game_id).await;

        let mut alice = player_with_games("Alice", &[&gone, &keep_id]);
        let mut bob = player_with_games("Bob", &[&gone]);
        let carol = player_with_games("Carol", &[&keep_id]);
        persist_player(&store, &alice).await.unwrap();
        persist_player(&store, &bob).await.unwrap();
        persist_player(&store, &carol).await.unwrap();

        delete_game(&store, game_id).await.unwrap();

        assert!(store.get(game_id).await.unwrap().is_none());
        assert!(load_game_seat_roster(&store, game_id).await.unwrap().is_none());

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
    async fn delete_missing_game_errors_without_touching_players_or_roster() {
        let store = MemoryGameStore::new();
        let missing = Uuid::new_v4();
        let mut player = player_with_games("Scott", &[&missing.to_string()]);
        persist_player(&store, &player).await.unwrap();
        persist_game_seat_roster(
            &store,
            &GameSeatRoster {
                game_id: missing.to_string(),
                seats: BTreeMap::from([(
                    1,
                    GameSeat {
                        player_id: player.id,
                        player_name: player.name.clone(),
                    },
                )]),
            },
        )
        .await
        .unwrap();

        let err = delete_game(&store, missing).await.unwrap_err();
        assert!(err.to_string().contains("not found"), "{err}");

        player = load_player(&store, player.id).await.unwrap().unwrap();
        assert_eq!(player.games.len(), 1);
        assert!(load_game_seat_roster(&store, missing).await.unwrap().is_some());
    }
}

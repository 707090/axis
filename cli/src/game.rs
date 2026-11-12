//! Game store CRUD helpers + special commands (`replay`, …).

use std::collections::BTreeSet;

use axis_engine::domain::Game;
use axis_engine::domain::api::compose::compose_derivation;
use axis_engine::random::ReplayRng;
use axis_engine::trace::{self, PlayEvent};
use axis_store::{
    GameStore, PLAYER_PREFIX, PersistedGame, delete_game_seat_roster, load_game_seat_roster, load_library, load_player, persist_player, resolve_config_dir,
    uuid_from_prefixed_json_key,
};
use clap::Subcommand;
use uuid::Uuid;

use crate::crud::{self, CrudCmd, CrudEntity, from_value, read_json_value};
use crate::either_cmd::Either;
use crate::store_open::{self, StoreKind};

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

/// Game-only clap verbs (not shared CRUD).
#[derive(Debug, Subcommand)]
pub enum GameCmd {
    /// Step-replay a game's history with the public roll log; emit play-trace JSONL on stdout.
    Replay {
        /// Game uuid in the store (omit when using `--file`).
        id: Option<Uuid>,
        /// PersistedGame JSON path, or `-` for stdin.
        #[arg(long)]
        file: Option<String>,
        /// Stop after applying this history index (inclusive).
        #[arg(long)]
        until: Option<usize>,
    },
}

pub async fn run(store_kind: StoreKind, cmd: Either<CrudCmd, GameCmd>) -> Result<(), Box<dyn std::error::Error>> {
    match cmd {
        Either::Left(crud) => {
            let opened = store_open::open_game_store(store_kind)?;
            match crud {
                CrudCmd::Delete { id } => delete_game(opened.store.as_ref(), id).await,
                other => crud::run::<PersistedGame>(opened.store.as_ref(), other).await,
            }
        }
        Either::Right(special) => run_special(store_kind, special).await,
    }
}

async fn run_special(store_kind: StoreKind, cmd: GameCmd) -> Result<(), Box<dyn std::error::Error>> {
    match cmd {
        GameCmd::Replay {
            id: None,
            file: Some(file),
            until,
        } => {
            let value = read_json_value(&file)?;
            let record: PersistedGame = from_value(value)?;
            replay_record(&record, until)?;
        }
        GameCmd::Replay { id, file, until } => {
            let opened = store_open::open_game_store(store_kind)?;
            let record = load_replay_record(opened.store.as_ref(), id, file.as_deref()).await?;
            replay_record(&record, until)?;
        }
    }
    Ok(())
}

async fn load_replay_record(store: &dyn GameStore, id: Option<Uuid>, file: Option<&str>) -> Result<PersistedGame, Box<dyn std::error::Error>> {
    match (id, file) {
        (Some(id), None) => {
            let record = store.get(id).await?.ok_or_else(|| format!("game {id} not found"))?;
            Ok(record)
        }
        (None, Some(file)) => {
            let value = read_json_value(file)?;
            Ok(from_value(value)?)
        }
        (Some(_), Some(_)) => Err("game replay: pass either <id> or --file, not both".into()),
        (None, None) => Err("game replay requires <id> or --file".into()),
    }
}

fn replay_record(record: &PersistedGame, until: Option<usize>) -> Result<(), Box<dyn std::error::Error>> {
    let config_dir = resolve_config_dir();
    let library = load_library(&config_dir).map_err(|err| format!("load_library({}): {err}", config_dir.display()))?;
    let game_config = compose_derivation(&library, &record.derivation).map_err(|err| format!("compose_derivation: {err}"))?;
    let roll_log = record.parse_roll_log()?;
    let logged = roll_log.len();

    let _guard = trace::install_guarded(|event: PlayEvent| match serde_json::to_string(&event) {
        Ok(line) => println!("{line}"),
        Err(err) => eprintln!("axis-cli: serialize play event: {err}"),
    });

    let mut game = Game::with_rng(&game_config, ReplayRng::new(roll_log).into());
    for (index, action) in record.history.iter().enumerate() {
        if until.is_some_and(|max| index > max) {
            break;
        }
        let kind = serde_json::to_value(action)
            .ok()
            .and_then(|value| value.get("kind").and_then(|kind| kind.as_str()).map(str::to_owned))
            .unwrap_or_else(|| "?".to_owned());
        eprintln!("[{index}] {kind}");
        game.play_wire(action.clone()).map_err(|err| format!("replay failed at action {index} ({kind}): {err:?}"))?;
    }

    if until.is_none() {
        let axis_engine::random::GameRngBox::Replay(rng) = &game.rng else {
            unreachable!("replay installs ReplayRng");
        };
        if rng.missing() > 0 {
            return Err(format!("roll log exhausted: missing {} batch(es)", rng.missing()).into());
        }
        if rng.consumed() != logged {
            return Err(format!("roll log not fully consumed: consumed {} of {logged}", rng.consumed()).into());
        }
    }
    Ok(())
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

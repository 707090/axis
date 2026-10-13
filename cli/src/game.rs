//! CRUD + replay for `games/{uuid}.json` ([`PersistedGame`](axis_store::PersistedGame)).

use axis_engine::domain::Game;
use axis_engine::domain::api::compose::compose_derivation;
use axis_engine::random::ReplayRng;
use axis_engine::trace::{self, PlayEvent};
use axis_store::{GameStore, PersistedGame, load_library, resolve_config_dir};
use clap::Subcommand;
use uuid::Uuid;

use crate::crud::{self, CrudCmd, CrudEntity, from_value, read_json_value};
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

#[derive(Debug, clap::Args)]
pub struct GameCmd {
    #[command(subcommand)]
    pub action: GameAction,
}

#[derive(Debug, Subcommand)]
pub enum GameAction {
    /// Print one game id per line.
    List,
    /// Print the game JSON document (or `{ raw, error }` if typed parse fails).
    Get { id: Uuid },
    /// Create a new game (generates id; body from --file).
    Create {
        /// JSON body path, or `-` for stdin (default).
        #[arg(long, default_value = "-")]
        file: String,
    },
    /// Replace an existing game by id (body from --file).
    Put {
        id: Uuid,
        /// JSON body path, or `-` for stdin (default).
        #[arg(long, default_value = "-")]
        file: String,
    },
    /// Delete a game by id.
    Delete { id: Uuid },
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

pub async fn run(store_kind: StoreKind, action: GameAction) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        GameAction::Replay {
            id: None,
            file: Some(file),
            until,
        } => {
            let value = read_json_value(&file)?;
            let record: PersistedGame = from_value(value)?;
            replay_record(&record, until)?;
        }
        GameAction::Replay { id, file, until } => {
            let opened = store_open::open_game_store(store_kind)?;
            let record = load_replay_record(opened.store.as_ref(), id, file.as_deref()).await?;
            replay_record(&record, until)?;
        }
        action => {
            let opened = store_open::open_game_store(store_kind)?;
            let crud = match action {
                GameAction::List => CrudCmd::List,
                GameAction::Get { id } => CrudCmd::Get { id },
                GameAction::Create { file } => CrudCmd::Create { file },
                GameAction::Put { id, file } => CrudCmd::Put { id, file },
                GameAction::Delete { id } => CrudCmd::Delete { id },
                GameAction::Replay { .. } => unreachable!("replay handled above"),
            };
            crud::run::<PersistedGame>(opened.store.as_ref(), crud).await?;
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

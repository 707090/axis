//! Persist a finished scenario as `PersistedGame` v3 and upsert lobby player "Scott".

use std::path::PathBuf;

use axis_engine::domain::Game;
use axis_engine::domain::api::compose::{ComponentLibrary, compose_derivation, load_library};
use axis_engine::domain::api::openapi_gen::GameConfigDerivation;
use axis_server::{FsGameStore, GameStore, PersistedGame, PersistedPlayer, PlayerGame, load_lobby, persist_player};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use ed25519_dalek::SigningKey;
use rand::rngs::OsRng;
use uuid::Uuid;

const SCOTT: &str = "Scott";
const RULESET_ID: &str = "scenario";

pub struct PersistOutcome {
    pub game_id: Uuid,
    pub store_dir: PathBuf,
}

/// Write the scenario game + Scott's seat keys under `AXIS_GAME_STORE_DIR`, then verify resume.
pub async fn persist_scenario(game: &Game<'_>, master: [u8; 32], derivation_json: &str, config_dir: &std::path::Path) -> Result<PersistOutcome, String> {
    let store_dir =
        std::env::var_os("AXIS_GAME_STORE_DIR").map(PathBuf::from).ok_or_else(|| "AXIS_GAME_STORE_DIR must be set (filesystem game store root)".to_string())?;

    let derivation: GameConfigDerivation =
        serde_json::from_str(derivation_json).map_err(|err| format!("embedded DERIVATION_JSON is not valid GameConfigDerivation: {err}"))?;

    let library = load_library(config_dir).map_err(|err| format!("load_library({}): {err}", config_dir.display()))?;
    let game_config = compose_derivation(&library, &derivation).map_err(|err| format!("compose_derivation: {err}"))?;
    let en = game_config.strings.as_ref().and_then(|packs| packs.locale("en")).ok_or_else(|| "composed game config missing strings locale `en`".to_string())?;

    let mut seat_public = Vec::with_capacity(game.catalogs.powers.len());
    let mut player_games = Vec::with_capacity(game.catalogs.powers.len());
    let game_id = Uuid::new_v4();
    let game_id_str = game_id.to_string();

    for (power_id, _power) in game.catalogs.powers.iter() {
        let signing = SigningKey::generate(&mut OsRng);
        let public_key = STANDARD_NO_PAD.encode(signing.verifying_key().as_bytes());
        let private_key = STANDARD_NO_PAD.encode(signing.to_bytes());
        seat_public.push(public_key.clone());
        player_games.push(PlayerGame {
            game_id: game_id_str.clone(),
            power_id: power_id.get(),
            power_name: en.power_name(*power_id),
            ruleset_id: RULESET_ID.to_string(),
            public_key,
            private_key,
        });
    }

    let record = PersistedGame::new(game_id, master, seat_public, game.history.clone(), &game.roll_log, derivation);

    let store = FsGameStore::new(&store_dir);
    store.put(&record).await?;

    let mut lobby = load_lobby(&store).await?;
    let player = if let Some(existing) = lobby.player_by_name_mut(SCOTT) {
        existing.games.extend(player_games);
        existing.clone()
    } else {
        let mut created = PersistedPlayer::new(SCOTT.to_string());
        created.games.extend(player_games);
        lobby.insert_player(created.clone());
        created
    };
    persist_player(&store, &player).await?;

    verify_resume(&library, &store, game_id).await?;

    Ok(PersistOutcome { game_id, store_dir })
}

async fn verify_resume(library: &ComponentLibrary, store: &FsGameStore, id: Uuid) -> Result<(), String> {
    let record = store.get(id).await?.ok_or_else(|| format!("persisted game {id} missing immediately after put"))?;
    if record.v != PersistedGame::VERSION {
        return Err(format!("unexpected PersistedGame version {}", record.v));
    }
    let master = record.parse_master_seed()?;
    let roll_log = record.parse_roll_log()?;
    let game_config = compose_derivation(library, &record.derivation).map_err(|err| err.to_string())?;
    let history_len = record.history.len();
    let resumed = Game::resume_secure(&game_config, master, record.history, roll_log).map_err(|err| format!("resume_secure failed: {err:?}"))?;
    if resumed.history.len() != history_len {
        return Err(format!("resume history length mismatch: got {}, expected {history_len}", resumed.history.len()));
    }
    Ok(())
}

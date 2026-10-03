//! Persist a finished scenario as `PersistedGame` v3 and attach seat keys to an existing lobby player.

use axis_engine::domain::Game;
use axis_engine::domain::api::compose::{ComponentLibrary, compose_derivation};
use axis_engine::domain::api::openapi_gen::GameConfigDerivation;
use axis_store::{GameStore, PersistedGame, PlayerGame, load_library, load_player, persist_player, resolve_config_dir};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use ed25519_dalek::SigningKey;
use rand::rngs::OsRng;
use uuid::Uuid;

const RULESET_ID: &str = "scenario";

pub struct PersistOutcome {
    pub game_id: Uuid,
    pub player_id: Uuid,
    pub store_label: String,
}

/// Write the scenario game and append seat keys on `player_id`, then verify resume.
pub async fn persist_scenario(
    store: &dyn GameStore,
    store_label: String,
    player_id: Uuid,
    game: &Game<'_>,
    master: [u8; 32],
    derivation: &GameConfigDerivation,
) -> Result<PersistOutcome, String> {
    let mut player = load_player(store, player_id).await?.ok_or_else(|| format!("player {player_id} not found; create or pass an existing lobby player id"))?;

    let config_dir = resolve_config_dir();
    let library = load_library(&config_dir).map_err(|err| format!("load_library({}): {err}", config_dir.display()))?;
    let game_config = compose_derivation(&library, derivation).map_err(|err| format!("compose_derivation: {err}"))?;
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

    let record = PersistedGame::new(game_id, master, seat_public, game.history.clone(), &game.roll_log, derivation.clone());

    store.put(&record).await?;

    player.games.extend(player_games);
    persist_player(store, &player).await?;

    verify_resume(&library, store, game_id).await?;

    Ok(PersistOutcome {
        game_id,
        player_id,
        store_label,
    })
}

async fn verify_resume(library: &ComponentLibrary, store: &dyn GameStore, id: Uuid) -> Result<(), String> {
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

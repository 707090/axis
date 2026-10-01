//! Discovered scenario registry + runner / expand entry used by the `axis-scenario` binary.

mod ctx;
mod persist;

use std::path::{Path, PathBuf};

use axis_engine::domain::api::compose::{compose_derivation, expand_profile};
use axis_engine::domain::api::openapi_gen::GameConfigDerivation;
use axis_server::resolve_config_dir;
use rand::RngCore;
use rand::rngs::OsRng;

use ctx::ScenarioCtx;

include!(concat!(env!("OUT_DIR"), "/scenario_modules.rs"));

fn lookup(name: &str) -> Option<&'static ScenarioEntry> {
    SCENARIOS.iter().find(|entry| entry.name == name)
}

fn known_names() -> Vec<&'static str> {
    SCENARIOS.iter().map(|entry| entry.name).collect()
}

/// Resolve a CLI scenario argument to a registered name (stem or path under `server/scenario/`).
pub fn resolve_scenario_name(arg: &str) -> Result<String, String> {
    if let Some(entry) = lookup(arg) {
        return Ok(entry.name.to_string());
    }

    let path = PathBuf::from(arg);
    let stem = if path.is_file() {
        path.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()).map(|s| s.to_string())
    } else if path.is_dir() {
        path.file_name().and_then(|s| s.to_str()).map(|s| s.to_string())
    } else {
        // Treat as relative path that may not exist on this machine but ends with a known name.
        path.file_name().and_then(|s| s.to_str()).map(|s| s.to_string())
    };

    if let Some(name) = stem {
        if lookup(&name).is_some() {
            return Ok(name);
        }
    }

    Err(format!("unknown scenario `{arg}`; known: {}", known_names().join(", ")))
}

pub fn list_scenarios() {
    if SCENARIOS.is_empty() {
        println!("(no scenarios discovered under server/scenario/*/)");
        return;
    }
    for entry in SCENARIOS {
        println!("{}", entry.name);
    }
}

pub async fn run_scenario(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let name = resolve_scenario_name(name)?;
    let entry = lookup(&name).expect("resolve_scenario_name checked");

    let (derivation, library) = (entry.get_derivation)();
    let game_config = compose_derivation(&library, &derivation).map_err(|err| format!("compose_derivation: {err}"))?;

    let mut master = [0u8; 32];
    OsRng.fill_bytes(&mut master);

    let mut ctx = ScenarioCtx::new(&game_config, master);
    (entry.build)(&mut ctx)?;

    let outcome = persist::persist_scenario(&ctx.game, master, &derivation).await?;

    println!("scenario `{name}` ok");
    println!("game_id={}", outcome.game_id);
    println!("url=/game/{}", outcome.game_id);
    println!("store={}", outcome.store_dir.display());
    println!(
        "note: log in as Scott with AXIS_DEV_AUTH=1. If axis-server was already running, restart it so lobby hydrate picks up Scott's seat keys (game blobs lazy-load; player keys do not)."
    );
    Ok(())
}

pub fn expand_derivation_file(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let config_dir = resolve_config_dir();
    let library = axis_server::load_library(&config_dir).map_err(|err| format!("load_library({}): {err}", config_dir.display()))?;
    let text = std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let derivation: GameConfigDerivation = serde_json::from_str(&text)?;
    let game_config = compose_derivation(&library, &derivation).map_err(|err| format!("compose_derivation: {err}"))?;
    println!("{}", serde_json::to_string_pretty(&game_config)?);
    Ok(())
}

pub fn expand_profile_id(profile_id: &str) -> Result<(), Box<dyn std::error::Error>> {
    let config_dir = resolve_config_dir();
    let library = axis_server::load_library(&config_dir).map_err(|err| format!("load_library({}): {err}", config_dir.display()))?;
    let derivation = expand_profile(&library, profile_id, &Default::default()).map_err(|err| format!("expand_profile({profile_id}): {err}"))?;
    let game_config = compose_derivation(&library, &derivation).map_err(|err| format!("compose_derivation: {err}"))?;
    println!("{}", serde_json::to_string_pretty(&game_config)?);
    Ok(())
}

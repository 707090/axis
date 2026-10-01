//! Scratch: agent one-off slot.
//!
//! Keep playtest bodies off product PRs — develop them on a side branch off the PR tip.
//! Customize `derivation.json` (including inline GameConfigLayer steps) for resume-safe overlays.

#[path = "../../src/config_library.rs"]
mod config_library;

use axis_engine::domain::api::compose::ComponentLibrary;
use axis_engine::domain::api::openapi_gen::GameConfigDerivation;
use config_library::{load_library, resolve_config_dir};

use crate::scenario::ctx::ScenarioCtx;

pub fn get_derivation() -> (GameConfigDerivation, ComponentLibrary) {
    let config_dir = resolve_config_dir();
    let library = load_library(&config_dir).unwrap_or_else(|err| panic!("load_library({}): {err}", config_dir.display()));
    let derivation: GameConfigDerivation =
        serde_json::from_str(include_str!("derivation.json")).unwrap_or_else(|err| panic!("scratch derivation.json: {err}"));
    (derivation, library)
}

pub fn build(ctx: &mut ScenarioCtx<'_>) -> Result<(), Box<dyn std::error::Error>> {
    let _ = ctx;
    Ok(())
}

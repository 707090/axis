//! Scratch: checked-in empty template for playtests.
//!
//! Copy into a new folder (gitignored) and edit there — do not fill this stub for a playtest:
//!   `cp -r cli/scenario/scratch cli/scenario/<name>`
//! See `cli/scenario/sample/` for a minimal scripted example (`force_hit_miss` + consts).

use axis_engine::domain::api::compose::ComponentLibrary;
use axis_engine::domain::api::openapi_gen::GameConfigDerivation;
use axis_store::{load_library, resolve_config_dir};

use crate::scenario::ctx::ScenarioCtx;

pub fn get_derivation() -> (GameConfigDerivation, ComponentLibrary) {
    let config_dir = resolve_config_dir();
    let library = load_library(&config_dir).unwrap_or_else(|err| panic!("load_library({}): {err}", config_dir.display()));
    let derivation: GameConfigDerivation =
        serde_json::from_str(include_str!("derivation.json")).unwrap_or_else(|err| panic!("scratch derivation.json: {err}"));
    (derivation, library)
}

pub fn build(ctx: &mut ScenarioCtx) -> Result<(), Box<dyn std::error::Error>> {
    let _ = ctx;
    Ok(())
}

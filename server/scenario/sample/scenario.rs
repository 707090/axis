//! Minimal sample: Soviet infantry attack into Belorussia with resume-safe HIT/MISS forcing.

#[path = "../../src/config_library.rs"]
mod config_library;

use axis_engine::domain::api::compose::ComponentLibrary;
use axis_engine::domain::api::convert::test::{
    combat_move, empty_mobilization, empty_noncombat_move, empty_purchase, resolve_combat, retreat, wire_move_new, wire_stack_new,
};
use axis_engine::domain::api::openapi_gen::GameConfigDerivation;
use config_library::{load_library, resolve_config_dir};

use crate::scenario::ctx::ScenarioCtx;
use super::{power, territory, unit};

pub fn get_derivation() -> (GameConfigDerivation, ComponentLibrary) {
    let config_dir = resolve_config_dir();
    let library = load_library(&config_dir).unwrap_or_else(|err| panic!("load_library({}): {err}", config_dir.display()));
    let derivation: GameConfigDerivation =
        serde_json::from_str(include_str!("derivation.json")).unwrap_or_else(|err| panic!("sample derivation.json: {err}"));
    (derivation, library)
}

pub fn build(ctx: &mut ScenarioCtx<'_>) -> Result<(), Box<dyn std::error::Error>> {
    // Already USSR's turn at setup; keeps pass_until_power / consts wired in the sample.
    ctx.pass_until_power(power::SOVIET_UNION)?;

    // One infantry → Belorussia (3 German infantry): 1 attack + 3 defense = 4 dice (padded to HIT_MISS_PATTERN_LEN).
    ctx.play(empty_purchase())?;
    ctx.play(combat_move(vec![wire_move_new(
        [territory::KARELIA_S_S_R, territory::BELORUSSIA],
        wire_stack_new(power::SOVIET_UNION, unit::INFANTRY, 1),
    )]))?;

    // Arm resume-safe misses for the combat batch, then resolve and retreat.
    ctx.force_hit_miss(&[false, false, false, false])?;
    ctx.play(resolve_combat(territory::BELORUSSIA))?;
    ctx.play(retreat(territory::KARELIA_S_S_R))?;
    ctx.play(empty_noncombat_move())?;
    ctx.play(empty_mobilization())?;
    Ok(())
}

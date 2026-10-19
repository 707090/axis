//! USSR purchase/mobilize under the 1942 minor/major IC variant.
//!
//! Karelia is a minor complex (`constant` 3) despite 2 IPC; Russia is a major (`constant` 10).
//! Six infantry: three at each factory (fills the minor cap; well under the major cap).
//! Stops on Germany Purchase so the placements are on the board.

use std::collections::BTreeMap;

use axis_engine::domain::api::compose::ComponentLibrary;
use axis_engine::domain::api::convert::test::{
    empty_combat_move, empty_noncombat_move, mobilization, purchase_stack, unit_stacks_single, wire_stack_new,
};
use axis_engine::domain::api::openapi_gen::GameConfigDerivation;
use axis_engine::domain::catalog::TerritoryId;
use axis_store::{load_library, resolve_config_dir};

use super::{power, territory, unit};
use crate::scenario::ctx::ScenarioCtx;

pub fn get_derivation() -> (GameConfigDerivation, ComponentLibrary) {
    let config_dir = resolve_config_dir();
    let library = load_library(&config_dir).unwrap_or_else(|err| panic!("load_library({}): {err}", config_dir.display()));
    let derivation: GameConfigDerivation =
        serde_json::from_str(include_str!("derivation.json")).unwrap_or_else(|err| panic!("minor_major_ic derivation.json: {err}"));
    (derivation, library)
}

pub fn build(ctx: &mut ScenarioCtx) -> Result<(), Box<dyn std::error::Error>> {
    ctx.pass_until_power(power::SOVIET_UNION)?;

    ctx.play(purchase_stack(power::SOVIET_UNION, unit::INFANTRY, 6))?;
    ctx.play(empty_combat_move())?;
    ctx.play(empty_noncombat_move())?;

    let karelia = TerritoryId::new(territory::KARELIA_S_S_R);
    let russia = TerritoryId::new(territory::RUSSIA);
    let infantry = |count: u16| unit_stacks_single(wire_stack_new(power::SOVIET_UNION, unit::INFANTRY, count));
    ctx.play(mobilization(BTreeMap::from([
        (karelia, BTreeMap::from([(karelia, infantry(3))])),
        (russia, BTreeMap::from([(russia, infantry(3))])),
    ])))?;
    Ok(())
}

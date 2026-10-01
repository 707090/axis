//! Scratch: agent one-off slot.
//!
//! Keep playtest bodies off product PRs — develop them on a side branch off the PR tip.
//! Gate catalog-specific scripts with `#[cfg(axis_scenario_catalog)]`.

use super::ctx::ScenarioCtx;

pub fn run(ctx: &mut ScenarioCtx<'_>) -> Result<(), Box<dyn std::error::Error>> {
    let _ = ctx;
    Ok(())
}

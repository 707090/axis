//! Agent one-off scenario slot. Edit freely; do not rely on this for regression samples.

use super::ctx::ScenarioCtx;

pub fn run(_ctx: &mut ScenarioCtx<'_>) -> Result<(), Box<dyn std::error::Error>> {
    // Intentionally empty — leave history at setup for ad-hoc scripting.
    Ok(())
}

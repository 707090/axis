//! Scratch: agent one-off slot.
//!
//! Keep playtest bodies off product PRs — develop them on a side branch off the PR tip.

use crate::scenario::ctx::ScenarioCtx;

pub fn build(ctx: &mut ScenarioCtx<'_>) -> Result<(), Box<dyn std::error::Error>> {
    let _ = ctx;
    Ok(())
}

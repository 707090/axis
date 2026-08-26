use crate::combat::ActiveBattle;
use crate::ruleset::Ruleset;
use crate::state::GameState;
use crate::territory::Territory;

use super::error::NextPhaseError;
use super::phase::{check_battle_order, PendingBattle};

/// Validates that `territory` is a pending battle and battle order is respected.
/// Returns the chosen pending battle on success.
pub fn validate(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    territory: &Territory,
) -> Result<PendingBattle, NextPhaseError> {
    let territory_id = ruleset.territory_id(territory);
    let pending = state.pending_battles();
    let chosen = pending
        .iter()
        .find(|battle| battle.territory == territory_id)
        .copied()
        .ok_or(NextPhaseError::NotContested(territory_id))?;
    check_battle_order(&pending, &chosen)?;
    Ok(chosen)
}

/// Validate and start an active battle in the chosen territory.
pub fn apply(
    state: &mut GameState<'_>,
    ruleset: &Ruleset,
    territory: &Territory,
) -> Result<(), NextPhaseError> {
    let chosen = validate(state, ruleset, territory)?;
    state.active_battle = Some(ActiveBattle::new(chosen.territory));
    Ok(())
}

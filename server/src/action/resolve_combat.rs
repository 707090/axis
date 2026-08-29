use crate::domain::catalog::TerritoryDef;
use crate::domain::combat::ActiveBattle;
use crate::domain::state::GameState;

use super::error::NextPhaseError;
use super::phase::{PendingBattle, check_battle_order};

/// Validates that `territory` is a pending battle and battle order is respected.
/// Returns the chosen pending battle on success.
pub fn validate(
    state: &GameState<'_>,
    territory: TerritoryDef<'_>,
) -> Result<PendingBattle, NextPhaseError> {
    let territory_id = territory.id;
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
pub fn apply<'a>(
    state: &mut GameState<'a>,
    territory: TerritoryDef<'a>,
) -> Result<(), NextPhaseError> {
    validate(state, territory)?;
    state.active_battle = Some(ActiveBattle::new(territory));
    Ok(())
}

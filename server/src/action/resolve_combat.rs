use crate::action::BattleKind;
use crate::domain::catalog::TerritoryDef;
use crate::domain::combat::ActiveBattle;
use crate::domain::state::GameState;

use super::air_carrier;
use super::error::NextPhaseError;
use super::phase::{PendingBattle, check_battle_order};

/// Validates that `territory` and `kind` match a pending battle and battle order is respected.
pub fn validate(
    state: &GameState<'_>,
    territory: TerritoryDef<'_>,
    kind: BattleKind,
) -> Result<PendingBattle, NextPhaseError> {
    let territory_id = territory.id;
    let pending = state.pending_battles();
    let chosen = pending
        .iter()
        .find(|battle| battle.territory == territory_id && battle.kind == kind)
        .copied()
        .ok_or(NextPhaseError::NotContested(territory_id))?;
    check_battle_order(&pending, &chosen)?;
    Ok(chosen)
}

/// Validate and start an active battle in the chosen territory.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    territory: TerritoryDef<'a>,
    kind: BattleKind,
) -> Result<(), NextPhaseError> {
    validate(state, territory, kind)?;
    air_carrier::launch_defender_aircraft_from_carriers(state, territory.id);
    state.active_battle = Some(ActiveBattle::new(territory, kind));
    Ok(())
}

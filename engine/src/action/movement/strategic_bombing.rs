use super::error::{MovementError, NeedsCompanion};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::combat::{BattleKind, CombatError};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardLayer, UnitMove, UnitMoveInBatch, UnitMoves};
use crate::domain::state::GameState;
use crate::domain::structure::has_bombing_target;
use std::collections::BTreeSet;

/// Validate Commit Interceptors `Move` orders: same-territory empty paths into
/// `structure_airspace`, acting power's BomberInterceptor stacks on pending SBR territories.
pub fn validate_for_commit_interceptors<'a>(state: &GameState<'a>, board: &BoardTopology<'_>, movement: &UnitMoves<'a>) -> Result<(), CombatError> {
    let TurnPhase::CommitInterceptors { power: acting_id } = state.phase else {
        return Err(CombatError::InvalidUnitMovement);
    };
    let Some(acting) = state.powers_needing_sbr_interceptor_commit(board).into_iter().find(|power| power.id == acting_id) else {
        return Err(CombatError::InvalidUnitMovement);
    };

    let pending_sbr: BTreeSet<_> =
        state.pending_battles(board).into_iter().filter(|battle| battle.kind == BattleKind::StrategicBombing).map(|battle| battle.territory).collect();

    let mut scratch = state.board.layer(BoardLayer::Default).clone();
    for unit_move in &movement.moves {
        if unit_move.destination_layer != BoardLayer::StructureAirspace {
            return Err(CombatError::InvalidUnitMovement);
        }
        if !unit_move.path().is_empty() {
            return Err(CombatError::InvalidUnitMovement);
        }
        if !pending_sbr.contains(&unit_move.origin.id) {
            return Err(CombatError::NotContested(unit_move.origin.id));
        }
        if unit_move.stack.power.id != acting.id {
            return Err(CombatError::NonActingPowerUnits);
        }
        if !unit_move.stack.unit.has_ability(UnitAbilityTag::BomberInterceptor) {
            return Err(CombatError::InvalidUnitMovement);
        }
        let Some(default_stacks) = scratch.get_mut(&unit_move.origin.id) else {
            return Err(CombatError::InvalidUnitMovement);
        };
        default_stacks.take_unit(&unit_move.stack).map_err(|_| CombatError::InvalidUnitMovement)?;
    }
    Ok(())
}

/// StructureAirspace combat-move destination: bomber/escort eligibility and a hostile bombing target.
pub(super) fn validate_strategic_bombing_destination(state: &GameState<'_>, unit_move: &UnitMove<'_>, escorts_allowed: bool) -> Result<(), MovementError> {
    let dest = unit_move.destination();
    if !unit_move.stack.unit.has_ability(UnitAbilityTag::StrategicBomber)
        && !(escorts_allowed && unit_move.stack.unit.has_ability(UnitAbilityTag::BomberEscort))
    {
        return Err(MovementError::IneligibleForStructureAirspace(unit_move.stack.unit.id));
    }
    if dest.kind != TerritoryKind::Land {
        return Err(MovementError::NotBombingTarget(dest.id));
    }
    if !state.is_territory_hostile(dest, unit_move.stack.power) {
        return Err(MovementError::NotBombingTarget(dest.id));
    }
    let Some(placement) = state.structure_at(dest.id) else {
        return Err(MovementError::NotBombingTarget(dest.id));
    };
    if !has_bombing_target(placement) {
        return Err(MovementError::NotBombingTarget(dest.id));
    }
    Ok(())
}

/// Escort-only StructureAirspace orders need a StrategicBomber sibling to the same destination.
pub(super) fn validate_no_lone_escorts_without_bomber(ctx: UnitMoveInBatch<'_, '_>, escorts_allowed: bool) -> Result<(), MovementError> {
    let unit_move = ctx.selected();
    if unit_move.destination_layer != BoardLayer::StructureAirspace {
        return Ok(());
    }
    if unit_move.stack.unit.has_ability(UnitAbilityTag::StrategicBomber) || !(escorts_allowed && unit_move.stack.unit.has_ability(UnitAbilityTag::BomberEscort))
    {
        return Ok(());
    }
    let has_bomber = ctx.others().any(|m| {
        m.destination_layer == BoardLayer::StructureAirspace
            && m.destination().id == unit_move.destination().id
            && m.stack.unit.has_ability(UnitAbilityTag::StrategicBomber)
    });
    if has_bomber {
        Ok(())
    } else {
        Err(MovementError::NeedsCompanion(NeedsCompanion::EscortWithoutBomber {
            destination: unit_move.destination().id,
        }))
    }
}

use super::error::{MovementError, NeedsCompanion};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::Catalogs;
use crate::domain::catalog::Resolve;
use crate::domain::combat::{BattleKind, CombatError};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardLayer, UnitMove, UnitMoveInBatch, UnitMoves};
use crate::domain::state::GameState;
use std::collections::BTreeSet;

/// Validate Commit Interceptors `Move` orders: same-territory empty paths into
/// `structure_airspace`, acting power's BomberInterceptor stacks on pending SBR territories.
pub fn validate_for_commit_interceptors<'a>(state: &GameState, board: &BoardTopology, movement: &UnitMoves) -> Result<(), CombatError> {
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
        if !unit_move.empty_path() {
            return Err(CombatError::InvalidUnitMovement);
        }
        if !pending_sbr.contains(&unit_move.origin) {
            return Err(CombatError::NotContested(unit_move.origin));
        }
        if unit_move.stack.power != acting.id {
            return Err(CombatError::NonActingPowerUnits);
        }
        if !unit_move.stack.unit.resolve(&state.catalogs).has_ability(UnitAbilityTag::BomberInterceptor) {
            return Err(CombatError::InvalidUnitMovement);
        }
        let Some(default_stacks) = scratch.get_mut(&unit_move.origin) else {
            return Err(CombatError::InvalidUnitMovement);
        };
        default_stacks.take_unit(&unit_move.stack).map_err(|_| CombatError::InvalidUnitMovement)?;
    }
    Ok(())
}

/// StructureAirspace combat-move destination: bomber/escort eligibility and a hostile bombing target.
pub(super) fn validate_strategic_bombing_destination(state: &GameState, unit_move: &UnitMove, escorts_allowed: bool) -> Result<(), MovementError> {
    let dest_id = unit_move.destination();
    let dest = *dest_id.resolve(&state.catalogs);
    if !unit_move.stack.unit.resolve(&state.catalogs).has_ability(UnitAbilityTag::StrategicBomber)
        && !(escorts_allowed && unit_move.stack.unit.resolve(&state.catalogs).has_ability(UnitAbilityTag::BomberEscort))
    {
        return Err(MovementError::IneligibleForStructureAirspace(unit_move.stack.unit));
    }
    if dest.kind != TerritoryKind::Land {
        return Err(MovementError::NotBombingTarget(dest_id));
    }
    if !state.is_territory_hostile(dest, *unit_move.stack.power.resolve(&state.catalogs)) {
        return Err(MovementError::NotBombingTarget(dest_id));
    }
    let Some(placement) = state.structure_at(dest_id) else {
        return Err(MovementError::NotBombingTarget(dest_id));
    };
    if !placement.is_bombing_target(&state.catalogs) {
        return Err(MovementError::NotBombingTarget(dest_id));
    }
    Ok(())
}

/// Escort-only StructureAirspace orders need a StrategicBomber sibling to the same destination.
pub(super) fn validate_no_lone_escorts_without_bomber(catalogs: &Catalogs, ctx: UnitMoveInBatch<'_>, escorts_allowed: bool) -> Result<(), MovementError> {
    let unit_move = ctx.selected();
    if unit_move.destination_layer != BoardLayer::StructureAirspace {
        return Ok(());
    }
    if unit_move.stack.unit.resolve(&catalogs).has_ability(UnitAbilityTag::StrategicBomber)
        || !(escorts_allowed && unit_move.stack.unit.resolve(&catalogs).has_ability(UnitAbilityTag::BomberEscort))
    {
        return Ok(());
    }
    let has_bomber = ctx.others().any(|m| {
        m.destination_layer == BoardLayer::StructureAirspace
            && m.destination() == unit_move.destination()
            && m.stack.unit.resolve(&catalogs).has_ability(UnitAbilityTag::StrategicBomber)
    });
    if has_bomber {
        Ok(())
    } else {
        Err(MovementError::NeedsCompanion(NeedsCompanion::EscortWithoutBomber {
            destination: unit_move.destination(),
        }))
    }
}

use super::error::MovementError;
use super::load;
use crate::domain::BattleSide;
use crate::domain::api::openapi_gen::{TerritoryKind, TerritoryTrait, UnitAbilityTag, UnitDomain};
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{Power, PowerId, TechId, Territory, TerritoryId, Unit};
use crate::domain::phase::TurnPhase;
use crate::domain::rules::Board;
use crate::domain::rules::Rules;
use crate::domain::stack::{BoardPlacements, MoveAction, UnitMove, UnitPredicate, UnitStack, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::structure::PlacedStructures;
use crate::domain::tech::owned_techs;
use crate::domain::territory_status;
use crate::domain::turn_history::TurnHistory;
use std::collections::{BTreeMap, BTreeSet};

/// Hop budget for Travel search/validation: remaining fuel, else catalog movement.
pub(super) fn travel_budget(rules: &Rules, stack: &UnitStack) -> u16 {
    if let Ok(fuel) = stack.fuel(rules) {
        fuel
    } else {
        stack.unit.resolve(&rules).stats.movement
    }
}

/// Whether `unit` may occupy `territory` by domain.
pub(super) fn validate_domain_on_territory(unit: &Unit, territory: Territory) -> Result<(), MovementError> {
    if unit.domain.allowed_on(territory.kind) {
        Ok(())
    } else {
        Err(MovementError::DomainMismatch {
            unit: unit.id,
            territory: territory.id,
        })
    }
}

/// Canal gate for a single Travel edge. Air ignores canals; same-territory hops are free.
pub(super) fn validate_canal_edge(
    turn_history: &TurnHistory,
    board: &Board,
    from: TerritoryId,
    to: TerritoryId,
    unit: &Unit,
    power: Power,
    rules: &Rules,
) -> Result<(), MovementError> {
    if unit.domain == UnitDomain::Air || from == to {
        return Ok(());
    }
    if let Some(canal) = board.canal_between(from, to) {
        if let Some(blocker) = canal.controllers.iter().copied().find(|&controller| !turn_history.alliance_controlled_at_turn_start(controller, power, rules)) {
            return Err(MovementError::CanalClosed {
                canal: canal.name.clone(),
                from,
                to,
                blocker,
            });
        }
    }
    Ok(())
}

fn validate_unit_domain_on_path(unit_move: &UnitMove, rules: &Rules) -> Result<(), MovementError> {
    let unit = unit_move.stack.unit.resolve(&rules);
    validate_domain_on_territory(unit, *unit_move.origin.resolve(&rules))?;
    for territory in unit_move.travel_steps() {
        validate_domain_on_territory(unit, *territory.resolve(&rules))?;
    }
    Ok(())
}

fn validate_path_adjacency(board: &Board, unit_move: &UnitMove) -> Result<(), MovementError> {
    let mut current = unit_move.origin;
    for step in unit_move.path() {
        let MoveAction::Travel(dest) = step else {
            continue;
        };
        if *dest != current && !board.is_adjacent(current, *dest) {
            return Err(MovementError::NotAdjacent { from: current, to: *dest });
        }
        current = *dest;
    }
    Ok(())
}

fn validate_canal_passages(turn_history: &TurnHistory, board: &Board, unit_move: &UnitMove, rules: &Rules) -> Result<(), MovementError> {
    let mut current = unit_move.origin;
    for step in unit_move.path() {
        let MoveAction::Travel(dest) = step else {
            continue;
        };
        validate_canal_edge(
            turn_history,
            board,
            current,
            *dest,
            unit_move.stack.unit.resolve(&rules),
            *unit_move.stack.power.resolve(&rules),
            rules,
        )?;
        current = *dest;
    }
    Ok(())
}

fn validate_movement_limit(unit_move: &UnitMove, rules: &Rules) -> Result<(), MovementError> {
    let hops = unit_move.distance_travelled();
    // Fuel-using stacks (air) are bounded by remaining fuel, which may exceed catalog movement
    // after Long-Range Aircraft.
    let fuel = unit_move.stack.fuel(rules);
    let movement_limit = fuel.unwrap_or_else(|_| unit_move.stack.unit.resolve(&rules).stats.movement);
    if let Ok(fuel) = fuel
        && hops > fuel
    {
        return Err(MovementError::ExceedsFuel {
            unit: unit_move.stack.unit,
            need: hops,
            have: fuel,
        });
    } else if hops > movement_limit {
        return Err(MovementError::ExceedsMovement {
            unit: unit_move.stack.unit,
            hops,
            movement_limit,
        });
    }
    Ok(())
}

/// Empty hostile territory with no structure — legal Blitz hop for a Blitz-capable unit.
pub(super) fn is_blitzable_territory(
    control: &BTreeMap<TerritoryId, PowerId>,
    board: &BoardPlacements,
    structures: &PlacedStructures,
    territory: Territory,
    power: Power,
    unit: &Unit,
    rules: &Rules,
    owned: &BTreeSet<TechId>,
) -> bool {
    unit.get_ability(UnitAbilityTag::Blitz).is_some_and(|ability| ability.is_active(|_| false, owned))
        && territory_status::owner(control, territory.id).is_some_and(|owner| owner.resolve(&rules).alliance != power.alliance)
        && board.stacks_in(territory.id).is_empty()
        && structures.get(&territory.id).is_none()
}

/// Whether `unit_move` Travels through at least one blitzable intermediate (not the final hop).
pub(super) fn path_has_blitz_intermediate(state: &GameState, unit_move: &UnitMove) -> bool {
    let owned = owned_techs(&state.techs, unit_move.stack.power);
    let mut travels = unit_move.travel_steps().peekable();
    while let (Some(territory), Some(_)) = (travels.next(), travels.peek()) {
        if is_blitzable_territory(
            &state.control,
            &state.board,
            &state.structures,
            *territory.resolve(&state.rules),
            *unit_move.stack.power.resolve(&state.rules),
            unit_move.stack.unit.resolve(&state.rules),
            &state.rules,
            owned,
        ) {
            return true;
        }
    }
    false
}

/// Whether `territory` may be traversed by a unit of `unit`'s domain.
pub(super) fn validate_territory_passable(state: &GameState, territory: Territory, power: Power, unit: &Unit, allow_blitz: bool) -> Result<(), MovementError> {
    if territory.has_trait(TerritoryTrait::Impassable) {
        return Err(MovementError::ImpassableTerritory(territory.id));
    }
    match unit.domain {
        UnitDomain::Air => Ok(()),
        UnitDomain::Land | UnitDomain::Sea => {
            if !state.is_territory_hostile(territory, power) {
                return Ok(());
            }
            let owned = owned_techs(&state.techs, power.id);
            if allow_blitz && is_blitzable_territory(&state.control, &state.board, &state.structures, territory, power, unit, &state.rules, owned) {
                return Ok(());
            }
            // SubnauticalMovement (book: Treat Hostile Sea Zones as Friendly): cross hostile
            // seas unless an enemy AntiSubmarine unit is present in that zone.
            if territory.kind == TerritoryKind::Sea
                && unit.get_ability(UnitAbilityTag::SubnauticalMovement).is_some_and(|ability| {
                    ability.is_active(
                        |tag| state.board.stacks_in(territory.id).filter_units(&state.rules, BattleSide::defending(power.id) & tag).has_any(),
                        owned,
                    )
                })
            {
                return Ok(());
            }
            Err(MovementError::PassedHostileTerritory(territory.id))
        }
    }
}

/// Validate passability along intermediate travel steps, excluding the final destination.
pub(super) fn validate_path_intermediates_passable(state: &GameState, unit_move: &UnitMove, allow_blitz: bool) -> Result<(), MovementError> {
    let mut travels = unit_move.travel_steps().peekable();
    while let (Some(territory), Some(_)) = (travels.next(), travels.peek()) {
        validate_territory_passable(
            state,
            *territory.resolve(&state.rules),
            *unit_move.stack.power.resolve(&state.rules),
            unit_move.stack.unit.resolve(&state.rules),
            allow_blitz,
        )?;
    }
    Ok(())
}

/// Phase destination filter for Travel-only assault / noncombat moves (no unload / SBR).
///
/// `via_blitz` is true when the path includes a blitzable intermediate; Combat Move then allows
/// ending in a friendly territory (including returning to the origin).
pub(super) fn is_valid_travel_destination(state: &GameState, origin: TerritoryId, dest: TerritoryId, stack: &UnitStack, via_blitz: bool) -> bool {
    let origin = *origin.resolve(&state.rules);
    let dest = *dest.resolve(&state.rules);
    if dest.has_trait(TerritoryTrait::Impassable) {
        return false;
    }
    let unit = stack.unit.resolve(&state.rules);
    let power = *stack.power.resolve(&state.rules);
    if validate_domain_on_territory(unit, dest).is_err() {
        return false;
    }
    match state.phase {
        TurnPhase::CombatMove => {
            if unit.has_ability(UnitAbilityTag::NoCombatMovement) {
                return false;
            }
            let valid_combat_destination = match unit.domain {
                UnitDomain::Air => {
                    // TODO: This is overfitting to the rules rather than keeping generic. In reality is_attackable should incorporate some checks for whether there are only invulnurable units there
                    let some_non_sub_unit = state
                        .board
                        .stacks_in(dest.id)
                        .filter_units(
                            &state.rules,
                            BattleSide::defending(power.id) & !UnitPredicate::from(UnitAbilityTag::Submersible),
                        )
                        .has_any();

                    state.is_territory_attackable(dest, power.id) && some_non_sub_unit
                }
                UnitDomain::Land | UnitDomain::Sea => {
                    state.is_territory_hostile(dest, power)
                        || state.is_territory_attackable(dest, power.id)
                        || (via_blitz && state.is_territory_friendly(dest, power))
                }
            };
            // Hostile sea origin (enemy surface warships / non-Passive): Combat Move may end in a
            // non-combat destination — leave and conduct no combat (1942 2e p.12 option 4).
            // Passive-only (friendly) seas use normal Combat Move destination rules; default
            // engage, with Combat Move `disengaged_territories` to opt out of Passive-only fights.
            let valid_hostile_sea_escape = origin.kind == TerritoryKind::Sea && state.is_territory_hostile(origin, power);
            valid_combat_destination || valid_hostile_sea_escape
        }
        // Air must land friendly; SubnauticalMovement may end in a hostile sea (destroyer
        // cancels only transit — ending in the ASW zone is required, not forbidden).
        TurnPhase::NoncombatMove => {
            !state.is_territory_hostile(dest, power) || (dest.kind == TerritoryKind::Sea && unit.has_ability(UnitAbilityTag::SubnauticalMovement))
        }
        // Only aircraft use this phase; landing legality is audited on submit.
        TurnPhase::StrandedAircraftLanding { .. } => unit.domain == UnitDomain::Air,
        _ => false,
    }
}

/// Reject moves whose destination is impassable.
pub(super) fn validate_destination_passable(unit_move: &UnitMove, rules: &Rules) -> Result<(), MovementError> {
    let dest = unit_move.destination();
    if dest.resolve(&rules).has_trait(TerritoryTrait::Impassable) {
        return Err(MovementError::ImpassableTerritory(dest));
    }
    Ok(())
}

/// Own stacks may move freely. Unowned stacks are allowed only via
/// [`load::validate_carrier_control`] (ally guest Load XOR Unload).
pub(super) fn validate_stack_ownership(rules: &Rules, current: Power, unit_move: &UnitMove) -> Result<(), MovementError> {
    if unit_move.stack.power == current.id {
        Ok(())
    } else {
        load::validate_carrier_control(rules, current, unit_move)
    }
}

/// Validate a unit move path travel segments. Load and unload are validated separately, and destination is validated separately.
pub(super) fn validate_unit_move_travel_path(state: &GameState, unit_move: &UnitMove, allow_blitz: bool) -> Result<(), MovementError> {
    let board = &state.rules.board;
    if unit_move.stack.moved {
        return Err(MovementError::AlreadyMoved {
            territory: unit_move.origin,
            unit: unit_move.stack.unit,
        });
    }
    validate_stack_ownership(&state.rules, state.acting_power(), unit_move)?;
    validate_unit_domain_on_path(unit_move, &state.rules)?;
    validate_path_adjacency(board, unit_move)?;
    validate_canal_passages(&state.turn_history, board, unit_move, &state.rules)?;
    validate_path_intermediates_passable(state, unit_move, allow_blitz)?;
    validate_movement_limit(unit_move, &state.rules)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::domain::catalog::Resolve;
    use crate::domain::rules::test::GameConfigBuilder;

    use crate::action::{MovementError, NextPhaseError};
    use crate::domain::api::convert::test::{combat_move, empty_combat_move, noncombat_move};
    use crate::domain::api::convert::test::{wire_move_new, wire_stack_aircraft, wire_stack_new};
    use crate::domain::api::openapi_gen::{self, GameConfig};
    use crate::domain::api::openapi_gen::{
        CombatStats, HitConstraint, Territory as ApiTerritory, TerritoryTrait, Unit, UnitAbility, UnitAbilityTag, UnitDomain,
    };
    use crate::domain::catalog::test::{
        BLUE, FIGHTER, INFANTRY, RED, UNIT_CRUISER, UNIT_DESTROYER, UNIT_FIGHTER, UNIT_SUBMARINE, UNIT_TANK, alliances_axis, alliances_axis_allies, powers_red,
        powers_red_blue,
    };
    use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
    use crate::domain::phase::TurnPhase;
    use crate::domain::stack::UnitStack;
    use crate::domain::state::GameState;
    use crate::domain::tech::ids;
    use crate::random::test::TestGameRng;
    use std::collections::{BTreeMap, BTreeSet};

    fn impassable_neutral() -> ApiTerritory {
        ApiTerritory::land_neutral(0).with_trait(TerritoryTrait::Impassable).with_trait(TerritoryTrait::Neutral)
    }

    fn three_land_with_neutral_middle() -> GameConfig {
        GameConfigBuilder::new("impassable-neutral-middle")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units(vec![
                Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, []),
                UNIT_FIGHTER.clone(),
            ])
            .catalog_territories(vec![ApiTerritory::land(2, RED), impassable_neutral(), ApiTerritory::land(2, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16), (0u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, INFANTRY, 1)), (0u16, wire_stack_aircraft(RED, FIGHTER, 1, 4))])
            .expect_build("impassable-neutral-middle ruleset")
    }

    #[test]
    fn rejects_air_over_impassable_intermediate() {
        let mut rng = TestGameRng::new();
        let game_config = three_land_with_neutral_middle();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::ImpassableTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_land_through_impassable_intermediate() {
        let mut rng = TestGameRng::new();
        let game_config = three_land_with_neutral_middle();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::ImpassableTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_land_noncombat_into_impassable() {
        let mut rng = TestGameRng::new();
        let game_config = three_land_with_neutral_middle();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::ImpassableTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn allows_path_around_impassable() {
        let mut rng = TestGameRng::new();
        let game_config = three_land_with_neutral_middle();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::Mobilization);
    }

    #[test]
    fn rejects_combat_air_over_impassable_intermediate() {
        let mut rng = TestGameRng::new();
        const AIR_FIGHTER: UnitId = UnitId(0);
        let game_config = GameConfigBuilder::new("impassable-air-combat")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_FIGHTER])
            .catalog_territories(vec![ApiTerritory::land(2, RED), impassable_neutral(), ApiTerritory::land(2, BLUE)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([
                (0u16, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
                (2u16, wire_stack_new(BLUE, AIR_FIGHTER, 1)),
            ])
            .expect_build("impassable-air-combat ruleset");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::ImpassableTerritory(TerritoryId::new(1))));
    }

    fn three_land_enemy_middle() -> GameConfig {
        const TANK: UnitId = UnitId(0);
        GameConfigBuilder::new("blitz-enemy-middle")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![
                UNIT_TANK.clone(),
                Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, []),
            ])
            .catalog_territories(vec![ApiTerritory::land(2, RED), ApiTerritory::land(2, BLUE), ApiTerritory::land(2, BLUE)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, TANK, 1))])
            .expect_build("blitz-enemy-middle ruleset")
    }

    fn three_land_friendly_end() -> GameConfig {
        const TANK: UnitId = UnitId(0);
        GameConfigBuilder::new("blitz-friendly-end")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![
                UNIT_TANK.clone(),
                Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, []),
            ])
            .catalog_territories(vec![ApiTerritory::land(2, RED), ApiTerritory::land(3, BLUE), ApiTerritory::land(2, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, TANK, 1))])
            .expect_build("blitz-friendly-end ruleset")
    }

    #[test]
    fn allows_tank_blitz_through_empty_enemy_intermediate() {
        let mut rng = TestGameRng::new();
        const TANK: UnitId = UnitId(0);
        let game_config = three_land_enemy_middle();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(2))[0].count, 1);
        let middle = TerritoryId::new(1).resolve(&rules).clone();
        let red = *RED.resolve(&rules);
        assert_eq!(state.owner(middle.id), Some(red), "blitz intermediate is captured on commit");
        assert!(
            !state.pending_battles().iter().any(|b| b.territory == TerritoryId::new(1)),
            "no battle opened in the blitzed intermediate"
        );
    }

    #[test]
    fn allows_tank_blitz_ending_in_friendly_territory() {
        let mut rng = TestGameRng::new();
        const TANK: UnitId = UnitId(0);
        let game_config = three_land_friendly_end();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let middle = TerritoryId::new(1).resolve(&rules).clone();
        let red = *RED.resolve(&rules);
        let blue = *BLUE.resolve(&rules);
        assert_eq!(state.owner(middle.id), Some(blue));
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(2))[0].count, 1);
        assert!(state.board.stacks_in(TerritoryId::new(1)).is_empty());
        assert_eq!(state.owner(middle.id), Some(red), "blitz intermediate flips to attacker");
        assert!(state.pending_battles().is_empty(), "friendly blitz end opens no battle");
    }

    #[test]
    fn allows_tank_blitz_ending_back_at_origin() {
        let mut rng = TestGameRng::new();
        const TANK: UnitId = UnitId(0);
        let game_config = three_land_friendly_end();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let middle = TerritoryId::new(1).resolve(&rules).clone();
        let red = *RED.resolve(&rules);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 0u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(0))[0].count, 1);
        assert_eq!(state.owner(middle.id), Some(red));
        assert!(state.pending_battles().is_empty());
    }

    #[test]
    fn rejects_infantry_blitz_path_to_friendly_in_combat_move() {
        let mut rng = TestGameRng::new();
        const INFANTRY: UnitId = UnitId(1);
        let game_config = GameConfigBuilder::new("infantry-no-blitz-friendly")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![
                UNIT_TANK.clone(),
                Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, []),
            ])
            .catalog_territories(vec![ApiTerritory::land(2, RED), ApiTerritory::land(2, BLUE), ApiTerritory::land(2, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, INFANTRY, 1))])
            .expect_build("infantry-no-blitz-friendly ruleset");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_tank_blitz_during_noncombat_move() {
        let mut rng = TestGameRng::new();
        const TANK: UnitId = UnitId(0);
        let game_config = three_land_enemy_middle();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_tank_blitz_to_friendly_during_noncombat_move() {
        let mut rng = TestGameRng::new();
        const TANK: UnitId = UnitId(0);
        let game_config = three_land_friendly_end();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_infantry_through_empty_enemy_intermediate() {
        let mut rng = TestGameRng::new();
        const INFANTRY: UnitId = UnitId(1);
        let game_config = three_land_enemy_middle();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_tank_blitz_through_enemy_with_units() {
        let mut rng = TestGameRng::new();
        const TANK: UnitId = UnitId(0);
        const INFANTRY: UnitId = UnitId(1);
        let game_config = GameConfigBuilder::new("blitz-enemy-occupied")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![
                UNIT_TANK.clone(),
                Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, []),
            ])
            .catalog_territories(vec![ApiTerritory::land(2, RED), ApiTerritory::land(2, BLUE), ApiTerritory::land(2, BLUE)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, TANK, 1)), (1u16, wire_stack_new(BLUE, INFANTRY, 1))])
            .expect_build("blitz-enemy-occupied ruleset");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn allows_tank_blitz_through_two_empty_enemy_intermediates() {
        let mut rng = TestGameRng::new();
        const TANK: UnitId = UnitId(0);
        let game_config = GameConfigBuilder::new("double-blitz")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![Unit::new(
                UnitDomain::Land,
                CombatStats::new(3, 3, 3, 6),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Blitz)],
            )])
            .catalog_territories(vec![
                ApiTerritory::land(2, RED),
                ApiTerritory::land(2, BLUE),
                ApiTerritory::land(2, BLUE),
                ApiTerritory::land(2, BLUE),
            ])
            .edges([(0u16, 1u16), (1u16, 2u16), (2u16, 3u16)])
            .stacks([(0u16, wire_stack_new(RED, TANK, 1))])
            .expect_build("double-blitz ruleset");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16, 3u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(3))[0].count, 1);
        let red = *RED.resolve(&rules);
        assert_eq!(state.owner(TerritoryId::new(1)), Some(red));
        assert_eq!(state.owner(TerritoryId::new(2)), Some(red));
    }

    fn mech_tech_blitz_config() -> GameConfig {
        const MECH: UnitId = UnitId(0);
        let mut game_config = GameConfigBuilder::new("mech-tech-blitz")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![Unit::new(
                UnitDomain::Land,
                CombatStats::new(1, 2, 2, 4),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Blitz)],
            )])
            .catalog_territories(vec![ApiTerritory::land(2, RED), ApiTerritory::land(2, BLUE), ApiTerritory::land(2, BLUE)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, MECH, 1))])
            .expect_build("mech-tech-blitz ruleset");
        game_config.rules.techs = openapi_gen::RulesOverlayTechs {
            additional_properties: BTreeMap::from([(ids::IMPROVED_MECHANIZED_INFANTRY.get().to_string(), openapi_gen::Tech {})]),
        };
        if let Some(en) = game_config.strings.as_mut().and_then(|s| s.additional_properties.get_mut("en")) {
            en.insert_tech(ids::IMPROVED_MECHANIZED_INFANTRY.get(), "Improved Mechanized Infantry");
        }
        game_config.rules.units.additional_properties.get_mut("0").expect("mech").abilities[0].requires_tech = Some(ids::IMPROVED_MECHANIZED_INFANTRY.get());
        game_config.validate().expect("valid");
        game_config
    }

    #[test]
    fn rejects_mech_blitz_without_improved_mech_inf_tech() {
        let mut rng = TestGameRng::new();
        const MECH: UnitId = UnitId(0);
        let game_config = mech_tech_blitz_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, MECH, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn allows_mech_blitz_with_improved_mech_inf_tech() {
        let mut rng = TestGameRng::new();
        const MECH: UnitId = UnitId(0);
        let game_config = mech_tech_blitz_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.techs.insert(RED, BTreeSet::from([ids::IMPROVED_MECHANIZED_INFANTRY]));
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, MECH, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(2))[0].count, 1);
        let red = *RED.resolve(&rules);
        assert_eq!(state.owner(TerritoryId::new(1)), Some(red));
    }

    /// Three seas in a line. Unit 0 = submarine, unit 1 = cruiser (no ASW), unit 2 = destroyer.
    fn three_sea_subnautical(middle_blue_unit: impl Into<UnitId>, dest_blue_unit: Option<UnitId>) -> GameConfig {
        let middle_blue_unit = middle_blue_unit.into();
        let mut stacks = vec![(0u16, wire_stack_new(RED, 0u16, 1)), (1u16, wire_stack_new(BLUE, middle_blue_unit, 1))];
        if let Some(dest_unit) = dest_blue_unit {
            stacks.push((2u16, wire_stack_new(BLUE, dest_unit, 1)));
        }
        GameConfigBuilder::new("subnautical-sea")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_SUBMARINE, &UNIT_CRUISER, &UNIT_DESTROYER])
            .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea(), ApiTerritory::sea()])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks(stacks)
            .expect_build("subnautical-sea ruleset")
    }

    #[test]
    fn allows_sub_combat_through_hostile_sea_without_destroyer() {
        let mut rng = TestGameRng::new();
        const SUB: UnitId = UnitId(0);
        const CRUISER: UnitId = UnitId(1);
        let game_config = three_sea_subnautical(CRUISER, Some(CRUISER));
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(2)).iter().find(|s| s.power == RED).unwrap().count, 1);
    }

    #[test]
    fn rejects_sub_combat_through_hostile_sea_with_destroyer() {
        let mut rng = TestGameRng::new();
        const SUB: UnitId = UnitId(0);
        const CRUISER: UnitId = UnitId(1);
        const DESTROYER: UnitId = UnitId(2);
        let game_config = three_sea_subnautical(DESTROYER, Some(CRUISER));
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn allows_sub_noncombat_through_hostile_without_destroyer() {
        let mut rng = TestGameRng::new();
        const SUB: UnitId = UnitId(0);
        const CRUISER: UnitId = UnitId(1);
        let game_config = three_sea_subnautical(CRUISER, None);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(2))[0].count, 1);
        assert_eq!(state.board.stacks_in(TerritoryId::new(2))[0].power, RED);
    }

    #[test]
    fn allows_sub_noncombat_into_hostile_without_destroyer() {
        let mut rng = TestGameRng::new();
        const SUB: UnitId = UnitId(0);
        const CRUISER: UnitId = UnitId(1);
        let game_config = three_sea_subnautical(CRUISER, None);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap();

        assert!(state.board.stacks_in(TerritoryId::new(1)).iter().any(|s| s.power == RED && s.unit == SUB));
    }

    #[test]
    fn allows_sub_noncombat_into_hostile_with_destroyer() {
        let mut rng = TestGameRng::new();
        const SUB: UnitId = UnitId(0);
        const DESTROYER: UnitId = UnitId(2);
        let game_config = three_sea_subnautical(DESTROYER, None);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap();

        assert!(state.board.stacks_in(TerritoryId::new(1)).iter().any(|s| s.power == RED && s.unit == SUB));
    }

    #[test]
    fn rejects_sub_noncombat_through_hostile_with_destroyer() {
        let mut rng = TestGameRng::new();
        const SUB: UnitId = UnitId(0);
        const DESTROYER: UnitId = UnitId(2);
        let game_config = three_sea_subnautical(DESTROYER, None);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_destroyer_noncombat_through_hostile_cruiser() {
        let mut rng = TestGameRng::new();
        const CRUISER: UnitId = UnitId(1);
        let game_config = GameConfigBuilder::new("surface-no-subnautical")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_DESTROYER, &UNIT_CRUISER])
            .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea(), ApiTerritory::sea()])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, 0u16, 1)), (1u16, wire_stack_new(BLUE, CRUISER, 1))])
            .expect_build("surface-no-subnautical ruleset");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    fn two_sea_canal(controller_owner: Option<PowerId>) -> GameConfig {
        let builder = crate::domain::rules::test::GameConfigBuilder::new("canal").alliances(alliances_axis_allies()).powers(powers_red_blue()).sea().sea();
        let builder = match controller_owner {
            Some(owner) => builder.land(1, owner),
            None => builder.land_neutral(1),
        };
        builder
            .edges([(0u16, 1u16), (0u16, 2u16), (1u16, 2u16)])
            .unit(&crate::domain::catalog::test::UNIT_DESTROYER)
            .stack(0u16, wire_stack_new(RED, 0u16, 1))
            .canal("Test Canal", (0u16, 1u16), [2u16])
            .expect_build("canal")
    }

    #[test]
    fn allows_sea_through_friendly_canal() {
        let mut rng = TestGameRng::new();
        let game_config = two_sea_canal(Some(RED));
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(1))[0].count, 1);
    }

    #[test]
    fn rejects_sea_through_enemy_canal() {
        let mut rng = TestGameRng::new();
        let game_config = two_sea_canal(Some(BLUE));
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::CanalClosed {
                canal: "Test Canal".to_string(),
                from: TerritoryId::new(0),
                to: TerritoryId::new(1),
                blocker: TerritoryId::new(2),
            })
        );
    }

    #[test]
    fn rejects_sea_through_unowned_canal() {
        let mut rng = TestGameRng::new();
        let game_config = two_sea_canal(None);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::MovementError(MovementError::CanalClosed { .. })));
    }

    #[test]
    fn rejects_sea_when_one_of_two_controllers_is_hostile() {
        let mut rng = TestGameRng::new();
        let game_config = crate::domain::rules::test::GameConfigBuilder::new("suez")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .sea()
            .sea()
            .land(1, RED)
            .land(1, BLUE)
            .edges([(0u16, 1u16), (0u16, 2u16), (1u16, 2u16), (0u16, 3u16), (1u16, 3u16)])
            .unit(&crate::domain::catalog::test::UNIT_DESTROYER)
            .stack(0u16, wire_stack_new(RED, 0u16, 1))
            .canal("Suez", (0u16, 1u16), [2u16, 3u16])
            .expect_build("suez");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::MovementError(MovementError::CanalClosed { blocker, .. }) if blocker == TerritoryId::new(3)));
    }

    #[test]
    fn allows_air_over_closed_canal() {
        let mut rng = TestGameRng::new();
        let game_config = crate::domain::rules::test::GameConfigBuilder::new("air-canal")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .sea()
            .sea()
            .land(1, BLUE)
            .land(1, RED)
            .edges([(0u16, 1u16), (0u16, 2u16), (1u16, 2u16), (0u16, 3u16), (1u16, 3u16)])
            .unit(&crate::domain::catalog::test::UNIT_FIGHTER)
            .stack(3u16, wire_stack_aircraft(RED, 0u16, 1, 4))
            .canal("Test Canal", (0u16, 1u16), [2u16])
            .expect_build("air-canal");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([3u16, 0u16, 1u16, 3u16], wire_stack_aircraft(RED, 0u16, 1, 4))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(3))[0].count, 1);
    }

    #[test]
    fn sea_canal_uses_turn_start_control_not_current() {
        let mut rng = TestGameRng::new();

        let game_config = two_sea_canal(Some(BLUE));
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let bank = TerritoryId::new(2);
        let red = RED;
        state.control.insert(bank, red);

        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::MovementError(MovementError::CanalClosed { .. })));
    }

    #[test]
    fn neutral_canal_blocks_sea_both_ways_and_allows_air() {
        // West Sea (0) — East Sea (1) canal controlled by neutral Bank (2);
        // Red West (3) and Red East (4) give friendly air landing spots on each side.
        let game_config = crate::domain::rules::test::GameConfigBuilder::new("neutral-canal")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .sea()
            .sea()
            .land_neutral(1)
            .land(1, RED)
            .land(1, RED)
            .edges([(0u16, 1u16), (0u16, 2u16), (1u16, 2u16), (0u16, 3u16), (1u16, 3u16), (0u16, 4u16), (1u16, 4u16)])
            .unit(&crate::domain::catalog::test::UNIT_DESTROYER)
            .unit(&crate::domain::catalog::test::UNIT_BATTLESHIP)
            .unit(&crate::domain::catalog::test::UNIT_FIGHTER)
            .stack(0u16, wire_stack_new(RED, 1u16, 1)) // battleship in West Sea
            .stack(3u16, wire_stack_aircraft(RED, 2u16, 1, 4)) // fighter on Red West
            .canal("Neutral Straits", (0u16, 1u16), [2u16])
            .expect_build("neutral-canal");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut rng = TestGameRng::new();
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let west_to_east = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, 1u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            west_to_east,
            NextPhaseError::MovementError(MovementError::CanalClosed {
                canal: "Neutral Straits".to_string(),
                from: TerritoryId::new(0),
                to: TerritoryId::new(1),
                blocker: TerritoryId::new(2),
            })
        );

        let destroyer = UnitId::new(0).resolve(&rules).clone();
        let east_sea = TerritoryId::new(1).resolve(&rules).clone();
        let red = *RED.resolve(&rules);
        state.board.stacks_mut().merge(&rules, east_sea, UnitStack::new(red, destroyer, 1)).unwrap();

        let east_to_west = state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([1u16, 0u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            east_to_west,
            NextPhaseError::MovementError(MovementError::CanalClosed {
                canal: "Neutral Straits".to_string(),
                from: TerritoryId::new(1),
                to: TerritoryId::new(0),
                blocker: TerritoryId::new(2),
            })
        );

        state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_new([3u16, 0u16, 1u16, 4u16], wire_stack_aircraft(RED, 2u16, 1, 4))]),
                &mut rng,
            )
            .unwrap();
        let landed = state
            .board
            .stacks_in(TerritoryId::new(4))
            .iter()
            .find(|stack| stack.power == RED && stack.unit == UnitId::new(2))
            .expect("fighter crossed the neutral canal");
        assert_eq!(landed.count, 1);
        assert_eq!(landed.fuel(&rules), Ok(1));
    }
}

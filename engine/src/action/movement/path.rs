use super::error::MovementError;
use super::load;
use crate::domain::BattleSide;
use crate::domain::api::openapi_gen::{TerritoryKind, TerritoryTrait, UnitAbilityTag, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, TerritoryDef, TerritoryId, UnitDef, UnitId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardPlacements, MoveAction, UnitMove, UnitPredicate, UnitStack, UnitStackSlice};
use crate::domain::state::GameState;
use crate::domain::structure::PlacedStructures;
use crate::domain::territory_status;
use crate::domain::turn_history::TurnHistory;
use std::collections::BTreeMap;

/// Hop budget for Travel search/validation: remaining fuel, else catalog movement.
pub(super) fn travel_budget(stack: &UnitStack<'_>) -> u16 {
    if stack.spends_fuel() {
        stack.abilities.fuel.unwrap_or(0)
    } else {
        stack.unit.stats.movement
    }
}

/// Whether `unit` may occupy `territory` by domain.
pub(super) fn check_domain_on_territory(unit: UnitDef<'_>, territory: TerritoryDef<'_>) -> Result<(), MovementError> {
    if unit.domain.allowed_on(territory.kind) {
        Ok(())
    } else {
        Err(MovementError::DomainMismatch {
            unit: unit.wire().clone(),
            territory: territory.wire().clone(),
        })
    }
}

/// Canal gate for a single Travel edge. Air ignores canals; same-territory hops are free.
pub(super) fn check_canal_edge(
    turn_history: &TurnHistory<'_>,
    board: &BoardTopology<'_>,
    from: TerritoryId,
    to: TerritoryId,
    unit: UnitDef<'_>,
    power: PowerDef<'_>,
) -> Result<(), MovementError> {
    if unit.domain == UnitDomain::Air || from == to {
        return Ok(());
    }
    if let Some(canal) = board.canal_between(from, to) {
        if let Some(blocker) = canal.controllers.iter().copied().find(|&controller| !turn_history.alliance_controlled_at_turn_start(controller.id, power)) {
            return Err(MovementError::CanalClosed {
                canal: canal.name.clone(),
                from,
                to,
                blocker: blocker.id,
            });
        }
    }
    Ok(())
}

fn check_unit_domain_on_path(unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let unit = unit_move.stack.unit;
    check_domain_on_territory(unit, unit_move.origin)?;
    for territory in unit_move.travel_steps() {
        check_domain_on_territory(unit, territory)?;
    }
    Ok(())
}

fn check_path_adjacency(board: &BoardTopology<'_>, unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let mut current = unit_move.origin;
    for step in unit_move.path() {
        let MoveAction::Travel(dest) = step else {
            continue;
        };
        if dest.id != current.id && !board.is_adjacent(current.id, dest.id) {
            return Err(MovementError::NotAdjacent { from: current.id, to: dest.id });
        }
        current = *dest;
    }
    Ok(())
}

fn check_canal_passages(turn_history: &TurnHistory<'_>, board: &BoardTopology<'_>, unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let mut current = unit_move.origin;
    for step in unit_move.path() {
        let MoveAction::Travel(dest) = step else {
            continue;
        };
        check_canal_edge(turn_history, board, current.id, dest.id, unit_move.stack.unit, unit_move.stack.power)?;
        current = *dest;
    }
    Ok(())
}

fn check_movement_limit(unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let hops = unit_move.hops();
    let movement_limit = unit_move.stack.unit.stats.movement;
    if hops > movement_limit {
        return Err(MovementError::ExceedsMovement {
            unit: unit_move.stack.unit.id,
            hops,
            movement_limit,
        });
    }
    Ok(())
}

fn check_air_fuel(unit: UnitId, fuel: Option<u16>, hops: u16) -> Result<(), MovementError> {
    let Some(fuel) = fuel else {
        return Err(MovementError::MissingFuelAbility(unit));
    };
    if hops > fuel {
        return Err(MovementError::InsufficientFuel { unit, need: hops, have: fuel });
    }
    Ok(())
}

/// Empty hostile territory with no structure — legal Blitz hop for a Blitz-capable unit.
pub(super) fn is_blitzable_territory(
    control: &BTreeMap<TerritoryDef<'_>, PowerDef<'_>>,
    board: &BoardPlacements<'_>,
    structures: &PlacedStructures<'_>,
    territory: TerritoryDef<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
) -> bool {
    unit.has_ability(UnitAbilityTag::Blitz)
        && territory_status::owner(control, territory.id).is_some_and(|owner| owner.alliance != power.alliance)
        && board.stacks_in(territory.id).is_empty()
        && structures.get(&territory.id).is_none()
}

/// Whether `unit_move` Travels through at least one blitzable intermediate (not the final hop).
pub(super) fn path_has_blitz_intermediate(state: &GameState<'_>, unit_move: &UnitMove<'_>) -> bool {
    let mut travels = unit_move.travel_steps().peekable();
    while let (Some(territory), Some(_)) = (travels.next(), travels.peek()) {
        if is_blitzable_territory(
            &state.control,
            &state.board,
            &state.structures,
            territory,
            unit_move.stack.power,
            unit_move.stack.unit,
        ) {
            return true;
        }
    }
    false
}

/// Whether `territory` may be traversed by a unit of `unit`'s domain.
pub(super) fn check_territory_passable(
    state: &GameState<'_>,
    territory: TerritoryDef<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
    allow_blitz: bool,
) -> Result<(), MovementError> {
    if territory.has_trait(TerritoryTrait::Impassable) {
        return Err(MovementError::ImpassableTerritory(territory.id));
    }
    match unit.domain {
        UnitDomain::Air => Ok(()),
        UnitDomain::Land | UnitDomain::Sea => {
            if !state.is_territory_hostile(territory, power) {
                return Ok(());
            }
            if allow_blitz && is_blitzable_territory(&state.control, &state.board, &state.structures, territory, power, unit) {
                return Ok(());
            }
            // SubnauticalMovement (book: Treat Hostile Sea Zones as Friendly): cross hostile
            // seas unless an enemy AntiSubmarine unit is present in that zone.
            if territory.kind == TerritoryKind::Sea
                && unit.get_ability(UnitAbilityTag::SubnauticalMovement).is_some_and(|ability| {
                    ability.is_active(|tag| state.board.stacks_in(territory.id).filter_units(BattleSide::defending(power) & tag).has_any())
                })
            {
                return Ok(());
            }
            Err(MovementError::PassedHostileTerritory(territory.id))
        }
    }
}

/// Phase destination filter for Travel-only assault / noncombat moves (no unload / SBR).
///
/// `via_blitz` is true when the path includes a blitzable intermediate; Combat Move then allows
/// ending in a friendly territory (including returning to the origin).
pub(super) fn is_valid_travel_destination(
    state: &GameState<'_>,
    origin: TerritoryDef<'_>,
    dest: TerritoryDef<'_>,
    stack: &UnitStack<'_>,
    phase: TurnPhase,
    via_blitz: bool,
) -> bool {
    if dest.has_trait(TerritoryTrait::Impassable) {
        return false;
    }
    if check_domain_on_territory(stack.unit, dest).is_err() {
        return false;
    }
    match phase {
        TurnPhase::CombatMove => {
            if stack.unit.has_ability(UnitAbilityTag::AntiAircraft) {
                return false;
            }
            let valid_combat_destination = match stack.unit.domain {
                UnitDomain::Air => {
                    // TODO: This is overfitting to the rules rather than keeping generic. In reality is_attackable should incorporate some checks for whether there are only invulnurable units there
                    let some_non_sub_unit = state
                        .board
                        .stacks_in(dest.id)
                        .filter_units(BattleSide::defending(stack.power) & !UnitPredicate::from(UnitAbilityTag::Submersible))
                        .has_any();

                    state.is_territory_attackable(dest, stack.power) && some_non_sub_unit
                }
                UnitDomain::Land | UnitDomain::Sea => {
                    state.is_territory_hostile(dest, stack.power)
                        || state.is_territory_attackable(dest, stack.power)
                        || (via_blitz && state.is_territory_friendly(dest, stack.power))
                }
            };
            // Hostile sea origin (enemy surface warships / non-Passive): Combat Move may end in a
            // non-combat destination — leave and conduct no combat (1942 2e p.12 option 4).
            // Passive-only (friendly) seas use normal Combat Move destination rules; default
            // engage, with Combat Move `disengaged_territories` to opt out of Passive-only fights.
            let valid_hostile_sea_escape = origin.kind == TerritoryKind::Sea && state.is_territory_hostile(origin, stack.power);
            valid_combat_destination || valid_hostile_sea_escape
        }
        // Air must land friendly; SubnauticalMovement may end in a hostile sea (destroyer
        // cancels only transit — ending in the ASW zone is required, not forbidden).
        TurnPhase::NoncombatMove => {
            !state.is_territory_hostile(dest, stack.power) || (dest.kind == TerritoryKind::Sea && stack.unit.has_ability(UnitAbilityTag::SubnauticalMovement))
        }
        // Only aircraft use this phase; landing legality is audited on submit.
        TurnPhase::StrandedAircraftLanding => stack.unit.domain == UnitDomain::Air,
        _ => false,
    }
}

/// Validate passability along intermediate travel steps, excluding the final destination.
pub(super) fn check_path_intermediates_passable(state: &GameState<'_>, unit_move: &UnitMove<'_>, allow_blitz: bool) -> Result<(), MovementError> {
    let mut travels = unit_move.travel_steps().peekable();
    while let (Some(territory), Some(_)) = (travels.next(), travels.peek()) {
        check_territory_passable(state, territory, unit_move.stack.power, unit_move.stack.unit, allow_blitz)?;
    }
    Ok(())
}

/// Reject moves whose destination is impassable.
pub(super) fn check_destination_passable(unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let dest = unit_move.destination();
    if dest.has_trait(TerritoryTrait::Impassable) {
        return Err(MovementError::ImpassableTerritory(dest.id));
    }
    Ok(())
}

/// Own stacks may move freely. Unowned stacks are allowed only via
/// [`load::validate_carrier_control`] (ally guest Load XOR Unload).
pub(super) fn check_stack_ownership(current: PowerDef<'_>, unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    if unit_move.stack.power.id == current.id {
        Ok(())
    } else {
        load::validate_carrier_control(current, unit_move)
    }
}

pub(super) fn plan_unit_move_path(state: &GameState<'_>, board: &BoardTopology<'_>, unit_move: &UnitMove<'_>, phase: TurnPhase) -> Result<(), MovementError> {
    check_stack_ownership(state.current_power(), unit_move)?;
    load::validate_combat_transport_path(&state.control, state.current_power(), unit_move.path(), phase)?;
    check_unit_domain_on_path(unit_move)?;
    check_path_adjacency(board, unit_move)?;
    check_canal_passages(&state.turn_history, board, unit_move)?;
    if unit_move.stack.spends_fuel() {
        check_air_fuel(unit_move.stack.unit.id, unit_move.stack.abilities.fuel, unit_move.hops())?;
    } else {
        check_movement_limit(unit_move)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::action::{MovementError, NextPhaseError};
    use crate::domain::api::convert::{wire_move_new, wire_stack_aircraft, wire_stack_new};
    use crate::domain::api::loaded::LoadedRuleset;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, TerritoryTrait, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
    use crate::domain::phase::TurnPhase;
    use crate::domain::stack::UnitStack;
    use crate::domain::state::GameState;
    use crate::random::TestCombatRng;
    use crate::test_support::ids::{BLUE, FIGHTER, INFANTRY, RED};
    use crate::test_support::{
        UNIT_CRUISER, UNIT_DESTROYER, UNIT_FIGHTER, UNIT_SUBMARINE, UNIT_TANK, alliances_axis, alliances_axis_allies, combat_move, empty_combat_move,
        noncombat_move, powers_red, powers_red_blue,
    };

    fn impassable_neutral() -> Territory {
        Territory::land_neutral("Neutral", 0).with_trait(TerritoryTrait::Impassable).with_trait(TerritoryTrait::Neutral)
    }

    fn three_land_with_neutral_middle() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "impassable-neutral-middle",
            alliances_axis(),
            powers_red(),
            vec![
                Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, []),
                UNIT_FIGHTER.clone(),
            ],
            vec![Territory::land("Home A", 2, RED), impassable_neutral(), Territory::land("Home B", 2, RED)],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16), (0u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, INFANTRY, 1)), (0u16, wire_stack_aircraft(RED, FIGHTER, 1, 4))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("impassable-neutral-middle ruleset")
    }

    #[test]
    fn rejects_air_over_impassable_intermediate() {
        let mut rng = TestCombatRng::new();
        let loaded = three_land_with_neutral_middle();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::ImpassableTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_land_through_impassable_intermediate() {
        let mut rng = TestCombatRng::new();
        let loaded = three_land_with_neutral_middle();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::ImpassableTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_land_noncombat_into_impassable() {
        let mut rng = TestCombatRng::new();
        let loaded = three_land_with_neutral_middle();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::ImpassableTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn allows_path_around_impassable() {
        let mut rng = TestCombatRng::new();
        let loaded = three_land_with_neutral_middle();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::Mobilization);
    }

    #[test]
    fn rejects_combat_air_over_impassable_intermediate() {
        let mut rng = TestCombatRng::new();
        const AIR_FIGHTER: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "impassable-air-combat",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_FIGHTER.clone()],
            vec![Territory::land("Home A", 2, RED), impassable_neutral(), Territory::land("Home B", 2, BLUE)],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![
                (0u16, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
                (2u16, wire_stack_new(BLUE, AIR_FIGHTER, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("impassable-air-combat ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::ImpassableTerritory(TerritoryId::new(1))));
    }

    fn three_land_enemy_middle() -> LoadedRuleset {
        const TANK: u16 = 0;
        LoadedRuleset::from_parts(
            "blitz-enemy-middle",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![
                UNIT_TANK.clone(),
                Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, []),
            ],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Enemy B", 2, BLUE),
                Territory::land("Enemy C", 2, BLUE),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, TANK, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("blitz-enemy-middle ruleset")
    }

    fn three_land_friendly_end() -> LoadedRuleset {
        const TANK: u16 = 0;
        LoadedRuleset::from_parts(
            "blitz-friendly-end",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![
                UNIT_TANK.clone(),
                Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, []),
            ],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Enemy B", 3, BLUE),
                Territory::land("Home C", 2, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, TANK, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("blitz-friendly-end ruleset")
    }

    #[test]
    fn allows_tank_blitz_through_empty_enemy_intermediate() {
        let mut rng = TestCombatRng::new();
        const TANK: u16 = 0;
        let loaded = three_land_enemy_middle();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(2))[0].count, 1);
        let middle = TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(1));
        let red = PowerDef::expect_from_wire(catalogs, &crate::domain::catalog::PowerId::new(RED));
        assert_eq!(state.owner(middle.id), Some(red), "blitz intermediate is captured on commit");
        assert!(
            !state.pending_battles(&ruleset.board).iter().any(|b| b.territory == TerritoryId::new(1)),
            "no battle opened in the blitzed intermediate"
        );
    }

    #[test]
    fn allows_tank_blitz_ending_in_friendly_territory() {
        let mut rng = TestCombatRng::new();
        const TANK: u16 = 0;
        let loaded = three_land_friendly_end();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        let middle = TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(1));
        let red = PowerDef::expect_from_wire(catalogs, &crate::domain::catalog::PowerId::new(RED));
        let blue = PowerDef::expect_from_wire(catalogs, &crate::domain::catalog::PowerId::new(BLUE));
        assert_eq!(state.owner(middle.id), Some(blue));
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(2))[0].count, 1);
        assert!(state.board.stacks_in(TerritoryId::new(1)).is_empty());
        assert_eq!(state.owner(middle.id), Some(red), "blitz intermediate flips to attacker");
        assert!(state.pending_battles(&ruleset.board).is_empty(), "friendly blitz end opens no battle");
    }

    #[test]
    fn allows_tank_blitz_ending_back_at_origin() {
        let mut rng = TestCombatRng::new();
        const TANK: u16 = 0;
        let loaded = three_land_friendly_end();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        let middle = TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(1));
        let red = PowerDef::expect_from_wire(catalogs, &crate::domain::catalog::PowerId::new(RED));
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16, 0u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(0))[0].count, 1);
        assert_eq!(state.owner(middle.id), Some(red));
        assert!(state.pending_battles(&ruleset.board).is_empty());
    }

    #[test]
    fn rejects_infantry_blitz_path_to_friendly_in_combat_move() {
        let mut rng = TestCombatRng::new();
        const INFANTRY: u16 = 1;
        let loaded = LoadedRuleset::from_parts(
            "infantry-no-blitz-friendly",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![
                UNIT_TANK.clone(),
                Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, []),
            ],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Enemy B", 2, BLUE),
                Territory::land("Home C", 2, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("infantry-no-blitz-friendly ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_tank_blitz_during_noncombat_move() {
        let mut rng = TestCombatRng::new();
        const TANK: u16 = 0;
        let loaded = three_land_enemy_middle();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_tank_blitz_to_friendly_during_noncombat_move() {
        let mut rng = TestCombatRng::new();
        const TANK: u16 = 0;
        let loaded = three_land_friendly_end();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_infantry_through_empty_enemy_intermediate() {
        let mut rng = TestCombatRng::new();
        const INFANTRY: u16 = 1;
        let loaded = three_land_enemy_middle();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_tank_blitz_through_enemy_with_units() {
        let mut rng = TestCombatRng::new();
        const TANK: u16 = 0;
        const INFANTRY: u16 = 1;
        let loaded = LoadedRuleset::from_parts(
            "blitz-enemy-occupied",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![
                UNIT_TANK.clone(),
                Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, []),
            ],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Enemy B", 2, BLUE),
                Territory::land("Enemy C", 2, BLUE),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, TANK, 1)), (1u16, wire_stack_new(BLUE, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("blitz-enemy-occupied ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn allows_tank_blitz_through_two_empty_enemy_intermediates() {
        let mut rng = TestCombatRng::new();
        const TANK: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "double-blitz",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![Unit::new(
                "Tank",
                UnitDomain::Land,
                CombatStats::new(3, 3, 3, 6),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Blitz)],
            )],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Enemy B", 2, BLUE),
                Territory::land("Enemy C", 2, BLUE),
                Territory::land("Enemy D", 2, BLUE),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16), (2u16, 3u16)],
            vec![(0u16, wire_stack_new(RED, TANK, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("double-blitz ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16, 3u16], wire_stack_new(RED, TANK, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(3))[0].count, 1);
        let red = PowerDef::expect_from_wire(catalogs, &crate::domain::catalog::PowerId::new(RED));
        assert_eq!(state.owner(TerritoryId::new(1)), Some(red));
        assert_eq!(state.owner(TerritoryId::new(2)), Some(red));
    }

    /// Three seas in a line. Unit 0 = submarine, unit 1 = cruiser (no ASW), unit 2 = destroyer.
    fn three_sea_subnautical(middle_blue_unit: u16, dest_blue_unit: Option<u16>) -> LoadedRuleset {
        let mut stacks = vec![(0u16, wire_stack_new(RED, 0u16, 1)), (1u16, wire_stack_new(BLUE, middle_blue_unit, 1))];
        if let Some(dest_unit) = dest_blue_unit {
            stacks.push((2u16, wire_stack_new(BLUE, dest_unit, 1)));
        }
        LoadedRuleset::from_parts(
            "subnautical-sea",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_SUBMARINE.clone(), UNIT_CRUISER.clone(), UNIT_DESTROYER.clone()],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B"), Territory::sea("Sea C")],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            stacks,
            Vec::<(u16, u16)>::new(),
        )
        .expect("subnautical-sea ruleset")
    }

    #[test]
    fn allows_sub_combat_through_hostile_sea_without_destroyer() {
        let mut rng = TestCombatRng::new();
        const SUB: u16 = 0;
        const CRUISER: u16 = 1;
        let loaded = three_sea_subnautical(CRUISER, Some(CRUISER));
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(
            state.board.stacks_in(TerritoryId::new(2)).iter().find(|s| s.power.id == PowerId::new(RED)).unwrap().count,
            1
        );
    }

    #[test]
    fn rejects_sub_combat_through_hostile_sea_with_destroyer() {
        let mut rng = TestCombatRng::new();
        const SUB: u16 = 0;
        const CRUISER: u16 = 1;
        const DESTROYER: u16 = 2;
        let loaded = three_sea_subnautical(DESTROYER, Some(CRUISER));
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn allows_sub_noncombat_through_hostile_without_destroyer() {
        let mut rng = TestCombatRng::new();
        const SUB: u16 = 0;
        const CRUISER: u16 = 1;
        let loaded = three_sea_subnautical(CRUISER, None);
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(2))[0].count, 1);
        assert_eq!(state.board.stacks_in(TerritoryId::new(2))[0].power.id, PowerId::new(RED));
    }

    #[test]
    fn allows_sub_noncombat_into_hostile_without_destroyer() {
        let mut rng = TestCombatRng::new();
        const SUB: u16 = 0;
        const CRUISER: u16 = 1;
        let loaded = three_sea_subnautical(CRUISER, None);
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap();

        assert!(state.board.stacks_in(TerritoryId::new(1)).iter().any(|s| s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(SUB)));
    }

    #[test]
    fn allows_sub_noncombat_into_hostile_with_destroyer() {
        let mut rng = TestCombatRng::new();
        const SUB: u16 = 0;
        const DESTROYER: u16 = 2;
        let loaded = three_sea_subnautical(DESTROYER, None);
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap();

        assert!(state.board.stacks_in(TerritoryId::new(1)).iter().any(|s| s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(SUB)));
    }

    #[test]
    fn rejects_sub_noncombat_through_hostile_with_destroyer() {
        let mut rng = TestCombatRng::new();
        const SUB: u16 = 0;
        const DESTROYER: u16 = 2;
        let loaded = three_sea_subnautical(DESTROYER, None);
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, SUB, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn rejects_destroyer_noncombat_through_hostile_cruiser() {
        let mut rng = TestCombatRng::new();
        const CRUISER: u16 = 1;
        let loaded = LoadedRuleset::from_parts(
            "surface-no-subnautical",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_DESTROYER.clone(), UNIT_CRUISER.clone()],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B"), Territory::sea("Sea C")],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, 0u16, 1)), (1u16, wire_stack_new(BLUE, CRUISER, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("surface-no-subnautical ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    fn two_sea_canal(controller_owner: Option<u16>) -> LoadedRuleset {
        let builder =
            crate::test_support::RulesetBuilder::new("canal").alliances(alliances_axis_allies()).powers(powers_red_blue()).sea("West Sea").sea("East Sea");
        let builder = match controller_owner {
            Some(owner) => builder.land("Bank", 1, owner),
            None => builder.land_neutral("Bank", 1),
        };
        builder
            .edges([(0, 1), (0, 2), (1, 2)])
            .unit(&crate::test_support::UNIT_DESTROYER)
            .stack(0, wire_stack_new(RED, 0u16, 1))
            .canal("Test Canal", (0, 1), [2])
            .expect_build("canal")
    }

    #[test]
    fn allows_sea_through_friendly_canal() {
        let mut rng = TestCombatRng::new();
        let loaded = two_sea_canal(Some(RED));
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(1))[0].count, 1);
    }

    #[test]
    fn rejects_sea_through_enemy_canal() {
        let mut rng = TestCombatRng::new();
        let loaded = two_sea_canal(Some(BLUE));
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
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
        let mut rng = TestCombatRng::new();
        let loaded = two_sea_canal(None);
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::MovementError(MovementError::CanalClosed { .. })));
    }

    #[test]
    fn rejects_sea_when_one_of_two_controllers_is_hostile() {
        let mut rng = TestCombatRng::new();
        let loaded = crate::test_support::RulesetBuilder::new("suez")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .sea("West Sea")
            .sea("East Sea")
            .land("Egypt", 1, RED)
            .land("Jordan", 1, BLUE)
            .edges([(0, 1), (0, 2), (1, 2), (0, 3), (1, 3)])
            .unit(&crate::test_support::UNIT_DESTROYER)
            .stack(0, wire_stack_new(RED, 0u16, 1))
            .canal("Suez", (0, 1), [2, 3])
            .expect_build("suez");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::MovementError(MovementError::CanalClosed { blocker, .. }) if blocker == TerritoryId::new(3)));
    }

    #[test]
    fn allows_air_over_closed_canal() {
        let mut rng = TestCombatRng::new();
        let loaded = crate::test_support::RulesetBuilder::new("air-canal")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .sea("West Sea")
            .sea("East Sea")
            .land("Bank", 1, BLUE)
            .land("Home", 1, RED)
            .edges([(0, 1), (0, 2), (1, 2), (0, 3), (1, 3)])
            .unit(&crate::test_support::UNIT_FIGHTER)
            .stack(3, wire_stack_aircraft(RED, 0u16, 1, 4))
            .canal("Test Canal", (0, 1), [2])
            .expect_build("air-canal");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([3u16, 0u16, 1u16, 3u16], wire_stack_aircraft(RED, 0u16, 1, 4))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.board.stacks_in(TerritoryId::new(3))[0].count, 1);
    }

    #[test]
    fn sea_canal_uses_turn_start_control_not_current() {
        let mut rng = TestCombatRng::new();
        use crate::domain::catalog::PowerId;

        let loaded = two_sea_canal(Some(BLUE));
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        let bank = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(2)));
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        state.control.insert(bank, red);

        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::MovementError(MovementError::CanalClosed { .. })));
    }

    #[test]
    fn turkish_straits_block_sea_units_and_allow_air() {
        use std::collections::BTreeMap;

        const GERMANY: u16 = 1;
        const FIGHTER: u16 = 4;
        const DESTROYER: u16 = 7;
        const BATTLESHIP: u16 = 10;
        const SEA_ZONE_15: u16 = 14;
        const SEA_ZONE_16: u16 = 15;
        const ITALY: u16 = 109;
        const TURKEY: u16 = 147;
        const UKRAINE: u16 = 148;

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/aa_1942.json");
        let choices = BTreeMap::from([("turkish_straits".to_string(), "on".to_string())]);
        let loaded = LoadedRuleset::from_json_path_with_choices(&path, &choices).expect("load turkish straits");
        loaded.validate().expect("turkish straits ruleset should validate");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut rng = TestCombatRng::new();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        let germany = PowerDef::expect_from_wire(catalogs, &PowerId::new(GERMANY));
        state.current_power = germany;
        state.phase = TurnPhase::NoncombatMove;

        let into_black_sea = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([SEA_ZONE_15, SEA_ZONE_16], wire_stack_new(GERMANY, BATTLESHIP, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            into_black_sea,
            NextPhaseError::MovementError(MovementError::CanalClosed {
                canal: "Turkish Straits".to_string(),
                from: TerritoryId::new(SEA_ZONE_15),
                to: TerritoryId::new(SEA_ZONE_16),
                blocker: TerritoryId::new(TURKEY),
            })
        );

        let destroyer = UnitDef::expect_from_wire(catalogs, &UnitId::new(DESTROYER));
        let sea_zone_16 = TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(SEA_ZONE_16));
        state.board.stacks_mut().merge(sea_zone_16, UnitStack::new(germany, destroyer, 1)).unwrap();

        let out_of_black_sea = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([SEA_ZONE_16, SEA_ZONE_15], wire_stack_new(GERMANY, DESTROYER, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            out_of_black_sea,
            NextPhaseError::MovementError(MovementError::CanalClosed {
                canal: "Turkish Straits".to_string(),
                from: TerritoryId::new(SEA_ZONE_16),
                to: TerritoryId::new(SEA_ZONE_15),
                blocker: TerritoryId::new(TURKEY),
            })
        );

        state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new(
                    [UKRAINE, SEA_ZONE_16, SEA_ZONE_15, ITALY],
                    wire_stack_aircraft(GERMANY, FIGHTER, 1, 4),
                )]),
                &mut rng,
            )
            .unwrap();
        let landed = state
            .board
            .stacks_in(TerritoryId::new(ITALY))
            .iter()
            .find(|stack| stack.power.id == PowerId::new(GERMANY) && stack.unit.id == UnitId::new(FIGHTER))
            .expect("fighter crossed the straits");
        assert_eq!(landed.count, 1);
        assert_eq!(landed.abilities.fuel, Some(1));

        let mut return_state = GameState::from_loaded(catalogs, &ruleset);
        return_state.current_power = germany;
        return_state.phase = TurnPhase::NoncombatMove;
        let italy = TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(ITALY));
        let fighter = UnitDef::expect_from_wire(catalogs, &UnitId::new(FIGHTER));
        return_state.board.stacks_mut().merge(italy, UnitStack::new(germany, fighter, 1)).unwrap();
        return_state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new(
                    [ITALY, SEA_ZONE_15, SEA_ZONE_16, UKRAINE],
                    wire_stack_aircraft(GERMANY, FIGHTER, 1, 4),
                )]),
                &mut rng,
            )
            .unwrap();
        let returned = return_state
            .board
            .stacks_in(TerritoryId::new(UKRAINE))
            .iter()
            .filter(|stack| stack.power.id == PowerId::new(GERMANY) && stack.unit.id == UnitId::new(FIGHTER))
            .map(|stack| stack.count)
            .sum::<u16>();
        assert_eq!(returned, 2);
    }
}

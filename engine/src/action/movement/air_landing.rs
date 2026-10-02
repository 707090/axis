use std::collections::BTreeMap;

use super::MovementError;
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, TerritoryDef, TerritoryId, UnitDef};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardPlacements, UnitMove, UnitMoves, UnitStack, UnitStacks, cargo_remaining_capacity_for_unit};
use crate::domain::state::GameState;
use crate::domain::territory_status;
use crate::domain::turn_history::TurnHistory;

/// Remaining aircraft cargo capacity at each sea zone, keyed by territory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccLandingCapacity {
    by_territory: BTreeMap<TerritoryId, u16>,
}

impl AccLandingCapacity {
    pub fn capacity_at(&self, territory: TerritoryId) -> u16 {
        self.by_territory.get(&territory).copied().unwrap_or(0)
    }

    pub fn covers(&self, territory: TerritoryId, count: u16) -> bool {
        self.capacity_at(territory) >= count
    }

    pub fn iter(&self) -> impl Iterator<Item = (TerritoryId, u16)> + '_ {
        self.by_territory.iter().map(|(&territory, &capacity)| (territory, capacity))
    }
}

pub fn is_ally_land_landing_zone(
    control: &BTreeMap<TerritoryDef<'_>, PowerDef<'_>>,
    turn_history: &TurnHistory<'_>,
    power: PowerDef<'_>,
    territory: TerritoryDef<'_>,
) -> bool {
    territory.kind == TerritoryKind::Land
        && territory_status::owner(control, territory.id).is_some_and(|owner| owner.alliance == power.alliance)
        && turn_history.alliance_controlled_land_at_turn_start(territory, power)
}

/// Friendly carrier present in a sea zone with cargo capacity for `unit`.
pub fn is_acc_landing_zone(board: &BoardPlacements<'_>, power: PowerDef<'_>, unit: UnitDef<'_>, territory: TerritoryDef<'_>, count: u16) -> bool {
    if territory.kind != TerritoryKind::Sea {
        return false;
    }
    board.stacks_in(territory.id).iter().any(|stack| carrier_accepts_aircraft(stack, power, unit, count))
}

/// Combat planning: sea zones that could host allied carrier capacity for `unit` by end of noncombat.
///
/// Applies carrier assault moves on a scratch board so partial stack splits are respected, then:
/// moved carriers cover only their post-combat sea zone; unmoved carriers cover sea zones within
/// movement range. Double-dipping is allowed and capacities sum.
pub fn compute_potential_acc_landing_capacity(
    state: &GameState<'_>,
    board: &BoardTopology<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
    combat_assault_orders: &UnitMoves<'_>,
) -> AccLandingCapacity {
    let mut scratch = state.clone();
    let carrier_moves: Vec<_> = combat_assault_orders.moves.iter().filter(|unit_move| unit_move.stack.unit.cargo_profile().is_some()).cloned().collect();
    if !carrier_moves.is_empty() {
        let moves = UnitMoves::new(carrier_moves);
        if super::apply_relocation_scratch(&mut scratch, board, &moves, TurnPhase::CombatMove).is_err() {
            return AccLandingCapacity::default();
        }
    }

    let mut by_territory = BTreeMap::new();
    for (at, stacks) in scratch.board.stacks().iter() {
        if at.kind != TerritoryKind::Sea {
            continue;
        }
        for stack in stacks.iter() {
            let capacity = carrier_remaining_capacity_for_unit(stack, power, unit);
            if capacity == 0 {
                continue;
            }
            let covered = if stack.moved {
                vec![at.id]
            } else {
                board
                    .territories_within(at.id, stack.unit.stats.movement)
                    .filter_map(|(territory, _)| (territory.kind == TerritoryKind::Sea).then_some(territory.id))
                    .collect()
            };
            for territory_id in covered {
                let entry = by_territory.entry(territory_id).or_insert(0u16);
                *entry = entry.saturating_add(capacity);
            }
        }
    }
    AccLandingCapacity { by_territory }
}

/// Noncombat: sea zones with allied carrier capacity for `unit` after applying carrier moves on scratch.
pub fn compute_actual_acc_landing_capacity(
    state: &GameState<'_>,
    board: &BoardTopology<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
    noncombat_orders: &UnitMoves<'_>,
) -> AccLandingCapacity {
    let mut scratch = state.clone();
    let carrier_moves: Vec<_> = noncombat_orders.moves.iter().filter(|unit_move| unit_move.stack.unit.cargo_profile().is_some()).cloned().collect();
    if !carrier_moves.is_empty() {
        let moves = UnitMoves::new(carrier_moves);
        if super::apply_relocation_scratch(&mut scratch, board, &moves, TurnPhase::NoncombatMove).is_err() {
            return AccLandingCapacity::default();
        }
    }

    let mut by_territory = BTreeMap::new();
    for (territory, stacks) in scratch.board.stacks().iter() {
        if territory.kind != TerritoryKind::Sea {
            continue;
        }
        for stack in stacks.iter() {
            let capacity = carrier_remaining_capacity_for_unit(stack, power, unit);
            if capacity > 0 {
                let entry = by_territory.entry(territory.id).or_insert(0u16);
                *entry = entry.saturating_add(capacity);
            }
        }
    }
    AccLandingCapacity { by_territory }
}

/// Noncombat: destination is a valid ACC landing when capacity covers the aircraft stack.
pub fn is_actual_acc_landing_zone(
    state: &GameState<'_>,
    board: &BoardTopology<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
    territory: TerritoryDef<'_>,
    count: u16,
    noncombat_orders: &UnitMoves<'_>,
) -> bool {
    territory.kind == TerritoryKind::Sea && compute_actual_acc_landing_capacity(state, board, power, unit, noncombat_orders).covers(territory.id, count)
}

fn carrier_remaining_capacity_for_unit(stack: &UnitStack<'_>, power: PowerDef<'_>, unit: UnitDef<'_>) -> u16 {
    if stack.power.alliance != power.alliance {
        return 0;
    }
    let Some(profile) = stack.unit.cargo_profile() else {
        return 0;
    };
    let cargo = stack.abilities.cargo.as_ref().map_or_else(UnitStacks::new, |cargo| cargo.clone());
    cargo_remaining_capacity_for_unit(profile, &cargo, unit.id)
}

fn carrier_accepts_aircraft(stack: &UnitStack<'_>, power: PowerDef<'_>, unit: UnitDef<'_>, count: u16) -> bool {
    carrier_remaining_capacity_for_unit(stack, power, unit) >= count
}

fn is_combat_landing_zone(state: &GameState<'_>, power: PowerDef<'_>, territory: TerritoryDef<'_>, count: u16, potential_acc: &AccLandingCapacity) -> bool {
    is_ally_land_landing_zone(&state.control, &state.turn_history, power, territory)
        || (territory.kind == TerritoryKind::Sea && potential_acc.covers(territory.id, count))
}

fn combat_landing_reachable_from(
    state: &GameState<'_>,
    board: &BoardTopology<'_>,
    power: PowerDef<'_>,
    origin: TerritoryDef<'_>,
    remaining: u16,
    count: u16,
    potential_acc: &AccLandingCapacity,
) -> bool {
    if is_combat_landing_zone(state, power, origin, count, potential_acc) {
        return true;
    }
    if remaining == 0 {
        return false;
    }

    for (territory, _distance) in board.territories_within(origin.id, remaining) {
        if territory.id == origin.id {
            continue;
        }
        if is_combat_landing_zone(state, power, territory, count, potential_acc) {
            return true;
        }
    }
    false
}

pub fn check_air_combat_landing_reachable(
    state: &GameState<'_>,
    board: &BoardTopology<'_>,
    combat_assault_orders: &UnitMoves<'_>,
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    let fuel = unit_move.stack.abilities.fuel.expect("air combat landing check requires fuel");
    let hops = unit_move.hops();
    let remaining = fuel - hops;
    if !unit_move.traveled() {
        return Err(MovementError::InvalidPath);
    }
    let dest = unit_move.destination();
    let power = unit_move.stack.power;
    let unit = unit_move.stack.unit;
    let count = unit_move.stack.count;

    let potential_acc = compute_potential_acc_landing_capacity(state, board, power, unit, combat_assault_orders);
    if combat_landing_reachable_from(state, board, power, dest, remaining, count, &potential_acc) {
        Ok(())
    } else {
        Err(MovementError::NoLandingReachable {
            unit: unit.id,
            destination: dest.id,
            remaining,
        })
    }
}

fn is_noncombat_landing_zone(
    power: PowerDef<'_>,
    dest: TerritoryDef<'_>,
    control: &BTreeMap<TerritoryDef<'_>, PowerDef<'_>>,
    turn_history: &TurnHistory<'_>,
    actual_acc: &AccLandingCapacity,
    count: u16,
) -> bool {
    is_ally_land_landing_zone(control, turn_history, power, dest) || (dest.kind == TerritoryKind::Sea && actual_acc.covers(dest.id, count))
}

fn noncombat_landing_reachable_from(
    state: &GameState<'_>,
    board: &BoardTopology<'_>,
    power: PowerDef<'_>,
    origin: TerritoryDef<'_>,
    remaining: u16,
    count: u16,
    actual_acc: &AccLandingCapacity,
) -> bool {
    if is_noncombat_landing_zone(power, origin, &state.control, &state.turn_history, actual_acc, count) {
        return true;
    }
    if remaining == 0 {
        return false;
    }
    for (territory, _distance) in board.territories_within(origin.id, remaining) {
        if territory.id == origin.id {
            continue;
        }
        if is_noncombat_landing_zone(power, territory, &state.control, &state.turn_history, actual_acc, count) {
            return true;
        }
    }
    false
}

pub fn check_air_noncombat_destination(
    state: &GameState<'_>,
    board: &BoardTopology<'_>,
    noncombat_orders: &UnitMoves<'_>,
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    if !unit_move.traveled() {
        return Err(MovementError::InvalidPath);
    }
    let fuel = unit_move.stack.abilities.fuel.expect("air noncombat landing check requires fuel");
    let hops = unit_move.hops();
    let remaining = fuel - hops;
    let dest = unit_move.destination();
    let power = unit_move.stack.power;
    let unit = unit_move.stack.unit;
    let count = unit_move.stack.count;

    let actual_acc = compute_actual_acc_landing_capacity(state, board, power, unit, noncombat_orders);
    if is_noncombat_landing_zone(power, dest, &state.control, &state.turn_history, &actual_acc, count) {
        Ok(())
    } else if noncombat_landing_reachable_from(state, board, power, dest, remaining, count, &actual_acc) {
        Err(MovementError::NeedsLanding {
            unit: unit.id,
            destination: dest.id,
            remaining,
        })
    } else {
        Err(MovementError::NoLandingReachable {
            unit: unit.id,
            destination: dest.id,
            remaining,
        })
    }
}

/// Reject when any of the active power's on-map aircraft is not on a legal landing.
///
/// After noncombat commit and carrier stow, every remaining aircraft must sit on ally land that
/// was alliance-controlled at turn start. Sea leftovers (failed stow) and enemy or newly captured
/// land all fail. Stowed carrier cargo is not on the map — [`super::air_carrier::stow_aircraft_on_carriers`]
/// runs immediately before this audit.
pub fn check_active_power_aircraft_landed(state: &GameState<'_>) -> Result<(), MovementError> {
    let power = state.current_power();

    for (territory, stacks) in state.board.stacks().iter() {
        for stack in stacks.iter() {
            if stack.spends_fuel() && stack.power.id == power.id && !is_ally_land_landing_zone(&state.control, &state.turn_history, power, *territory) {
                return Err(MovementError::AirNotLanded {
                    unit: stack.unit.id,
                    territory: territory.id,
                });
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::domain::api::openapi_gen::GameConfigOptionalRules;
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::*;
    use crate::action::{MovementError, NextPhaseError};
    use crate::domain::api::convert::test::{combat_move, empty_combat_move, empty_mobilization, noncombat_move, purchase_orders};
    use crate::domain::api::convert::test::{empty_purchases, wire_move_new, wire_stack_aircraft, wire_stack_new};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::test::*;
    use crate::domain::catalog::{CatalogResolved, PowerId, TerritoryId, UnitId};
    use crate::domain::phase::TurnPhase;
    use crate::domain::ruleset::test::{acc_range_landing_config, air_fuel_config, air_sea_landing_config};
    use crate::domain::stack::test::red_fighter_fuel;
    use crate::domain::stack::{MoveAction, UnitMove, UnitMoves};
    use crate::domain::state::GameState;
    use crate::random::test::TestCombatRng;

    #[test]
    fn combat_aircraft_move_spends_fuel() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([EASTLAND, NARROW_SEA, WESTLAND], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(red_fighter_fuel(&state, WESTLAND), Some(2));
        let fighter =
            state.board.stacks_in(TerritoryId::new(WESTLAND)).iter().find(|s| s.unit.id == UnitId::new(FIGHTER)).expect("fighter at assault destination");
        assert!(!fighter.moved);
    }

    #[test]
    fn rejects_aircraft_move_when_fuel_less_than_hops() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([EASTLAND, NARROW_SEA, WESTLAND], wire_stack_aircraft(RED, FIGHTER, 1, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InsufficientFuel {
                unit: UnitId::new(FIGHTER),
                need: 2,
                have: 1,
            })
        );
    }

    #[test]
    fn aircraft_fuel_refreshed_on_turn_start() {
        let mut rng = TestCombatRng::new();
        let game_config = air_fuel_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        const FIGHTER: u16 = 0;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_orders(empty_purchases()),
                &mut rng,
            )
            .unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap();
        assert_eq!(red_fighter_fuel(&state, HOME_B), Some(3));

        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_mobilization(), &mut rng).unwrap();

        assert_eq!(state.current_power().id, PowerId::new(RED));
        assert_eq!(red_fighter_fuel(&state, HOME_B), Some(4));
    }

    #[test]
    fn acc_landing_allowed_with_hostile_surface_warship_present() {
        const AIR_FIGHTER: u16 = 0;
        let game_config = air_sea_landing_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let power = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(AIR_FIGHTER)));
        let channel = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(1)));

        assert!(is_acc_landing_zone(&state.board, power, fighter, channel, 1));
    }

    #[test]
    fn potential_acc_landing_capacity_includes_unmoved_carrier_sea_range() {
        const AIR_FIGHTER: u16 = 0;
        const SEA_C: u16 = 2;
        let game_config = acc_range_landing_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let power = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(AIR_FIGHTER)));

        let capacity = compute_potential_acc_landing_capacity(&state, &ruleset.board, power, fighter, &UnitMoves::new(vec![]));
        assert!(capacity.covers(TerritoryId::new(SEA_C), 1));
        assert_eq!(capacity.capacity_at(TerritoryId::new(SEA_C)), 2);
    }

    #[test]
    fn potential_acc_landing_capacity_combat_moved_carrier_destination_only() {
        const AIR_FIGHTER: u16 = 0;
        const SEA_A: u16 = 0;
        const SEA_B: u16 = 1;
        const SEA_C: u16 = 2;
        let game_config = acc_range_landing_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let power = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(AIR_FIGHTER)));
        let carrier_stack = state.board.stacks_in(TerritoryId::new(SEA_A))[0].clone();
        let sea_a = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(SEA_A)));
        let sea_b = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(SEA_B)));
        let carrier_move = UnitMove::new(sea_a, vec![MoveAction::Travel(sea_b)], carrier_stack, Default::default()).expect("carrier move");
        let orders = UnitMoves::new(vec![carrier_move]);

        let capacity = compute_potential_acc_landing_capacity(&state, &ruleset.board, power, fighter, &orders);
        assert!(capacity.covers(TerritoryId::new(SEA_B), 1));
        assert!(!capacity.covers(TerritoryId::new(SEA_C), 1));
    }

    #[test]
    fn potential_acc_landing_capacity_partial_carrier_stack_move() {
        const AIR_FIGHTER: u16 = 0;
        const CARRIER: u16 = 1;
        const SEA_A: u16 = 0;
        const SEA_B: u16 = 1;
        const SEA_C: u16 = 2;
        let game_config = GameConfigBuilder::new("acc-partial-carrier-move")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units(vec![UNIT_FIGHTER.clone(), carrier_for_fighter(AIR_FIGHTER)])
            .catalog_territories(vec![Territory::sea(), Territory::sea(), Territory::sea()])
            .edges([(SEA_A, SEA_B), (SEA_B, SEA_C)])
            .stacks([(SEA_A, wire_stack_new(RED, CARRIER, 2))])
            .expect_build("acc-partial-carrier-move ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let power = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(AIR_FIGHTER)));
        let mut moving = state.board.stacks_in(TerritoryId::new(SEA_A))[0].clone();
        moving.count = 1;
        let sea_a = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(SEA_A)));
        let sea_b = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(SEA_B)));
        let carrier_move = UnitMove::new(sea_a, vec![MoveAction::Travel(sea_b)], moving, Default::default()).expect("carrier move");
        let orders = UnitMoves::new(vec![carrier_move]);

        let capacity = compute_potential_acc_landing_capacity(&state, &ruleset.board, power, fighter, &orders);
        assert!(capacity.covers(TerritoryId::new(SEA_B), 1));
        assert!(capacity.covers(TerritoryId::new(SEA_C), 1));
    }

    #[test]
    fn actual_acc_landing_from_incoming_noncombat_carrier_move() {
        const AIR_FIGHTER: u16 = 0;
        const SEA_A: u16 = 0;
        const SEA_B: u16 = 1;
        let game_config = acc_range_landing_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let power = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(AIR_FIGHTER)));
        let carrier_stack = state.board.stacks_in(TerritoryId::new(SEA_A))[0].clone();
        let sea_a = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(SEA_A)));
        let sea_b = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(SEA_B)));
        let carrier_move = UnitMove::new(sea_a, vec![MoveAction::Travel(sea_b)], carrier_stack, Default::default()).expect("carrier move");
        let orders = UnitMoves::new(vec![carrier_move]);

        assert!(!is_acc_landing_zone(&state.board, power, fighter, sea_b, 1));
        assert!(is_actual_acc_landing_zone(&state, &ruleset.board, power, fighter, sea_b, 1, &orders));
    }

    #[test]
    fn actual_acc_landing_from_present_carrier() {
        const AIR_FIGHTER: u16 = 0;
        const SEA_A: u16 = 0;
        let game_config = acc_range_landing_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let power = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(AIR_FIGHTER)));
        let sea_a = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(SEA_A)));

        assert!(is_actual_acc_landing_zone(
            &state,
            &ruleset.board,
            power,
            fighter,
            sea_a,
            1,
            &UnitMoves::new(vec![]),
        ));
    }
}

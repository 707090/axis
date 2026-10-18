use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{Power, PowerId, TerritoryId};
use crate::domain::combat::BattleSide;
use crate::domain::rules::Rules;
use crate::domain::stack::UnitPred;
use crate::domain::stack::{BoardPlacements, UnitStack, UnitStacks};
use crate::domain::stack::{cargo_accepts_unit, cargo_has_capacity_for_unit, cargo_remaining_capacity_for_unit};

const DEFENDER_COMBAT_TAKEOFF_FUEL: u16 = 1;

fn is_aircraft(rules: &Rules, stack: &UnitStack) -> bool {
    stack.unit.resolve(&rules).domain == UnitDomain::Air
}

/// Move matching aircraft out of carrier cargo; return launched stacks.
fn extract_aircraft_from_cargo(
    rules: &Rules,
    cargo: &mut UnitStacks,
    should_launch: impl Fn(&UnitStack) -> bool,
    mut transform: impl FnMut(&Rules, UnitStack) -> UnitStack,
) -> UnitStacks {
    let mut launched = UnitStacks::new();
    let mut kept = UnitStacks::new();
    for stack in cargo.iter().cloned() {
        if is_aircraft(rules, &stack) && should_launch(&stack) {
            launched.merge(transform(rules, stack));
        } else {
            kept.merge(stack);
        }
    }
    *cargo = kept;
    launched
}

fn launch_from_territory_carriers(
    rules: &Rules,
    stacks: &mut UnitStacks,
    carrier_filter: impl Fn(&UnitStack) -> bool,
    aircraft_filter: impl Fn(&UnitStack) -> bool,
    mut transform: impl FnMut(&Rules, UnitStack) -> UnitStack,
) -> UnitStacks {
    let mut launched = UnitStacks::new();
    for carrier in stacks.iter_mut() {
        if !carrier_filter(carrier) {
            continue;
        }
        let Ok(cargo) = carrier.cargo_mut(rules) else {
            continue;
        };
        let extracted = extract_aircraft_from_cargo(rules, cargo, &aircraft_filter, &mut transform);
        for stack in extracted.iter().cloned() {
            launched.merge(stack);
        }
    }
    launched
}

/// At combat-move phase start: active power aircraft leave allied carrier cargo for the sea zone.
pub fn launch_active_power_aircraft_from_carriers(rules: &Rules, board: &mut BoardPlacements, power: Power) {
    let territories: Vec<TerritoryId> = board.stacks().keys().map(|t| t.id).collect();
    for territory_id in territories {
        let Some(stacks) = board.stacks_mut().get_mut(&territory_id) else {
            continue;
        };
        let launched = launch_from_territory_carriers(
            rules,
            stacks,
            |carrier| carrier.power.resolve(&rules).alliance == power.alliance,
            |aircraft| aircraft.power == power.id,
            |_, aircraft| aircraft,
        );
        for stack in launched.iter().cloned() {
            stacks.merge(stack);
        }
    }
}

/// When a battle begins: defender aircraft on carriers in the battle zone take off with 1 fuel.
pub fn launch_defender_aircraft_from_carriers(rules: &Rules, board: &mut BoardPlacements, attacker: PowerId, territory: TerritoryId) {
    let Some(stacks) = board.stacks_mut().get_mut(&territory) else {
        return;
    };
    let launched = launch_from_territory_carriers(
        rules,
        stacks,
        |carrier| BattleSide::defending(attacker).matches(rules, carrier),
        |aircraft| BattleSide::defending(attacker).matches(rules, aircraft),
        |rules, mut aircraft| {
            if let Ok(fuel) = aircraft.fuel_mut(rules) {
                *fuel = DEFENDER_COMBAT_TAKEOFF_FUEL;
            }
            aircraft
        },
    );
    for stack in launched.iter().cloned() {
        stacks.merge(stack);
    }
}

/// Whether a carrier may accept aircraft under movement (allied) or mobilization (own power).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CarrierStowPolicy {
    /// Same alliance as the aircraft (combat / noncombat / stranded landing).
    Allied,
    /// Same power as the aircraft (Mobilize New Units only).
    OwnPower,
}

fn carrier_remaining(rules: &Rules, carrier: &UnitStack, aircraft: &UnitStack, policy: CarrierStowPolicy) -> u16 {
    let eligible = match policy {
        CarrierStowPolicy::Allied => carrier.power.resolve(&rules).alliance == aircraft.power.resolve(&rules).alliance,
        CarrierStowPolicy::OwnPower => carrier.power == aircraft.power,
    };
    if !eligible {
        return 0;
    }
    let Some(profile) = carrier.unit.resolve(&rules).cargo_profile() else {
        return 0;
    };
    if !cargo_accepts_unit(profile, aircraft.unit) {
        return 0;
    }
    let cargo = carrier.cargo(rules).map_or_else(|_| UnitStacks::new(), Clone::clone);
    cargo_remaining_capacity_for_unit(profile, &cargo, aircraft.unit)
}

fn try_stow_on_carrier(rules: &Rules, stacks: &mut UnitStacks, aircraft: &UnitStack, policy: CarrierStowPolicy) -> bool {
    for carrier in stacks.iter_mut() {
        if carrier_remaining(rules, carrier, aircraft, policy) < aircraft.count {
            continue;
        }
        let Ok((profile, cargo)) = carrier.cargo_mut_with_profile(rules) else {
            continue;
        };
        if !cargo_has_capacity_for_unit(profile, cargo, aircraft.unit, aircraft.count) {
            continue;
        }
        cargo.merge(aircraft.clone());
        return true;
    }
    false
}

/// Split count>1 cargo-profile stacks into one single-hull entry each.
///
/// Capacity checks (`carrier_remaining`, `cargo_has_capacity_for_unit`) only ever look at one
/// stack's hold, so a merged `count: N` carrier entry would have its capacity read as a single
/// hull's instead of N hulls'. Cargo on these stacks is always empty going in -- a cargo-bearing
/// stack can't merge to `count>1` while carrying anything (see `UnitStack::add`) -- so splitting
/// is just fan-out, nothing to redistribute.
fn split_stacked_cargo_units(rules: &Rules, stacks: &mut UnitStacks) {
    let old = std::mem::take(stacks);
    let mut expanded = UnitStacks::new();
    for mut stack in old {
        if !stack.has_cargo_ability(rules) || stack.count <= 1 {
            expanded.push(stack);
            continue;
        }
        debug_assert!(
            stack.cargo(rules).is_ok_and(|cargo| cargo.is_empty()),
            "cargo-bearing stack reached count>1 while carrying cargo"
        );
        while stack.count > 1 {
            let hull = stack.split(1).expect("count > 1, so splitting a single hull off always succeeds");
            expanded.push(hull);
        }
        expanded.push(stack);
    }
    *stacks = expanded;
}

/// Stow as many of `aircraft` as will fit on carriers in `stacks` under `policy`.
///
/// Returns leftover aircraft that could not be stowed.
pub(crate) fn stow_aircraft_stack(rules: &Rules, stacks: &mut UnitStacks, mut aircraft: UnitStack, policy: CarrierStowPolicy) -> Option<UnitStack> {
    if aircraft.count == 0 {
        return None;
    }
    // Every caller needs this: split first so capacity is read per hull, not pooled across a
    // merged carrier group.
    split_stacked_cargo_units(rules, stacks);
    loop {
        let Some(room) = stacks.iter().map(|carrier| carrier_remaining(rules, carrier, &aircraft, policy)).max() else {
            return Some(aircraft);
        };
        let n = room.min(aircraft.count);
        if n == 0 {
            return Some(aircraft);
        }
        let mut piece = aircraft.clone();
        piece.count = n;
        if !try_stow_on_carrier(rules, stacks, &piece, policy) {
            return Some(aircraft);
        }
        aircraft.count -= n;
        if aircraft.count == 0 {
            return None;
        }
    }
}

/// After noncombat move: active power aircraft in sea zones stow on friendly carriers when possible.
pub fn stow_aircraft_on_carriers(rules: &Rules, board: &mut BoardPlacements, power: PowerId) {
    stow_aircraft_on_carriers_for(rules, board, power);
}

/// Stow aircraft belonging to `power` onto friendly carriers in the same sea zone.
pub fn stow_aircraft_on_carriers_for(rules: &Rules, board: &mut BoardPlacements, power: PowerId) {
    let territories: Vec<TerritoryId> = board.stacks().keys().map(|t| t.id).collect();
    for territory_id in territories {
        let Some(stacks) = board.stacks_mut().get_mut(&territory_id) else {
            continue;
        };
        let mut index = 0;
        while index < stacks.len() {
            let stack = &stacks[index];
            if !is_aircraft(rules, stack) || stack.power != power {
                index += 1;
                continue;
            }
            let aircraft = stacks.remove(index);
            if let Some(leftover) = stow_aircraft_stack(rules, stacks, aircraft, CarrierStowPolicy::Allied) {
                stacks.push(leftover);
                index += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::rules::test::GameConfigBuilder;

    use crate::domain::api::convert::test::{empty_combat_move, empty_noncombat_move, purchase_orders, resolve_combat_kind};
    use crate::domain::api::convert::test::{empty_purchases, unit_stacks_single, wire_stack_aircraft, wire_stack_carrier, wire_stack_new};
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
    use crate::domain::catalog::TerritoryId;
    use crate::domain::catalog::test::*;
    use crate::domain::combat::BattleKind;
    use crate::domain::phase::TurnPhase;
    use crate::domain::rules::test::carrier_sea_setup_with_fighter_in_cargo;
    use crate::domain::stack::test::{air_fuel_in_carrier_cargo, air_fuel_on_map};
    use crate::domain::state::GameState;
    use crate::random::test::TestGameRng;

    #[test]
    fn active_power_aircraft_take_off_at_combat_move_start() {
        let mut rng = TestGameRng::new();
        let game_config = carrier_sea_setup_with_fighter_in_cargo(4);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);

        assert_eq!(air_fuel_in_carrier_cargo(&state, 1), Some(4));
        assert_eq!(air_fuel_on_map(&state, 1), None);

        state.play_wire(&rules, &purchase_orders(empty_purchases()), &mut rng).unwrap();

        assert_eq!(state.phase, TurnPhase::CombatMove);
        assert_eq!(air_fuel_in_carrier_cargo(&state, 1), None);
        assert_eq!(air_fuel_on_map(&state, 1), Some(4));
    }

    #[test]
    fn defender_aircraft_take_off_at_combat_start_with_one_fuel() {
        let mut rng = TestGameRng::new();
        const CHANNEL: u16 = 0;
        const SUB: u16 = 0;
        const AIR_FIGHTER: u16 = 1;
        const CARRIER: u16 = 2;
        let game_config = GameConfigBuilder::new("defender-carrier-fighter")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![
                Unit::new(
                    UnitDomain::Sea,
                    CombatStats::new(2, 1, 2, 6),
                    HitConstraint::Any,
                    [UnitAbility::named(UnitAbilityTag::Submersible), UnitAbility::named(UnitAbilityTag::Passive)],
                ),
                UNIT_FIGHTER.clone(),
                carrier_for_fighter(AIR_FIGHTER),
            ])
            .catalog_territories(vec![Territory::sea()])
            .stacks([
                (CHANNEL, wire_stack_new(RED, SUB, 1)),
                (
                    CHANNEL,
                    wire_stack_carrier(BLUE, CARRIER, unit_stacks_single(wire_stack_aircraft(BLUE, AIR_FIGHTER, 1, 4))),
                ),
            ])
            .expect_build("defender-carrier-fighter ruleset");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);

        state.play_wire(&rules, &purchase_orders(empty_purchases()), &mut rng).unwrap();
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        assert_eq!(air_fuel_in_carrier_cargo(&state, CHANNEL), Some(4));

        state.play_wire(&rules, &resolve_combat_kind(TerritoryId::new(CHANNEL), BattleKind::Regular), &mut rng).unwrap();

        assert_eq!(air_fuel_in_carrier_cargo(&state, CHANNEL), None);
        assert_eq!(air_fuel_on_map(&state, CHANNEL), Some(1));
    }

    #[test]
    fn stows_aircraft_on_carriers_after_noncombat_move() {
        let mut rng = TestGameRng::new();
        let game_config = carrier_sea_setup_with_fighter_in_cargo(4);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);

        state.play_wire(&rules, &purchase_orders(empty_purchases()), &mut rng).unwrap();
        assert_eq!(air_fuel_on_map(&state, 1), Some(4));

        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&rules, &empty_noncombat_move(), &mut rng).unwrap();

        assert_eq!(air_fuel_on_map(&state, 1), None);
        assert_eq!(air_fuel_in_carrier_cargo(&state, 1), Some(4));
    }

    #[test]
    fn restows_fighters_after_noncombat_move_across_two_merged_carrier_hulls() {
        const AIR_FIGHTER: u16 = 0;
        const CARRIER: u16 = 1;
        let mut rng = TestGameRng::new();
        let game_config = GameConfigBuilder::new("restow-multi-hull-carrier")
            .alliances(alliances_axis())
            .powers(powers_red())
            .land(2, RED)
            .sea()
            .edge(HOME_A, 1)
            .unit(&UNIT_FIGHTER)
            .unit(carrier_for_fighter(AIR_FIGHTER))
            .stacks([
                (1u16, wire_stack_aircraft(RED, AIR_FIGHTER, 3, 4)),
                (
                    1u16,
                    crate::domain::api::openapi_gen::UnitStack {
                        count: 2,
                        ..wire_stack_carrier(RED, CARRIER, Vec::new())
                    },
                ),
            ])
            .expect_build("restow-multi-hull-carrier ruleset");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);

        state.play_wire(&rules, &purchase_orders(empty_purchases()), &mut rng).unwrap();
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.play_wire(&rules, &empty_noncombat_move(), &mut rng).unwrap();

        assert_eq!(air_fuel_on_map(&state, 1), None, "all three fighters should have found a carrier slot");
        let stowed: u16 = state
            .board
            .stacks_in(TerritoryId::new(1))
            .iter()
            .filter_map(|stack| stack.cargo(&rules).ok())
            .flat_map(|cargo| cargo.iter())
            .map(|stack| stack.count)
            .sum();
        assert_eq!(stowed, 3, "three fighters should fit across two carrier hulls (2 slots each)");
    }
}

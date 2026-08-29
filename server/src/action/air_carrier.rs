use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::cargo::{cargo_accepts_unit, cargo_has_capacity_for_unit, cargo_profile};
use crate::domain::catalog::TerritoryId;
use crate::domain::combat::BattleSide;
use crate::domain::stack::{UnitStack, UnitStacks};
use crate::domain::state::GameState;

const DEFENDER_COMBAT_TAKEOFF_FUEL: u16 = 1;

fn is_aircraft(stack: &UnitStack<'_>) -> bool {
    stack.unit.domain == UnitDomain::Air
}

/// Move matching aircraft out of carrier cargo; return launched stacks.
fn extract_aircraft_from_cargo<'a>(
    cargo: &mut UnitStacks<'a>,
    should_launch: impl Fn(&UnitStack<'a>) -> bool,
    mut transform: impl FnMut(UnitStack<'a>) -> UnitStack<'a>,
) -> UnitStacks<'a> {
    let mut launched = UnitStacks::new();
    let mut kept = UnitStacks::new();
    for stack in cargo.iter().cloned() {
        if is_aircraft(&stack) && should_launch(&stack) {
            launched.merge(transform(stack));
        } else {
            kept.merge(stack);
        }
    }
    *cargo = kept;
    launched
}

fn launch_from_territory_carriers<'a>(
    stacks: &mut UnitStacks<'a>,
    carrier_filter: impl Fn(&UnitStack<'a>) -> bool,
    aircraft_filter: impl Fn(&UnitStack<'a>) -> bool,
    mut transform: impl FnMut(UnitStack<'a>) -> UnitStack<'a>,
) -> UnitStacks<'a> {
    let mut launched = UnitStacks::new();
    for carrier in stacks.iter_mut() {
        if !carrier_filter(carrier) {
            continue;
        }
        let Some(cargo) = carrier.abilities.cargo.as_mut() else {
            continue;
        };
        let extracted = extract_aircraft_from_cargo(cargo, &aircraft_filter, &mut transform);
        for stack in extracted.iter().cloned() {
            launched.merge(stack);
        }
    }
    launched
}

/// At combat-move phase start: active power aircraft leave allied carrier cargo for the sea zone.
pub fn launch_active_power_aircraft_from_carriers(state: &mut GameState<'_>) {
    let power = state.current_power();
    let territories: Vec<TerritoryId> = state.stacks.keys().map(|t| t.id).collect();
    for territory_id in territories {
        let Some(stacks) = state.stacks.get_mut(&territory_id) else {
            continue;
        };
        let launched = launch_from_territory_carriers(
            stacks,
            |carrier| carrier.power.alliance == power.alliance,
            |aircraft| aircraft.power.id == power.id,
            |aircraft| aircraft,
        );
        for stack in launched.iter().cloned() {
            stacks.merge(stack);
        }
    }
}

/// When a battle begins: defender aircraft on carriers in the battle zone take off with 1 fuel.
pub fn launch_defender_aircraft_from_carriers(state: &mut GameState<'_>, territory: TerritoryId) {
    let attacker = state.current_power();
    let Some(stacks) = state.stacks.get_mut(&territory) else {
        return;
    };
    let launched = launch_from_territory_carriers(
        stacks,
        |carrier| BattleSide::Defender.includes(carrier, attacker),
        |aircraft| BattleSide::Defender.includes(aircraft, attacker),
        |mut aircraft| {
            aircraft.abilities.fuel = Some(DEFENDER_COMBAT_TAKEOFF_FUEL);
            aircraft
        },
    );
    for stack in launched.iter().cloned() {
        stacks.merge(stack);
    }
}

fn try_stow_on_carrier<'a>(stacks: &mut UnitStacks<'a>, aircraft: &UnitStack<'a>) -> bool {
    for carrier in stacks.iter_mut() {
        if carrier.power.alliance != aircraft.power.alliance {
            continue;
        }
        let Some(profile) = cargo_profile(carrier.unit.abilities) else {
            continue;
        };
        if !cargo_accepts_unit(profile, aircraft.unit.id) {
            continue;
        }
        let Some(cargo) = carrier.abilities.cargo.as_mut() else {
            continue;
        };
        if !cargo_has_capacity_for_unit(profile, cargo, aircraft.unit.id, aircraft.count) {
            continue;
        }
        cargo.merge(aircraft.clone());
        return true;
    }
    false
}

/// After noncombat move: active power aircraft in sea zones stow on friendly carriers when possible.
pub fn stow_aircraft_on_carriers(state: &mut GameState<'_>) {
    let power = state.current_power();
    let territories: Vec<TerritoryId> = state.stacks.keys().map(|t| t.id).collect();
    for territory_id in territories {
        let Some(stacks) = state.stacks.get_mut(&territory_id) else {
            continue;
        };
        let mut index = 0;
        while index < stacks.len() {
            let stack = &stacks[index];
            if !is_aircraft(stack) || stack.power.id != power.id {
                index += 1;
                continue;
            }
            let aircraft = stacks.remove(index);
            if try_stow_on_carrier(stacks, &aircraft) {
                continue;
            }
            stacks.push(aircraft);
            index += 1;
        }
    }
}

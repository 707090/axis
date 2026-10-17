use super::{MovementError, NeedsContinuation};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{Power, PowerId, Territory, TerritoryId};
use crate::domain::phase::TurnPhase;
use crate::domain::rules::Board;
use crate::domain::rules::Rules;
use crate::domain::stack::{BoardLayer, BoardPlacements, MoveAction, UnitMove, UnitStack, UnitStackSlice, carrier_can_accept_cargoes};
use crate::domain::state::GameState;
use crate::domain::{UnitStacks, territory_status};
use std::collections::BTreeMap;

/// Ally guest Load XOR Unload on a same-alliance carrier (1942 2e p.19 / p.30).
///
/// Caller must already know the moving stack is not the active power (`validate_stack_ownership`).
pub fn validate_carrier_control(rules: &Rules, current: Power, unit_move: &UnitMove) -> Result<(), MovementError> {
    let carrier = &unit_move.stack;
    debug_assert_ne!(carrier.power, current.id);

    let has_load = unit_move.path().iter().any(|step| matches!(step, MoveAction::Load { .. }));
    let has_unload = unit_move.path().iter().any(|step| matches!(step, MoveAction::Unload(_)));
    if !has_load && !has_unload {
        return Err(MovementError::ForeignStack { unit: carrier.unit });
    }
    if carrier.power.resolve(&rules).alliance != current.alliance {
        return Err(MovementError::ForeignCarrier);
    }
    if unit_move.traveled() {
        return Err(MovementError::NotCarrierOwner);
    }
    // Guest cargo boards on the owner's turn and offloads on a later turn — not both at once.
    if has_load && has_unload {
        return Err(MovementError::AllyCarrierSameTurnLoadUnload);
    }
    Ok(())
}

pub fn is_amphbious_hostile_unload_move(
    control: &BTreeMap<TerritoryId, PowerId>,
    placements: &BoardPlacements,
    current: Power,
    unit_move: &UnitMove,
    rules: &Rules,
) -> bool {
    unit_move.path().iter().any(|step| {
        matches!(step, MoveAction::Unload(territory) if territory_status::is_territory_hostile(control, placements, *territory.resolve(&rules), current, rules))
    })
}

/// During combat move, load/unload steps are only valid on an amphibious assault path
/// (one that includes an unload to hostile land).
pub fn validate_in_combat_any_loads_or_unloads_must_result_in_attack(
    control: &BTreeMap<TerritoryId, PowerId>,
    placements: &BoardPlacements,
    current: Power,
    path: &[MoveAction],
    rules: &Rules,
) -> Result<(), MovementError> {
    if !path.iter().any(|step| matches!(step, MoveAction::Load { .. } | MoveAction::Unload(_))) {
        return Ok(());
    }
    path.iter()
        .filter_map(|step| match step {
            MoveAction::Unload(territory) => Some(*territory),
            _ => None,
        })
        .any(|territory| territory_status::is_territory_hostile(control, placements, *territory.resolve(&rules), current, rules))
        .then_some(())
        .ok_or(MovementError::NeedsContinuation(NeedsContinuation::HostileUnload))
}

pub fn apply_load_step(
    rules: &Rules,
    board: &mut BoardPlacements,
    carrier: &mut UnitStack,
    land_from: TerritoryId,
    cargo: &UnitStack,
) -> Result<(), MovementError> {
    board.take_stack(rules, land_from, cargo)?;
    let carrier_unit = carrier.unit;
    let hold = carrier.cargo_mut(rules).ok_or(MovementError::NonCarrierUnit { unit: carrier_unit })?;
    hold.merge(cargo.clone());
    Ok(())
}

/// Strip `current`'s cargo out of `carrier`'s hold and place it into `into_layer` at `land_to`.
///
/// Combat Move never calls this at commit time (see `commit_unit_move`): cargo stays aboard its
/// carrier there, and only comes ashore once the land's invading sea battles resolve
/// (`materialize_amphibious_unloads_for_land`, which calls this with `BoardLayer::Beaches`) — so a
/// transport sunk in one of those sea battles takes its cargo down with it, matching "cargo is
/// destroyed if the transport is destroyed" (1942 2e p.13). Noncombat Move unloads immediately,
/// calling this straight from commit with `BoardLayer::Default`: it never participates in a sea
/// battle, so there's nothing to defer.
pub fn apply_unload_step(
    rules: &Rules,
    board: &mut BoardPlacements,
    current: PowerId,
    carrier: &mut UnitStack,
    land_to: Territory,
    into_layer: BoardLayer,
) -> Result<(), MovementError> {
    let hold = carrier.cargo_mut(rules).ok_or(MovementError::EmptyCargo)?;
    if hold.is_empty() {
        return Err(MovementError::EmptyCargo);
    }
    let unload_stacks = hold.filter_units(rules, current).collect_stacks();
    if unload_stacks.is_empty() {
        return Err(MovementError::ForeignCargo);
    }
    let ally_stacks = hold.filter_units(rules, !current).collect_stacks();
    *hold = ally_stacks;
    for stack in unload_stacks.iter() {
        board.add_stack_to_layer(rules, into_layer, land_to, stack.clone().with_moved(rules, true))?;
    }
    Ok(())
}

/// Whether `candidate` is the carrier `tail_stack` names (same power/unit — *not* cargo: board
/// consolidation may have merged this carrier's hold with a sibling tail move's, growing it past
/// what any single recorded snapshot shows; and *not* `moved`, since opening a battle at the
/// carrier's sea zone flips that flag on every participating stack there well after this snapshot
/// was recorded) and still carries at least the cargo `tail_stack` recorded. The cargo check is
/// what disambiguates two same-type carriers at the same sea bound for different lands with
/// different cargo (an inf+arty transport vs. a 2-inf transport, say) — only the one actually
/// holding the recorded composition can be the real match.
fn carrier_still_holds_recorded_cargo(rules: &Rules, candidate: &UnitStack, tail_stack: &UnitStack) -> bool {
    if candidate.power != tail_stack.power || candidate.unit != tail_stack.unit {
        return false;
    }
    let Some(recorded) = tail_stack.cargo(rules) else { return true };
    let Some(aboard) = candidate.cargo(rules) else { return recorded.is_empty() };
    recorded
        .iter()
        .all(|item| aboard.iter().any(|stack| stack.power == item.power && stack.unit == item.unit && stack.moved == item.moved && stack.count >= item.count))
}

/// Move cargo announced as unloading into `land` this turn (see `TurnHistory::combat_unloads`)
/// from its carrier's hold onto the Beaches layer. Called once `land`'s amphibious assault has no
/// more contested invading sea zones left, so this runs exactly when the land step is about to
/// open — whether that's immediately (no sea combat was ever needed) or after the last invading
/// sea battle concludes.
///
/// Each recorded tail move names the exact carrier identity and cargo it unloaded, so the carrier
/// to take cargo from is found by that identity (see [`carrier_still_holds_recorded_cargo`]) —
/// never "whatever matching cargo happens to still be in the sea" — and only the *recorded* cargo
/// is pulled from its hold, never the whole thing: the carrier found may have absorbed a sibling
/// tail move's cargo too (board consolidation merges carriers with identical holds, e.g. two
/// transports each carrying the same composition for two different lands), so taking everything in
/// its hold would steal units meant for that other land. A carrier sunk in one of the invading sea
/// battles simply won't be found any more, so its cargo never materializes — it was destroyed with
/// the transport.
///
/// Idempotent by construction: a redundant call finds nothing left to take (the tail moves for a
/// land already materialized no longer match anything on the board).
pub fn materialize_amphibious_unloads_for_land(state: &mut GameState, land: Territory) -> Result<(), MovementError> {
    let rules = state.rules.clone();
    let current = state.current_power;
    let tails: Vec<UnitMove> = state
        .turn_history
        .combat_unloads
        .moves
        .iter()
        .filter(|mv| matches!(mv.path().first(), Some(MoveAction::Unload(unload_land)) if *unload_land == land.id))
        .cloned()
        .collect();
    for tail in tails {
        let Some(mut carrier) = state.board.stacks_in(tail.origin).iter().find(|s| carrier_still_holds_recorded_cargo(&rules, s, &tail.stack)).cloned() else {
            continue; // the carrier was sunk fighting one of the invading sea battles -- its cargo goes down with it
        };
        state.board.take_stack(&rules, tail.origin, &carrier)?;

        let mut to_unload = UnitStacks::new();
        if let Some(recorded) = tail.stack.cargo(&rules) {
            if let Some(hold) = carrier.cargo_mut(&rules) {
                for item in recorded.filter_units(&rules, current) {
                    if let Ok(taken) = hold.take(item) {
                        to_unload.merge(taken);
                    }
                }
            }
        }
        if !to_unload.is_empty() {
            let mut unloading = carrier.clone();
            if let Some(hold) = unloading.cargo_mut(&rules) {
                *hold = to_unload;
            }
            apply_unload_step(&rules, &mut state.board, current, &mut unloading, land, BoardLayer::Beaches)?;
        }
        let sea_territory = *tail.origin.resolve(&rules);
        state.board.add_stack(&rules, sea_territory, carrier)?;
    }
    state.board.consolidate_stacks(&rules);
    Ok(())
}

/// Materialize every land whose amphibious assault has no contested invading sea left right now
/// — called once right after Combat Move commits, so a land invaded only by seas that were never
/// contested (or already clear) becomes visible as a pending battle immediately, rather than
/// waiting on a sea battle that was never going to happen. `attempt_resolve_combat`'s own
/// materialize call (same condition) covers every later transition, as each contested sea
/// resolves; this is purely for the zero-contested-seas-at-all case that call can never reach,
/// since nothing would ever open a battle to trigger it.
pub fn materialize_ready_amphibious_assaults(state: &mut GameState) -> Result<(), MovementError> {
    let lands: std::collections::BTreeSet<TerritoryId> = state
        .turn_history
        .combat_unloads
        .moves
        .iter()
        .filter_map(|mv| match mv.path().first() {
            Some(MoveAction::Unload(land)) => Some(*land),
            _ => None,
        })
        .collect();
    for land in lands {
        if state.next_contested_invading_sea(land).is_none() {
            let land_territory = *land.resolve(&state.rules);
            materialize_amphibious_unloads_for_land(state, land_territory)?;
        }
    }
    Ok(())
}

/// Reserved for edition-specific load constraints.
pub fn validate_load_context() {}

/// Adjacent land territories where `carrier` at `at` can load at least one cargo unit.
pub fn legal_load_destinations(state: &GameState, at: TerritoryId, carrier: &UnitStack) -> Vec<TerritoryId> {
    let board = &state.rules.board;
    let phase = state.phase;
    if !matches!(phase, TurnPhase::CombatMove | TurnPhase::NoncombatMove) {
        return Vec::new();
    }
    if !carrier.unit.resolve(&state.rules).has_ability(UnitAbilityTag::MoveLoading) || carrier.unit.resolve(&state.rules).cargo_profile().is_none() {
        return Vec::new();
    }
    if !board.has_territory(at) {
        return Vec::new();
    }
    let at_def = *board.expect_territory(at);
    let mut lands = Vec::new();
    for &land in board.neighbors(at) {
        let land_def = *board.expect_territory(land);
        if land_def.kind != TerritoryKind::Land {
            continue;
        }
        let has_loadable = state.board.stacks_in(land).iter().any(|stack| {
            let mut probe = stack.clone();
            probe.count = 1;
            validate_load_step(
                &state.control,
                &state.board,
                state.current_power(),
                board,
                at_def,
                carrier,
                land_def,
                &probe,
                phase,
                &state.rules,
            )
            .is_ok()
        });
        if has_loadable {
            lands.push(land);
        }
    }
    lands
}

/// Adjacent land territories where `carrier` at `at` can unload in `phase`.
pub fn legal_unload_destinations(state: &GameState, at: TerritoryId, carrier: &UnitStack) -> Vec<TerritoryId> {
    let board = &state.rules.board;
    let phase = state.phase;
    if !matches!(phase, TurnPhase::CombatMove | TurnPhase::NoncombatMove) {
        return Vec::new();
    }
    if !carrier.unit.resolve(&state.rules).has_ability(UnitAbilityTag::MoveLoading) || carrier.unit.resolve(&state.rules).cargo_profile().is_none() {
        return Vec::new();
    }
    if !board.has_territory(at) {
        return Vec::new();
    }
    let at_def = *board.expect_territory(at);
    let mut lands = Vec::new();
    for &land in board.neighbors(at) {
        let land_def = *board.expect_territory(land);
        if validate_unload_step(
            &state.control,
            &state.board,
            state.current_power(),
            board,
            at_def,
            carrier,
            land_def,
            phase,
            &state.rules,
        )
        .is_ok()
        {
            lands.push(land);
        }
    }
    lands
}

/// Land stacks that can embark onto `carrier` at `at` from `land`, with `count` set to the
/// maximum loadable amount of that identity alone (given current hold).
pub fn legal_load_cargo(state: &GameState, at: TerritoryId, land: TerritoryId, carrier: &UnitStack) -> Vec<UnitStack> {
    use crate::domain::stack::cargo_remaining_capacity_for_unit;

    let board = &state.rules.board;
    let phase = state.phase;
    if !matches!(phase, TurnPhase::CombatMove | TurnPhase::NoncombatMove) {
        return Vec::new();
    }
    let Some(profile) = carrier.unit.resolve(&state.rules).cargo_profile() else {
        return Vec::new();
    };
    let Some(hold) = carrier.cargo(&state.rules) else {
        return Vec::new();
    };
    if !board.has_territory(at) || !board.has_territory(land) {
        return Vec::new();
    }
    let at_def = *board.expect_territory(at);
    let land_def = *board.expect_territory(land);

    let mut out = Vec::new();
    for stack in state.board.stacks_in(land) {
        let capacity = cargo_remaining_capacity_for_unit(profile, hold, stack.unit);
        let max = stack.count.min(capacity);
        if max == 0 {
            continue;
        }
        let mut probe = stack.clone();
        probe.count = max;
        if validate_load_step(
            &state.control,
            &state.board,
            state.current_power(),
            board,
            at_def,
            carrier,
            land_def,
            &probe,
            phase,
            &state.rules,
        )
        .is_ok()
        {
            out.push(probe);
        }
    }
    out
}

pub fn validate_only_one_unload_per_path(unit_move: &UnitMove) -> Result<(), MovementError> {
    let unload_count = unit_move.path().iter().filter(|step| matches!(step, MoveAction::Unload(_))).count();
    if unload_count > 1 {
        return Err(MovementError::MultipleUnloadSteps);
    }
    Ok(())
}

pub fn validate_unloads_only_as_final_step(unit_move: &UnitMove) -> Result<(), MovementError> {
    let mut unload_index = None;
    for (i, step) in unit_move.path().iter().enumerate() {
        if matches!(step, MoveAction::Unload(_)) {
            if unload_index.is_some() {
                return Err(MovementError::MultipleUnloadSteps);
            }
            unload_index = Some(i);
        }
    }
    if let Some(i) = unload_index {
        if i + 1 != unit_move.path().len() {
            return Err(MovementError::UnloadNotLast);
        }
    }
    Ok(())
}

pub fn validate_load_step(
    control: &BTreeMap<TerritoryId, PowerId>,
    placements: &BoardPlacements,
    current: Power,
    topology: &Board,
    at: Territory,
    carrier: &UnitStack,
    land_from: Territory,
    cargo: &UnitStack,
    phase: TurnPhase,
    rules: &Rules,
) -> Result<(), MovementError> {
    if !carrier.unit.resolve(&rules).has_ability(UnitAbilityTag::MoveLoading) {
        return Err(MovementError::NoMoveLoading { unit: carrier.unit });
    }
    if carrier.unit.resolve(&rules).cargo_profile().is_none() {
        return Err(MovementError::NonCarrierUnit { unit: carrier.unit });
    }
    if land_from.kind != TerritoryKind::Land {
        return Err(MovementError::NotLandTerritory { territory: land_from.id });
    }
    if !topology.is_adjacent(at.id, land_from.id) {
        return Err(MovementError::LandNotAdjacent { at: at.id, land: land_from.id });
    }
    if !territory_status::is_territory_friendly(control, placements, at, current, rules) {
        return Err(MovementError::LoadInNonFriendlySea { territory: at.id });
    }
    if carrier.power.resolve(&rules).alliance != current.alliance {
        return Err(MovementError::ForeignCarrier);
    }
    if cargo.power != current.id {
        return Err(MovementError::ForeignCargo);
    }
    if cargo.moved {
        return Err(MovementError::UnitAlreadyMoved { unit: cargo.unit });
    }
    // Units with NoCombatMovement may ride only if loaded on a prior turn — no Combat Move load.
    if phase == TurnPhase::CombatMove && cargo.unit.resolve(&rules).has_ability(UnitAbilityTag::NoCombatMovement) {
        return Err(MovementError::NoCombatMovement { unit: cargo.unit });
    }
    let mut cargo_origin_stacks = UnitStacks::from_vec(placements.stacks_in(land_from.id).to_vec());
    if cargo_origin_stacks.take(cargo).is_err() {
        return Err(MovementError::CargoNotPresent {
            territory: land_from.id,
            unit: cargo.unit,
        });
    }
    if !carrier_can_accept_cargoes(rules, carrier, &[cargo.clone()]) {
        return Err(MovementError::InvalidCargoComposition);
    }
    Ok(())
}

pub fn validate_unload_step(
    control: &BTreeMap<TerritoryId, PowerId>,
    placements: &BoardPlacements,
    current: Power,
    topology: &Board,
    at: Territory,
    carrier: &UnitStack,
    land_to: Territory,
    phase: TurnPhase,
    rules: &Rules,
) -> Result<(), MovementError> {
    if !carrier.unit.resolve(&rules).has_ability(UnitAbilityTag::MoveLoading) {
        return Err(MovementError::NoMoveLoading { unit: carrier.unit });
    }
    if carrier.unit.resolve(&rules).cargo_profile().is_none() {
        return Err(MovementError::NonCarrierUnit { unit: carrier.unit });
    }
    if land_to.kind != TerritoryKind::Land {
        return Err(MovementError::NotLandTerritory { territory: land_to.id });
    }
    if !topology.is_adjacent(at.id, land_to.id) {
        return Err(MovementError::LandNotAdjacent { at: at.id, land: land_to.id });
    }
    if carrier.power.resolve(&rules).alliance != current.alliance {
        return Err(MovementError::ForeignCarrier);
    }
    let cargo = carrier.cargo(rules).ok_or(MovementError::EmptyCargo)?;
    if !cargo.filter_units(rules, current.id).has_any() {
        return Err(MovementError::ForeignCargo);
    }
    // Full unload only: NoCombatMovement cargo blocks Combat Move unload (prior-turn carry).
    if phase == TurnPhase::CombatMove
        && let Some(blocked) = cargo.iter().find(|stack| stack.power == current.id && stack.unit.resolve(&rules).has_ability(UnitAbilityTag::NoCombatMovement))
    {
        return Err(MovementError::NoCombatMovement { unit: blocked.unit });
    }
    match phase {
        TurnPhase::CombatMove => territory_status::is_territory_hostile(control, placements, land_to, current, rules)
            .then_some(())
            .ok_or(MovementError::UnloadToNonHostileInCombat { territory: land_to.id }),
        TurnPhase::NoncombatMove => territory_status::is_territory_friendly(control, placements, land_to, current, rules)
            .then_some(())
            .ok_or(MovementError::UnloadToNonFriendlyInNoncombat { territory: land_to.id }),
        _ => Err(MovementError::InvalidLoadPhase),
    }
}

/// Validate a unit move path cargo load/unload segments. Travel segments are validated separately, and travel destination is validated separately.
pub(super) fn validate_unit_move_cargo_path(state: &GameState, unit_move: &UnitMove) -> Result<(), MovementError> {
    let board = &state.rules.board;
    validate_only_one_unload_per_path(unit_move)?;
    validate_unloads_only_as_final_step(unit_move)?;
    if state.phase == TurnPhase::CombatMove {
        validate_in_combat_any_loads_or_unloads_must_result_in_attack(&state.control, &state.board, state.current_power(), unit_move.path(), &state.rules)?;
    }
    let mut cargo_though_trip = unit_move.stack.cargo(&state.rules).map_or_else(UnitStacks::new, |cargo| cargo.clone());
    let mut carrier_through_trip = unit_move.stack.clone();
    let mut current_territory = unit_move.origin;
    for move_action in unit_move.path() {
        match move_action {
            MoveAction::Travel(territory) => {
                current_territory = *territory;
            }
            MoveAction::Load { territory, cargo } => {
                validate_load_step(
                    &state.control,
                    &state.board,
                    state.current_power(),
                    board,
                    *current_territory.resolve(&state.rules),
                    &carrier_through_trip,
                    *territory.resolve(&state.rules),
                    cargo,
                    state.phase,
                    &state.rules,
                )?;
                cargo_though_trip.merge(cargo.clone());
                if let Some(hold) = carrier_through_trip.cargo_mut(&state.rules) {
                    *hold = cargo_though_trip.clone();
                }
            }
            MoveAction::Unload(territory) => {
                validate_unload_step(
                    &state.control,
                    &state.board,
                    state.current_power(),
                    board,
                    *current_territory.resolve(&state.rules),
                    &carrier_through_trip,
                    *territory.resolve(&state.rules),
                    state.phase,
                    &state.rules,
                )?;
                let hold = carrier_through_trip.cargo_mut(&state.rules).ok_or(MovementError::NonCarrierUnit { unit: unit_move.stack.unit })?;
                let unloading_stacks = hold.filter_units(&state.rules, state.current_power().id).collect_stacks();
                if unloading_stacks.is_empty() {
                    return Err(MovementError::ForeignCargo);
                }
                cargo_though_trip = hold.filter_units(&state.rules, !state.current_power().id).collect_stacks();
                if let Some(hold) = carrier_through_trip.cargo_mut(&state.rules) {
                    *hold = cargo_though_trip.clone();
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {

    use super::{legal_load_cargo, legal_unload_destinations};
    use crate::action::{MovementError, NextPhaseError};
    use crate::domain::api::convert::test::{
        combat_move, empty_combat_move, noncombat_move, unit_stacks_from_wire, unit_stacks_single, wire_load, wire_move_new, wire_move_with_actions,
        wire_stack_carrier, wire_stack_new, wire_unload,
    };
    use crate::domain::api::openapi_gen::{
        CargoLayout, CargoSlot, CombatStats, HitConstraint, Territory as ApiTerritory, Unit, UnitAbility, UnitAbilityTag, UnitDomain, UnitFilter,
        UnitFilterInclude,
    };
    use crate::domain::catalog::CatalogResolved;
    use crate::domain::catalog::test::{
        BLUE, RED, UNIT_AAA, UNIT_DESTROYER, UNIT_INFANTRY, alliances_axis, alliances_axis_allies, powers_red, powers_red_blue,
    };
    use crate::domain::catalog::{TerritoryId, UnitId};
    use crate::domain::phase::TurnPhase;
    use crate::domain::rules::test::GameConfigBuilder;
    use crate::domain::stack::UnitStack;
    use crate::domain::state::GameState;
    use crate::random::test::TestGameRng;

    const SHORE: u16 = 0;
    const SEA: u16 = 1;
    const BEACH: u16 = 2;
    const INF: u16 = 0;
    const AAA: u16 = 1;
    const TRANSPORT: u16 = 2;
    const DESTROYER: u16 = 3;

    /// 1942-shaped hold: one infantry-only slot + one infantry/AAA slot.
    fn transport_1942_inf_aaa() -> Unit {
        Unit::new(
            UnitDomain::Sea,
            CombatStats::new(0, 0, 2, 7),
            HitConstraint::Any,
            [
                UnitAbility::named(UnitAbilityTag::LastCasualty),
                UnitAbility::named(UnitAbilityTag::MoveLoading),
                UnitAbility::named(UnitAbilityTag::Passive),
                UnitAbility::cargo([CargoLayout {
                    slots: vec![
                        CargoSlot {
                            min: 0,
                            max: 1,
                            filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INF] }),
                        },
                        CargoSlot {
                            min: 0,
                            max: 1,
                            filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INF, AAA] }),
                        },
                    ],
                }]),
            ],
        )
    }

    /// Shore (RED) — sea — beach (BLUE), with optional starting stacks.
    fn amph_config(stacks: impl IntoIterator<Item = (u16, crate::domain::api::openapi_gen::UnitStack)>) -> crate::domain::api::openapi_gen::GameConfig {
        GameConfigBuilder::new("aaa-cargo-amph")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY, &UNIT_AAA, &transport_1942_inf_aaa(), &UNIT_DESTROYER])
            .catalog_territories(vec![ApiTerritory::land(1, RED), ApiTerritory::sea(), ApiTerritory::land(1, BLUE)])
            .edges([(SHORE, SEA), (SEA, BEACH)])
            .stacks(stacks)
            .expect_build("aaa-cargo-amph")
    }

    #[test]
    fn rejects_unload_when_not_last_path_step() {
        let mut rng = TestGameRng::new();
        let game_config = amph_config([
            (SHORE, wire_stack_new(RED, INF, 2)),
            (SEA, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (BEACH, wire_stack_new(BLUE, INF, 1)),
        ]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_with_actions(
                    SEA,
                    [
                        wire_load(SHORE, wire_stack_new(RED, INF, 1)),
                        wire_unload(BEACH),
                        wire_load(SHORE, wire_stack_new(RED, INF, 1)),
                    ],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                )]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::UnloadNotLast));
    }

    #[test]
    fn rejects_multiple_unload_steps() {
        let mut rng = TestGameRng::new();
        let game_config = amph_config([
            (SEA, wire_stack_carrier(RED, TRANSPORT, unit_stacks_single(wire_stack_new(RED, INF, 1)))),
            (BEACH, wire_stack_new(BLUE, INF, 1)),
        ]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_with_actions(
                    SEA,
                    [wire_unload(SHORE), wire_unload(BEACH)],
                    wire_stack_carrier(RED, TRANSPORT, unit_stacks_single(wire_stack_new(RED, INF, 1))),
                )]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::MultipleUnloadSteps));
    }

    #[test]
    fn rejects_combat_move_load_of_aaa() {
        let mut rng = TestGameRng::new();
        let game_config = amph_config([
            (SHORE, wire_stack_new(RED, AAA, 1)),
            (SEA, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (BEACH, wire_stack_new(BLUE, INF, 1)),
        ]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_with_actions(
                    SEA,
                    [wire_load(SHORE, wire_stack_new(RED, AAA, 1)), wire_unload(BEACH)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                )]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::NoCombatMovement { unit: UnitId::new(AAA) }));
    }

    #[test]
    fn rejects_combat_move_unload_with_aaa_only_cargo() {
        let mut rng = TestGameRng::new();
        let game_config = amph_config([
            (SEA, wire_stack_carrier(RED, TRANSPORT, unit_stacks_single(wire_stack_new(RED, AAA, 1)))),
            (BEACH, wire_stack_new(BLUE, INF, 1)),
        ]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_with_actions(
                    SEA,
                    [wire_unload(BEACH)],
                    wire_stack_carrier(RED, TRANSPORT, unit_stacks_single(wire_stack_new(RED, AAA, 1))),
                )]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::NoCombatMovement { unit: UnitId::new(AAA) }));
    }

    #[test]
    fn rejects_combat_move_unload_with_aaa_and_infantry_cargo() {
        let mut rng = TestGameRng::new();
        let cargo = unit_stacks_from_wire([wire_stack_new(RED, INF, 1), wire_stack_new(RED, AAA, 1)]);
        let game_config = amph_config([(SEA, wire_stack_carrier(RED, TRANSPORT, cargo.clone())), (BEACH, wire_stack_new(BLUE, INF, 1))]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_with_actions(
                    SEA,
                    [wire_unload(BEACH)],
                    wire_stack_carrier(RED, TRANSPORT, cargo),
                )]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::NoCombatMovement { unit: UnitId::new(AAA) }));
    }

    #[test]
    fn allows_combat_travel_with_prior_loaded_aaa_into_contested_sea() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfigBuilder::new("aaa-cargo-contested-sea")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY, &UNIT_AAA, &transport_1942_inf_aaa(), &UNIT_DESTROYER])
            .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea()])
            .edges([(0u16, 1u16)])
            .stacks([
                (0u16, wire_stack_carrier(RED, TRANSPORT, unit_stacks_single(wire_stack_new(RED, AAA, 1)))),
                (1u16, wire_stack_new(BLUE, DESTROYER, 1)),
            ])
            .expect_build("aaa-cargo-contested-sea");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &rules,
                &combat_move(vec![wire_move_new(
                    [0u16, 1u16],
                    wire_stack_carrier(RED, TRANSPORT, unit_stacks_single(wire_stack_new(RED, AAA, 1))),
                )]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        let hold =
            state.board.stacks_in(TerritoryId::new(1)).iter().find(|s| s.unit.get() == TRANSPORT).and_then(|s| s.cargo(&rules)).expect("transport cargo");
        assert!(hold.iter().any(|s| s.unit.get() == AAA), "AAA stays aboard");
    }

    #[test]
    fn allows_noncombat_load_and_unload_of_aaa() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfigBuilder::new("aaa-ncm-load-unload")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_INFANTRY, &UNIT_AAA, &transport_1942_inf_aaa()])
            .catalog_territories(vec![ApiTerritory::land(1, RED), ApiTerritory::sea(), ApiTerritory::land(1, RED)])
            .edges([(SHORE, SEA), (SEA, BEACH)])
            .stacks([(SHORE, wire_stack_new(RED, AAA, 1)), (SEA, wire_stack_carrier(RED, TRANSPORT, Vec::new()))])
            .expect_build("aaa-ncm-load-unload");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &rules,
                &noncombat_move(vec![wire_move_with_actions(
                    SEA,
                    [wire_load(SHORE, wire_stack_new(RED, AAA, 1)), wire_unload(BEACH)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                )]),
                &mut rng,
            )
            .unwrap();

        assert!(
            state.board.stacks_in(TerritoryId::new(BEACH)).iter().any(|s| s.unit.get() == AAA),
            "AAA unloaded in noncombat"
        );
        assert!(
            state.board.stacks_in(TerritoryId::new(SHORE)).iter().all(|s| s.unit.get() != AAA),
            "AAA left the load shore"
        );
    }

    #[test]
    fn legal_load_cargo_excludes_aaa_in_combat_move() {
        let game_config = amph_config([
            (SHORE, wire_stack_new(RED, INF, 1)),
            (SHORE, wire_stack_new(RED, AAA, 1)),
            (SEA, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (BEACH, wire_stack_new(BLUE, INF, 1)),
        ]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        let carrier = UnitStack::from_wire(&rules, &wire_stack_carrier(RED, TRANSPORT, Vec::new())).expect("carrier");
        let cargo = legal_load_cargo(&state, TerritoryId::new(SEA), TerritoryId::new(SHORE), &carrier);
        assert!(cargo.iter().all(|s| s.unit.get() != AAA), "AAA omitted from combat load candidates: {cargo:?}");
        assert!(cargo.iter().any(|s| s.unit.get() == INF), "infantry still loadable");
    }

    #[test]
    fn legal_unload_destinations_empty_when_aaa_aboard_in_combat() {
        let game_config = amph_config([
            (SEA, wire_stack_carrier(RED, TRANSPORT, unit_stacks_single(wire_stack_new(RED, AAA, 1)))),
            (BEACH, wire_stack_new(BLUE, INF, 1)),
        ]);
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.phase = TurnPhase::CombatMove;
        let carrier = UnitStack::from_wire(&rules, &wire_stack_carrier(RED, TRANSPORT, unit_stacks_single(wire_stack_new(RED, AAA, 1)))).expect("carrier");
        let lands = legal_unload_destinations(&state, TerritoryId::new(SEA), &carrier);
        assert!(lands.is_empty(), "no combat unload lands with AAA aboard: {lands:?}");
    }
}

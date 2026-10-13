use super::air_landing::validate_air_combat_landing_reachable;
use super::combat_move::CombatMoveOrders;
use super::error::{MovementError, NeedsCompanion, NeedsContinuation};
use super::load::validate_unit_move_cargo_path;
use super::path::{is_valid_travel_destination, path_has_blitz_intermediate, travel_budget, validate_destination_passable, validate_unit_move_travel_path};
use super::strategic_bombing::{validate_no_lone_escorts_without_bomber, validate_strategic_bombing_destination};
use super::travel_search::legal_travel_destinations_with_budget;
use crate::action::movement::load::is_amphbious_hostile_unload_move;
use crate::domain::UnitMove;
use crate::domain::api::openapi_gen::{UnitAbilityTag, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{Catalogs, Power, PowerId, TerritoryId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BattleSide, BoardLayer, BoardPlacements, UnitMoveInBatch, UnitMoves, UnitStackSlice, UnitStacks};
use crate::domain::state::GameState;
use crate::domain::catalog::Resolve;

use std::collections::{BTreeMap, BTreeSet};

/// Determines whether a territory is contested by enemy units. Expects disengaged array to be valid (cannot disengage a territory with non-passive enemy units).
fn is_territory_contested(catalogs: &Catalogs, placements: &BoardPlacements, disengaged: &BTreeSet<TerritoryId>, territory: TerritoryId, power: Power) -> bool {
    placements.stacks_in(territory).filter_units(catalogs, BattleSide::defending(power)).has_any() && !disengaged.contains(&territory)
}

/// Validate a single combat-move order with its batch as sibling context (no error laundering).
///
/// Shared travel/cargo checks, then destination rules by [`BoardLayer`] (assault vs SBR).
pub(super) fn validate_combat_move(
    state: &GameState,
    board: &BoardTopology,
    ctx: UnitMoveInBatch<'_>,
    disengaged: &BTreeSet<TerritoryId>,
    escorts_allowed: bool,
) -> Result<(), MovementError> {
    let unit_move = ctx.selected();
    if unit_move.stack.unit.resolve(&state.catalogs).has_ability(UnitAbilityTag::NoCombatMovement) {
        return Err(MovementError::NoCombatMovement { unit: unit_move.stack.unit });
    }
    validate_unit_move_travel_path(state, board, unit_move, true)?;
    validate_unit_move_cargo_path(state, board, unit_move)?;
    validate_destination_passable(unit_move, &state.catalogs)?;
    if unit_move.stack.abilities(&state.catalogs).fuel().is_some() {
        validate_air_combat_landing_reachable(state, board, ctx.batch(), unit_move)?;
    }
    match unit_move.destination_layer {
        BoardLayer::Default => {
            validate_bombarding_ships_arriving_above_unloaded_land_units(&state.catalogs, &state.board, ctx, disengaged)?;
            validate_escort_for_move(state, ctx, disengaged)?;
            let amphibious_assault_from_sea =
                !unit_move.traveled() && is_amphbious_hostile_unload_move(&state.control, &state.board, state.current_power(), unit_move, &state.catalogs);
            let via_blitz = path_has_blitz_intermediate(state, unit_move);
            let valid_movement = amphibious_assault_from_sea
                || is_valid_travel_destination(
                    state,
                    unit_move.origin,
                    unit_move.destination(),
                    &unit_move.stack,
                    TurnPhase::CombatMove,
                    via_blitz,
                )
                || is_uncontested_bombard_travel(&state.catalogs, &state.board, unit_move, disengaged)
                || is_uncontested_amphibious_transport_travel(&state.control, &state.board, state.current_power(), unit_move, disengaged, &state.catalogs);
            if !valid_movement {
                return invalid_or_incomplete_combat_destination(state, board, ctx);
            }
        }
        BoardLayer::StructureAirspace => {
            validate_strategic_bombing_destination(state, unit_move, escorts_allowed)?;
            validate_no_lone_escorts_without_bomber(&state.catalogs, ctx, escorts_allowed)?;
        }
        layer => return Err(MovementError::InvalidDestinationLayer { layer }),
    }
    Ok(())
}

/// When the tip is not a legal combat-move end: Incomplete if a legal end is still reachable with
/// remaining hops, else [`MovementError::InvalidMovementDestination`].
fn invalid_or_incomplete_combat_destination(state: &GameState, board: &BoardTopology, ctx: UnitMoveInBatch<'_>) -> Result<(), MovementError> {
    let unit_move = ctx.selected();
    let tip = unit_move.destination();
    let remaining = travel_budget(&state.catalogs, &unit_move.stack).saturating_sub(unit_move.distance_travelled());
    let mut search_stack = unit_move.stack.clone();
    if let Some(fuel) = search_stack.abilities_mut(&state.catalogs).fuel_mut() {
        *fuel = remaining;
    }
    let other = UnitMoves::new(ctx.others().cloned().collect());
    if !legal_travel_destinations_with_budget(state, board, tip, &search_stack, TurnPhase::CombatMove, &other, remaining).is_empty() {
        return Err(MovementError::NeedsContinuation(NeedsContinuation::Incomplete(tip)));
    }
    Err(MovementError::InvalidMovementDestination(tip))
}

/// Combat Move exception: bombard-capable ships may Travel into an uncontested sea so they can
/// join an amphibious assault. Uncontested means empty of enemy units, or Passive-only defenders
/// listed in this Combat Move's `disengaged`. Engaged Passive-only seas are ordinary attackable
/// combat destinations and must not go through this exception (or its unload-cap arrival gate).
/// `legal_travel_destinations` is left unchanged — the client would otherwise highlight every
/// clear sea with no unload cap.
fn is_uncontested_bombard_travel(catalogs: &Catalogs, board: &BoardPlacements, unit_move: &UnitMove, disengaged: &BTreeSet<TerritoryId>) -> bool {
    unit_move.traveled()
        && unit_move.stack.unit.resolve(&catalogs).bombard_attack().is_some()
        && !is_territory_contested(
            catalogs,
            board,
            disengaged,
            unit_move.destination(),
            *unit_move.stack.power.resolve(&catalogs),
        )
}

/// Combat Move exception: a transport may Travel into an uncontested sea when the path includes an
/// amphibious unload onto hostile land (rulebook p.11 / p.13). Uncontested means empty of enemy
/// units, or Passive-only defenders listed in this Combat Move's `disengaged`. Engaged Passive-only
/// seas are ordinary attackable destinations. Mirrors bombard travel; does not open empty seas to
/// other sea units.
fn is_uncontested_amphibious_transport_travel(
    control: &BTreeMap<TerritoryId, PowerId>,
    board: &BoardPlacements,
    current: Power,
    unit_move: &UnitMove,
    disengaged: &BTreeSet<TerritoryId>,
    catalogs: &Catalogs,
) -> bool {
    let unit = unit_move.stack.unit.resolve(&catalogs);
    unit_move.traveled()
        && unit.has_ability(UnitAbilityTag::MoveLoading)
        && unit.cargo_profile().is_some()
        && !is_territory_contested(
            catalogs,
            board,
            disengaged,
            unit_move.destination(),
            *unit_move.stack.power.resolve(&catalogs),
        )
        && is_amphbious_hostile_unload_move(control, board, current, unit_move, catalogs)
}

fn unload_counts_by_sea_and_land(movement: &UnitMoves) -> BTreeMap<(TerritoryId, TerritoryId), u16> {
    movement.moves.iter().flat_map(|unit_move| unit_move.unloads_with_location().map(move |(sea, land)| ((sea, land), unit_move.stack.count))).fold(
        BTreeMap::new(),
        |mut counts, (key, n)| {
            let count = counts.entry(key).or_insert(0u16);
            *count = count.saturating_add(n);
            counts
        },
    )
}

/// If `unit_move` is an uncontested bombard arrival, fail when batch arrivals exceed unload cap.
fn validate_bombarding_ships_arriving_above_unloaded_land_units(
    catalogs: &Catalogs,
    board: &BoardPlacements,
    ctx: UnitMoveInBatch<'_>,
    disengaged: &BTreeSet<TerritoryId>,
) -> Result<(), MovementError> {
    let unit_move = ctx.selected();
    if !is_uncontested_bombard_travel(catalogs, board, unit_move, disengaged) {
        return Ok(());
    }
    let sea = unit_move.destination();
    let unload_counts = unload_counts_by_sea_and_land(ctx.batch());
    let cap = unload_counts.iter().filter(|((s, _), _)| *s == sea).map(|(_, count)| *count).fold(0u16, u16::saturating_add);
    let arriving = ctx
        .batch()
        .moves
        .iter()
        .filter(|m| is_uncontested_bombard_travel(catalogs, board, m, disengaged) && m.destination() == sea)
        .map(|m| m.stack.count)
        .fold(0u16, u16::saturating_add);
    if arriving > cap {
        return Err(MovementError::NeedsCompanion(NeedsCompanion::TransportUnloadForBombard { sea, arriving, cap }));
    }
    Ok(())
}

/// Amphib unload from a disengaged sea with ignored enemy subs needs a warship companion.
///
/// Uses live-board subs/disengage plus warships that end in the sea from `batch` destinations
/// or unmoved warships still present on the live board.
fn validate_escort_for_move(state: &GameState, ctx: UnitMoveInBatch<'_>, disengaged: &BTreeSet<TerritoryId>) -> Result<(), MovementError> {
    let unit_move = ctx.selected();
    if !is_amphbious_hostile_unload_move(&state.control, &state.board, state.acting_power(), unit_move, &state.catalogs) {
        return Ok(());
    }
    let attacker = state.current_power();
    let mut checked = BTreeSet::new();
    for (sea, _) in unit_move.unloads_with_location() {
        if !disengaged.contains(&sea) || !checked.insert(sea) {
            continue;
        }
        let stacks = state.board.stacks_in(sea);
        if !stacks.filter_units(&state.catalogs, BattleSide::defending(attacker) & UnitAbilityTag::Submersible).has_any() {
            continue;
        }
        let mut remaining = UnitStacks::from(stacks.to_vec());
        let take_ok = ctx.batch().moves.iter().filter(|m| m.origin == sea && m.destination() != sea).all(|m| remaining.take(&m.stack).is_ok());
        let staying = if take_ok {
            remaining
                .filter_units(&state.catalogs, BattleSide::attacking(attacker) & UnitDomain::Sea)
                .filter(|stack| !stack.unit.resolve(&state.catalogs).is_1942_transport())
                .map(|stack| stack.count)
                .fold(0u16, u16::saturating_add)
        } else {
            0
        };
        let arriving = ctx
            .batch()
            .moves
            .iter()
            .filter(|m| {
                let unit = m.stack.unit.resolve(&state.catalogs);
                m.destination() == sea && unit.domain == UnitDomain::Sea && !unit.is_1942_transport() && (m.origin != sea || m.traveled())
            })
            .map(|m| m.stack.count)
            .fold(0u16, u16::saturating_add);
        if staying.saturating_add(arriving) == 0 {
            return Err(MovementError::NeedsCompanion(NeedsCompanion::LoneTransportDisengagingSub { sea }));
        }
    }
    Ok(())
}

pub(super) fn validate_combat_move_orders(
    state: &GameState,
    board: &BoardTopology,
    orders: &CombatMoveOrders,
    escorts_allowed: bool,
) -> Result<(), MovementError> {
    for index in 0..orders.moves.moves.len() {
        validate_combat_move(state, board, orders.moves.select(index), &orders.disengaged_territories, escorts_allowed)?;
    }
    let mut scratch = state.clone();
    for unit_move in &orders.moves.moves {
        scratch.board.take_stack_for_move(&scratch.catalogs, unit_move.origin, &unit_move.stack)?;
    }
    // Dry-run the full relocation (assault + SBR) so commit-time load/unload and layer
    // failures are caught before any live mutation. Disengage checks use post-move positions.
    let mut post_move = state.clone();
    super::commit::commit_relocation(&mut post_move, board, &orders.moves, TurnPhase::CombatMove)?;
    validate_disengaged_territories(&post_move.catalogs, &post_move.board, post_move.current_power(), &orders.disengaged_territories)?;
    // Per-move escort estimate should already match post-move board positions.
    debug_assert!(validate_amphibious_ignored_sub_warship(&post_move, &orders.moves, &orders.disengaged_territories).is_ok());
    Ok(())
}

fn validate_disengaged_territories(
    catalogs: &Catalogs,
    board: &BoardPlacements,
    attacker: Power,
    disengaged: &BTreeSet<TerritoryId>,
) -> Result<(), MovementError> {
    for &territory in disengaged {
        let stacks = board.stacks_in(territory);
        if !stacks.filter_units(catalogs, BattleSide::defending(attacker)).has_any() {
            return Err(MovementError::DisengageNoEnemies { territory });
        }
        if stacks.filter_units(catalogs, BattleSide::defending(attacker) & !UnitAbilityTag::Passive).has_any() {
            return Err(MovementError::DisengageNotEligible { territory });
        }
        let attackers_present = stacks.filter_units(catalogs, BattleSide::attacking(attacker)).has_any()
            || board.stacks_in_beaches(territory).filter_units(catalogs, BattleSide::attacking(attacker)).has_any();
        if !attackers_present {
            return Err(MovementError::DisengageNoAttackers { territory });
        }
    }
    Ok(())
}

/// 1942 2e p.13: amphibious unload from a sea with ignored enemy submarines requires a warship of
/// the attacking power in that sea at end of Combat Move. Transports are not warships; own
/// submarines are. Trigger is ignored enemy Submersible units — transports-only ignore is exempt.
fn validate_amphibious_ignored_sub_warship(state: &GameState, movement: &UnitMoves, disengaged: &BTreeSet<TerritoryId>) -> Result<(), MovementError> {
    let attacker = state.current_power();
    let mut checked_seas = BTreeSet::new();
    for unit_move in &movement.moves {
        if unit_move.destination_layer != BoardLayer::Default {
            continue;
        }
        // Same combat-amphibious path gate as assault validation / uncontested transport Travel.
        if !is_amphbious_hostile_unload_move(&state.control, &state.board, state.current_power(), unit_move, &state.catalogs) {
            continue;
        }
        for (sea, _) in unit_move.unloads_with_location() {
            if !disengaged.contains(&sea) {
                continue;
            }
            if !checked_seas.insert(sea) {
                continue;
            }
            let stacks = state.board.stacks_in(sea);
            if !stacks.filter_units(&state.catalogs, BattleSide::defending(attacker) & UnitAbilityTag::Submersible).has_any() {
                continue;
            }
            let has_warship = stacks
                .filter_units(&state.catalogs, BattleSide::attacking(attacker) & UnitDomain::Sea)
                .any(|stack| !stack.unit.resolve(&state.catalogs).is_1942_transport());
            if !has_warship {
                return Err(MovementError::NeedsCompanion(NeedsCompanion::LoneTransportDisengagingSub { sea }));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {

    use crate::domain::catalog::Resolve;
        use crate::domain::api::openapi_gen::GameConfigOptionalRules;
    use crate::domain::ruleset::test::GameConfigBuilder;

    use crate::action::{MovementError, NeedsCompanion, NeedsContinuation, NextPhaseError};
    use crate::domain::PendingBattle;
    use crate::domain::api::convert::test::{combat_move, combat_move_disengaged, empty_combat_move, noncombat_move};
    use crate::domain::api::convert::test::{
        unit_stacks_single, wire_load, wire_move_new, wire_move_with_actions, wire_stack_aircraft, wire_stack_carrier, wire_stack_new, wire_travel, wire_unload,
    };
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::Territory as ApiTerritory;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
    use crate::domain::catalog::test::*;
    use crate::domain::catalog::{TerritoryId, UnitId};
    use crate::domain::combat::BattleKind;
    use crate::domain::phase::TurnPhase;
    use crate::domain::ruleset::test::{air_assault_linear_config, air_fuel_empty_enemy_b_config, air_sea_landing_config, two_land_config};
    use crate::domain::stack::test::red_fighter_fuel;
    use crate::domain::state::GameState;
    use crate::random::test::TestGameRng;

    #[test]
    fn rejects_aaa_combat_move() {
        let mut rng = TestGameRng::new();
        const AAA: u16 = 0;
        let game_config = crate::domain::ruleset::test::GameConfigBuilder::new("aaa-combat-move")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .unit(&UNIT_AAA)
            .land(2, RED)
            .land(2, BLUE)
            .edge(HOME_A, HOME_B)
            .stack(HOME_A, wire_stack_new(RED, AAA, 1))
            .expect_build("aaa-combat-move ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, AAA, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::NoCombatMovement { unit: UnitId::new(AAA) }));
    }

    #[test]
    fn combat_move_blocked_by_no_combat_movement_not_antiaircraft() {
        let mut rng = TestGameRng::new();
        const MOVER: u16 = 0;
        const BLOCKED: u16 = 1;
        let aaa_only = Unit::new(
            UnitDomain::Land,
            CombatStats::new(1, 2, 1, 3),
            HitConstraint::Any,
            [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
        );
        let no_combat_only = Unit::new(
            UnitDomain::Land,
            CombatStats::new(1, 2, 1, 3),
            HitConstraint::Any,
            [UnitAbility::named(UnitAbilityTag::NoCombatMovement)],
        );
        let game_config = GameConfigBuilder::new("ability-decouple-combat-move")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&aaa_only, &no_combat_only, &UNIT_INFANTRY])
            .catalog_territories(vec![ApiTerritory::land(2, RED), ApiTerritory::land(2, BLUE)])
            .edges([(HOME_A, HOME_B)])
            .stacks([
                (HOME_A, wire_stack_new(RED, MOVER, 1)),
                (HOME_A, wire_stack_new(RED, BLOCKED, 1)),
                (HOME_B, wire_stack_new(BLUE, 2u16, 1)),
            ])
            .expect_build("ability-decouple-combat-move");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();

        let mut allowed = GameState::from_game_config(&catalogs, &ruleset);
        allowed.phase = TurnPhase::CombatMove;
        allowed
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, MOVER, 1))]),
                &mut rng,
            )
            .expect("AntiAircraft alone must not block combat move");

        let mut blocked = GameState::from_game_config(&catalogs, &ruleset);
        blocked.phase = TurnPhase::CombatMove;
        let err = blocked
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BLOCKED, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NoCombatMovement { unit: UnitId::new(BLOCKED) })
        );
    }

    #[test]
    fn allows_aaa_noncombat_move() {
        let mut rng = TestGameRng::new();
        const AAA: u16 = 0;
        let game_config = GameConfigBuilder::new("aaa-noncombat-move")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_AAA])
            .catalog_territories(vec![ApiTerritory::land(2, RED), ApiTerritory::land(2, RED)])
            .edges([(HOME_A, HOME_B)])
            .stacks([(HOME_A, wire_stack_new(RED, AAA, 1))])
            .expect_build("aaa-noncombat-move ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, AAA, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::Mobilization);
    }

    #[test]
    fn rejects_combat_move_between_friendly_territories() {
        let mut rng = TestGameRng::new();
        let game_config = two_land_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(HOME_B)))
        );
    }

    /// Friendly A–B–C with hostile C: tank ending on B still has a hop to C → Incomplete.
    #[test]
    fn combat_move_friendly_midpath_with_further_hostile_is_needs_continuation() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfigBuilder::new("tank-friendly-mid-hostile-end")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .unit(&UNIT_TANK)
            .land(2, RED)
            .land(2, RED)
            .land(2, BLUE)
            .edges([(HOME_A, HOME_B), (HOME_B, HOME_C)])
            .stacks([(HOME_A, wire_stack_new(RED, 0u16, 1)), (HOME_C, wire_stack_new(BLUE, 0u16, 1))])
            .expect_build("tank-friendly-mid-hostile-end");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NeedsContinuation(NeedsContinuation::Incomplete(TerritoryId::new(HOME_B))))
        );
    }

    /// Friendly A–B–C only: tank ending on B has remaining hops but no legal combat end → Invalid.
    #[test]
    fn combat_move_friendly_midpath_without_further_hostile_stays_invalid() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfigBuilder::new("tank-friendly-mid-no-hostile")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_TANK)
            .land(2, RED)
            .land(2, RED)
            .land(2, RED)
            .edges([(HOME_A, HOME_B), (HOME_B, HOME_C)])
            .stack(HOME_A, wire_stack_new(RED, 0u16, 1))
            .expect_build("tank-friendly-mid-no-hostile");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, 0u16, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(HOME_B)))
        );
    }

    #[test]
    fn rejects_combat_air_move_to_empty_enemy_land() {
        let mut rng = TestGameRng::new();
        let game_config = air_fuel_empty_enemy_b_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        const FIGHTER: u16 = 0;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(HOME_B)))
        );
    }

    #[test]
    fn rejects_aircraft_move_when_fuel_less_than_hops() {
        let mut rng = TestGameRng::new();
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
            NextPhaseError::MovementError(MovementError::ExceedsFuel {
                unit: UnitId::new(FIGHTER),
                need: 2,
                have: 1,
            })
        );
    }

    #[test]
    fn rejects_overcommitted_aircraft_combat_moves() {
        let mut rng = TestGameRng::new();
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
                &combat_move(vec![
                    wire_move_new([EASTLAND, NARROW_SEA], wire_stack_aircraft(RED, FIGHTER, 1, 4)),
                    wire_move_new([EASTLAND, NARROW_SEA, WESTLAND], wire_stack_aircraft(RED, FIGHTER, 1, 4)),
                ]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InsufficientUnits {
                territory: TerritoryId::new(EASTLAND),
                unit: UnitId::new(FIGHTER),
                need: 1,
                have: 0,
            })
        );
    }

    #[test]
    fn rejects_combat_air_move_with_no_landing_reserve() {
        let mut rng = TestGameRng::new();
        const AIR_FIGHTER: u16 = 0;
        let game_config = air_assault_linear_config(2);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([0u16, 1, 2], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 2))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NoAircraftLandingReachable {
                unit: UnitId::new(AIR_FIGHTER),
                destination: TerritoryId::new(2),
                remaining: 0,
            })
        );
    }

    #[test]
    fn rejects_combat_air_move_when_landing_beyond_remaining_fuel() {
        let mut rng = TestGameRng::new();
        const AIR_FIGHTER: u16 = 0;
        let game_config = air_assault_linear_config(3);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([0u16, 1, 2], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 3))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NoAircraftLandingReachable {
                unit: UnitId::new(AIR_FIGHTER),
                destination: TerritoryId::new(2),
                remaining: 1,
            })
        );
    }

    #[test]
    fn allows_combat_air_move_with_potential_acc_in_hostile_sea() {
        let mut rng = TestGameRng::new();
        const AIR_FIGHTER: u16 = 0;
        let game_config = air_sea_landing_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([0u16, 1, 2], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(red_fighter_fuel(&state, 2), Some(2));
    }

    #[test]
    fn rejects_path_exceeding_movement() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfigBuilder::new("long")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![ApiTerritory::land(1, RED), ApiTerritory::land(1, RED), ApiTerritory::land(1, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, INFANTRY, 1))])
            .expect_build("long path");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        let NextPhaseError::MovementError(MovementError::ExceedsMovement { unit, hops, movement_limit }) = err else {
            panic!("expected exceeds movement")
        };
        assert_eq!(unit, UnitId::new(INFANTRY));
        assert_eq!(hops, 2);
        assert_eq!(movement_limit, 1);
    }

    #[test]
    fn allows_combat_move_into_sea_zone_with_hostile_surface_warships() {
        let mut rng = TestGameRng::new();
        const TRANSPORT_UNIT: u16 = 0;
        const DESTROYER_UNIT: u16 = 1;
        let game_config = GameConfigBuilder::new("combat-into-contested-sea")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_TRANSPORT, &UNIT_DESTROYER])
            .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea()])
            .edges([(0u16, 1u16)])
            .stacks([(0u16, wire_stack_new(RED, TRANSPORT_UNIT, 1)), (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))])
            .expect_build("combat-into-contested-sea ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, TRANSPORT_UNIT, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(TerritoryId::new(1), BattleKind::Regular)]
        );
    }

    #[test]
    fn combat_move_into_contested_destination_is_battle_not_escape() {
        let mut rng = TestGameRng::new();
        const DESTROYER_UNIT: u16 = 0;
        let game_config = GameConfigBuilder::new("escape-to-contested-is-battle")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_DESTROYER])
            .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea()])
            .edges([(0u16, 1u16)])
            .stacks([
                (0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)),
                (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
                (1u16, wire_stack_new(RED, DESTROYER_UNIT, 1)),
                (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ])
            .expect_build("escape-to-contested-is-battle ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, DESTROYER_UNIT, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(TerritoryId::new(1), BattleKind::Regular)]
        );
    }

    #[test]
    fn combat_move_into_hostile_only_sea_is_battle_not_escape() {
        let mut rng = TestGameRng::new();
        const DESTROYER_UNIT: u16 = 0;
        let game_config = GameConfigBuilder::new("escape-to-hostile-is-battle")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_DESTROYER])
            .catalog_territories(vec![ApiTerritory::sea(), ApiTerritory::sea()])
            .edges([(0u16, 1u16)])
            .stacks([
                (0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)),
                (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
                (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ])
            .expect_build("escape-to-hostile-is-battle ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, DESTROYER_UNIT, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(TerritoryId::new(1), BattleKind::Regular)]
        );
    }

    const SHORE: u16 = 0;
    const CHANNEL: u16 = 1;
    const BEACH: u16 = 2;
    const RED_SEA: u16 = 3;
    const ARRIVAL_INFANTRY: u16 = 0;
    const ARRIVAL_TRANSPORT: u16 = 1;
    const ARRIVAL_BATTLESHIP: u16 = 2;
    const ARRIVAL_DESTROYER: u16 = 3;
    const ARRIVAL_CARRIER: u16 = 4;

    fn bombard_arrival_config(setup: Vec<(u16, crate::domain::api::openapi_gen::UnitStack)>) -> GameConfig {
        GameConfigBuilder::new("bombard-arrival")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_BATTLESHIP, &UNIT_DESTROYER, &UNIT_CARRIER])
            .catalog_territories(vec![
                ApiTerritory::land(1, RED),
                ApiTerritory::sea(),
                ApiTerritory::land(1, BLUE),
                ApiTerritory::sea(),
            ])
            .edges([(SHORE, CHANNEL), (CHANNEL, BEACH), (CHANNEL, RED_SEA)])
            .stacks(setup)
            .expect_build("bombard-arrival ruleset")
    }

    fn channel_unload(count: u16) -> crate::domain::api::openapi_gen::UnitMove {
        let mut transport = wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new());
        transport.count = count;
        wire_move_with_actions(
            CHANNEL,
            [wire_load(SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, count)), wire_unload(BEACH)],
            transport,
        )
    }

    #[test]
    fn allows_transport_combat_move_into_uncontested_assault_sea() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
            (RED_SEA, wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new())),
            (BEACH, wire_stack_new(BLUE, ARRIVAL_INFANTRY, 1)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_with_actions(
                    RED_SEA,
                    [
                        wire_travel(CHANNEL),
                        wire_load(SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
                        wire_unload(BEACH),
                    ],
                    wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new()),
                )]),
                &mut rng,
            )
            .unwrap();

        let land = TerritoryId::new(BEACH);
        assert!(
            state.pending_battles(&ruleset.board).iter().any(|b| b.territory == land && b.kind == BattleKind::Amphibious),
            "unload onto hostile land creates an amphibious pending battle"
        );
        let transport = state
            .board
            .stacks_in(TerritoryId::new(CHANNEL))
            .iter()
            .find(|s| s.unit == UnitId::new(ARRIVAL_TRANSPORT))
            .expect("transport ends in the assault sea");
        assert!(transport.moved);
        assert!(transport.abilities(&catalogs).cargo().is_some_and(|c| c.is_empty()));
        assert_eq!(state.board.stacks_in_beaches(land).iter().map(|s| s.count).sum::<u16>(), 1);
    }

    #[test]
    fn allows_preloaded_transport_combat_move_into_uncontested_assault_sea() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (
                RED_SEA,
                wire_stack_carrier(RED, ARRIVAL_TRANSPORT, unit_stacks_single(wire_stack_new(RED, ARRIVAL_INFANTRY, 1))),
            ),
            (BEACH, wire_stack_new(BLUE, ARRIVAL_INFANTRY, 1)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_with_actions(
                    RED_SEA,
                    [wire_travel(CHANNEL), wire_unload(BEACH)],
                    wire_stack_carrier(RED, ARRIVAL_TRANSPORT, unit_stacks_single(wire_stack_new(RED, ARRIVAL_INFANTRY, 1))),
                )]),
                &mut rng,
            )
            .unwrap();

        let land = TerritoryId::new(BEACH);
        assert!(state.pending_battles(&ruleset.board).iter().any(|b| b.territory == land && b.kind == BattleKind::Amphibious));
        assert!(state.board.stacks_in(TerritoryId::new(CHANNEL)).iter().any(|s| s.unit == UnitId::new(ARRIVAL_TRANSPORT) && s.moved));
    }

    #[test]
    fn rejects_transport_combat_move_into_uncontested_sea_without_unload() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![(
            RED_SEA,
            wire_stack_carrier(RED, ARRIVAL_TRANSPORT, unit_stacks_single(wire_stack_new(RED, ARRIVAL_INFANTRY, 1))),
        )]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new(
                    [RED_SEA, CHANNEL],
                    wire_stack_carrier(RED, ARRIVAL_TRANSPORT, unit_stacks_single(wire_stack_new(RED, ARRIVAL_INFANTRY, 1))),
                )]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(CHANNEL)))
        );
    }

    #[test]
    fn allows_bombard_ship_combat_move_into_uncontested_assault_sea() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new())),
            (RED_SEA, wire_stack_new(RED, ARRIVAL_BATTLESHIP, 1)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![
                    channel_unload(1),
                    wire_move_new([RED_SEA, CHANNEL], wire_stack_new(RED, ARRIVAL_BATTLESHIP, 1)),
                ]),
                &mut rng,
            )
            .unwrap();

        let arrived: Vec<_> = state.board.stacks_in(TerritoryId::new(CHANNEL)).iter().filter(|s| s.unit == UnitId::new(ARRIVAL_BATTLESHIP)).collect();
        assert_eq!(arrived.len(), 1);
        assert_eq!(arrived[0].count, 1);
        assert!(arrived[0].moved, "arrivals are ordinary Combat Move Travels");
    }

    #[test]
    fn allows_arriving_up_to_full_unload_cap_despite_staying_ships() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 2)),
            (CHANNEL, {
                let mut transport = wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new());
                transport.count = 2;
                transport
            }),
            (CHANNEL, wire_stack_new(RED, ARRIVAL_BATTLESHIP, 3)),
            (RED_SEA, wire_stack_new(RED, ARRIVAL_BATTLESHIP, 2)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![
                    channel_unload(1),
                    channel_unload(1),
                    wire_move_new([RED_SEA, CHANNEL], wire_stack_new(RED, ARRIVAL_BATTLESHIP, 2)),
                ]),
                &mut rng,
            )
            .unwrap();

        let staying = state
            .board
            .stacks_in(TerritoryId::new(CHANNEL))
            .iter()
            .find(|s| s.unit == UnitId::new(ARRIVAL_BATTLESHIP) && !s.moved)
            .expect("staying battleships remain unmoved");
        assert_eq!(staying.count, 3);
        let arrived = state
            .board
            .stacks_in(TerritoryId::new(CHANNEL))
            .iter()
            .find(|s| s.unit == UnitId::new(ARRIVAL_BATTLESHIP) && s.moved)
            .expect("arrivals are marked moved");
        assert_eq!(arrived.count, 2);
    }

    #[test]
    fn rejects_arriving_over_unload_cap() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new())),
            (CHANNEL, wire_stack_new(RED, ARRIVAL_BATTLESHIP, 3)),
            (RED_SEA, wire_stack_new(RED, ARRIVAL_BATTLESHIP, 2)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![
                    channel_unload(1),
                    wire_move_new([RED_SEA, CHANNEL], wire_stack_new(RED, ARRIVAL_BATTLESHIP, 2)),
                ]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NeedsCompanion(NeedsCompanion::TransportUnloadForBombard {
                sea: TerritoryId::new(CHANNEL),
                arriving: 2,
                cap: 1,
            }))
        );
    }

    /// Live-game shape: bombard ship combat-moves into a Passive-only sea (enemy transport) with no
    /// amphibious unload — valid transport-hunt, must not require unload cap.
    #[test]
    fn allows_bombard_ship_into_passive_only_sea_without_unload() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (CHANNEL, wire_stack_carrier(BLUE, ARRIVAL_TRANSPORT, Vec::new())),
            (RED_SEA, wire_stack_new(RED, ARRIVAL_BATTLESHIP, 1)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([RED_SEA, CHANNEL], wire_stack_new(RED, ARRIVAL_BATTLESHIP, 1))]),
                &mut rng,
            )
            .expect("Passive-only sea is ordinary combat, not bombard-arrival");
        assert!(
            state.board.stacks_in(TerritoryId::new(CHANNEL)).iter().any(|s| s.unit == UnitId::new(ARRIVAL_BATTLESHIP) && s.moved),
            "battleship arrives marked moved"
        );
    }

    /// Passive-only + disengaged: bombard staging is uncontested, so arrival is gated by unload cap.
    #[test]
    fn allows_bombard_arrival_into_passive_only_disengaged_sea() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new())),
            (CHANNEL, wire_stack_carrier(BLUE, ARRIVAL_TRANSPORT, Vec::new())),
            (RED_SEA, wire_stack_new(RED, ARRIVAL_BATTLESHIP, 1)),
            (BEACH, wire_stack_new(BLUE, ARRIVAL_INFANTRY, 1)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move_disengaged(
                    vec![channel_unload(1), wire_move_new([RED_SEA, CHANNEL], wire_stack_new(RED, ARRIVAL_BATTLESHIP, 1))],
                    vec![CHANNEL],
                ),
                &mut rng,
            )
            .unwrap();

        assert!(state.turn_history.is_disengaged(TerritoryId::new(CHANNEL)));
        assert!(
            state.board.stacks_in(TerritoryId::new(CHANNEL)).iter().any(|s| s.unit == UnitId::new(ARRIVAL_BATTLESHIP) && s.moved),
            "battleship arrives for shore bombardment after ignoring Passive defenders"
        );
    }

    #[test]
    fn rejects_bombard_arrival_over_cap_into_passive_only_disengaged_sea() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new())),
            (CHANNEL, wire_stack_carrier(BLUE, ARRIVAL_TRANSPORT, Vec::new())),
            (RED_SEA, wire_stack_new(RED, ARRIVAL_BATTLESHIP, 2)),
            (BEACH, wire_stack_new(BLUE, ARRIVAL_INFANTRY, 1)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move_disengaged(
                    vec![channel_unload(1), wire_move_new([RED_SEA, CHANNEL], wire_stack_new(RED, ARRIVAL_BATTLESHIP, 2))],
                    vec![CHANNEL],
                ),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NeedsCompanion(NeedsCompanion::TransportUnloadForBombard {
                sea: TerritoryId::new(CHANNEL),
                arriving: 2,
                cap: 1,
            }))
        );
    }

    /// Empty assault sea (no enemy units): transport Travel exception.
    /// Covered by `allows_transport_combat_move_into_uncontested_assault_sea`.
    /// Passive-only + disengaged: same exception while ignoring enemy transports.
    #[test]
    fn allows_transport_into_passive_only_disengaged_sea_with_unload() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(BLUE, ARRIVAL_TRANSPORT, Vec::new())),
            (RED_SEA, wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new())),
            (BEACH, wire_stack_new(BLUE, ARRIVAL_INFANTRY, 1)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move_disengaged(
                    vec![wire_move_with_actions(
                        RED_SEA,
                        [
                            wire_travel(CHANNEL),
                            wire_load(SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
                            wire_unload(BEACH),
                        ],
                        wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new()),
                    )],
                    vec![CHANNEL],
                ),
                &mut rng,
            )
            .unwrap();

        assert!(state.turn_history.is_disengaged(TerritoryId::new(CHANNEL)));
        let land = TerritoryId::new(BEACH);
        assert!(
            state.pending_battles(&ruleset.board).iter().any(|b| b.territory == land && b.kind == BattleKind::Amphibious),
            "unload onto hostile land creates an amphibious pending battle"
        );
        assert!(
            state.board.stacks_in(TerritoryId::new(CHANNEL)).iter().any(|s| s.unit == UnitId::new(ARRIVAL_TRANSPORT) && s.power.get() == RED && s.moved),
            "attacking transport ends in the disengaged assault sea"
        );
    }

    #[test]
    fn rejects_destroyer_combat_move_into_uncontested_assault_sea() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new())),
            (RED_SEA, wire_stack_new(RED, ARRIVAL_DESTROYER, 1)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![
                    channel_unload(1),
                    wire_move_new([RED_SEA, CHANNEL], wire_stack_new(RED, ARRIVAL_DESTROYER, 1)),
                ]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(CHANNEL)))
        );
    }

    #[test]
    fn rejects_carrier_combat_move_into_uncontested_assault_sea() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new())),
            (RED_SEA, wire_stack_carrier(RED, ARRIVAL_CARRIER, Vec::new())),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![
                    channel_unload(1),
                    wire_move_new([RED_SEA, CHANNEL], wire_stack_carrier(RED, ARRIVAL_CARRIER, Vec::new())),
                ]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(CHANNEL)))
        );
    }

    #[test]
    fn arrived_bombard_ships_cannot_noncombat_move() {
        let mut rng = TestGameRng::new();
        let game_config = bombard_arrival_config(vec![
            (SHORE, wire_stack_new(RED, ARRIVAL_INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, ARRIVAL_TRANSPORT, Vec::new())),
            (RED_SEA, wire_stack_new(RED, ARRIVAL_BATTLESHIP, 1)),
        ]);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![
                    channel_unload(1),
                    wire_move_new([RED_SEA, CHANNEL], wire_stack_new(RED, ARRIVAL_BATTLESHIP, 1)),
                ]),
                &mut rng,
            )
            .unwrap();
        assert_eq!(state.phase, TurnPhase::NoncombatMove, "empty beach auto-captures so NCM is reachable");
        let arrived = state.board.stacks_in(TerritoryId::new(CHANNEL)).iter().find(|s| s.unit == UnitId::new(ARRIVAL_BATTLESHIP)).unwrap();
        assert!(arrived.moved);

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([CHANNEL, RED_SEA], wire_stack_new(RED, ARRIVAL_BATTLESHIP, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AlreadyMoved {
                territory: TerritoryId::new(CHANNEL),
                unit: UnitId::new(ARRIVAL_BATTLESHIP),
            })
        );
    }

    /// Multi-move combat orders that fail supply must not leave earlier takes applied.
    #[test]
    fn errored_combat_orders_leave_board_unchanged() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        let before = state.clone();

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![
                    wire_move_new([EASTLAND, NARROW_SEA], wire_stack_aircraft(RED, FIGHTER, 1, 4)),
                    wire_move_new([EASTLAND, NARROW_SEA, WESTLAND], wire_stack_aircraft(RED, FIGHTER, 1, 4)),
                ]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InsufficientUnits {
                territory: TerritoryId::new(EASTLAND),
                unit: UnitId::new(FIGHTER),
                need: 1,
                have: 0,
            })
        );
        assert_eq!(state.board, before.board, "failed combat orders must not relocate any stacks");
        assert!(state.turn_history.disengaged_territories.is_empty());
        assert_eq!(state.phase, TurnPhase::CombatMove);
    }
}

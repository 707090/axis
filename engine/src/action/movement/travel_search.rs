//! Travel-only reachability and shortest-path search.
//!
//! Reuses domain, canal, passability, and phase-destination predicates from
//! [`super::path`] so search stays aligned with submit-time validation.
//! Load/unload remain out of scope. Air landing uses the same helpers as submit,
//! with optional sibling moves for ACC capacity across a draft batch.

use super::air_landing::{validate_air_combat_landing_reachable, validate_air_noncombat_destination};
use super::path::{is_valid_travel_destination, travel_budget, validate_canal_edge, validate_domain_on_territory, validate_territory_passable};
use super::stranded::aircraft_can_safely_land_here;
use crate::domain::api::openapi_gen::{TerritoryKind, TerritoryTrait, UnitAbilityTag, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{Catalogs, PowerId, Territory, TerritoryId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{MoveAction, UnitMove, UnitMoves, UnitStack};
use crate::domain::state::GameState;
use crate::domain::structure::PlacedStructures;
use crate::domain::territory_status;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// Whether combat-move search may blitz through empty hostile intermediates.
fn allow_blitz(phase: TurnPhase) -> bool {
    matches!(phase, TurnPhase::CombatMove)
}

fn search_supported(catalogs: &Catalogs, phase: TurnPhase, stack: &UnitStack) -> bool {
    match phase {
        TurnPhase::CombatMove => !catalogs.expect_unit(stack.unit).has_ability(UnitAbilityTag::NoCombatMovement),
        TurnPhase::NoncombatMove => true,
        TurnPhase::StrandedAircraftLanding { .. } => catalogs.expect_unit(stack.unit).domain == UnitDomain::Air,
        _ => false,
    }
}

/// Destination filter matching [`super::strategic_bombing::validate_strategic_bombing_destination`].
fn is_valid_strategic_bombing_destination(
    control: &BTreeMap<TerritoryId, PowerId>,
    structures: &PlacedStructures,
    dest: Territory,
    stack: &UnitStack,
    escorts_allowed: bool,
    catalogs: &Catalogs,
) -> bool {
    let unit = catalogs.expect_unit(stack.unit);
    let is_bomber = unit.has_ability(UnitAbilityTag::StrategicBomber);
    let is_escort = escorts_allowed && unit.has_ability(UnitAbilityTag::BomberEscort);
    if !is_bomber && !is_escort {
        return false;
    }
    if dest.kind != TerritoryKind::Land {
        return false;
    }
    // Land hostility is control-only.
    if !territory_status::owner(control, dest.id).is_some_and(|owner| catalogs.expect_power(owner).alliance != catalogs.expect_power(stack.power).alliance) {
        return false;
    }
    let Some(placement) = structures.get(&dest.id) else {
        return false;
    };
    placement.is_bombing_target(catalogs)
}

/// BFS over legal Travel edges within an explicit hop `budget`.
///
/// Returns `(legal_destinations, parent)` where `parent[id]` is the previous
/// territory on a shortest path from `origin` (origin itself is absent).
/// `is_destination` decides which reachable territories count as destinations.
fn bfs_travel<'a>(
    state: &GameState,
    board: &BoardTopology,
    origin: TerritoryId,
    stack: &UnitStack,
    phase: TurnPhase,
    budget: u16,
    is_destination: impl Fn(Territory) -> bool,
) -> (Vec<TerritoryId>, HashMap<TerritoryId, TerritoryId>) {
    let mut destinations = Vec::new();
    let mut parent: HashMap<TerritoryId, TerritoryId> = HashMap::new();

    if !search_supported(&state.catalogs, phase, stack) || !board.has_territory(origin) {
        return (destinations, parent);
    }

    let origin_def = board.territory(origin);
    let unit = state.catalogs.expect_unit(stack.unit);
    let power = *state.catalogs.expect_power(stack.power);
    if validate_domain_on_territory(unit, origin_def).is_err() {
        return (destinations, parent);
    }

    if budget == 0 {
        return (destinations, parent);
    }

    let blitz = allow_blitz(phase);
    let mut visited = HashSet::from([origin]);
    let mut queue = VecDeque::from([(origin, 0u16)]);

    while let Some((current, dist)) = queue.pop_front() {
        if dist >= budget {
            continue;
        }
        for &next in board.neighbors(current) {
            if visited.contains(&next) {
                continue;
            }
            let next_def = board.territory(next);
            if validate_domain_on_territory(unit, next_def).is_err() {
                continue;
            }
            if validate_canal_edge(&state.turn_history, board, current, next, unit, power, &state.catalogs).is_err() {
                continue;
            }

            visited.insert(next);
            parent.insert(next, current);

            if is_destination(next_def) {
                destinations.push(next);
            }

            // Expand only through territories that would be valid intermediates.
            if validate_territory_passable(state, next_def, power, unit, blitz).is_ok() {
                queue.push_back((next, dist + 1));
            }
        }
    }

    (destinations, parent)
}

fn reconstruct_path(origin: TerritoryId, destination: TerritoryId, parent: &HashMap<TerritoryId, TerritoryId>) -> Option<Vec<TerritoryId>> {
    if destination == origin {
        return None;
    }
    let mut path = vec![destination];
    let mut cursor = destination;
    while cursor != origin {
        cursor = *parent.get(&cursor)?;
        path.push(cursor);
    }
    path.reverse();
    Some(path)
}

fn bfs_assault_travel<'a>(
    state: &GameState,
    board: &BoardTopology,
    origin: TerritoryId,
    stack: &UnitStack,
    phase: TurnPhase,
    budget: u16,
) -> (Vec<TerritoryId>, HashMap<TerritoryId, TerritoryId>) {
    if !board.has_territory(origin) {
        return (Vec::new(), HashMap::new());
    }
    bfs_travel(state, board, origin, stack, phase, budget, |dest| {
        is_valid_travel_destination(state, origin, dest.id, stack, phase, false)
    })
}

fn bfs_strategic_bombing_travel<'a>(
    state: &GameState,
    board: &BoardTopology,
    origin: TerritoryId,
    stack: &UnitStack,
    escorts_allowed: bool,
) -> (Vec<TerritoryId>, HashMap<TerritoryId, TerritoryId>) {
    let unit = state.catalogs.expect_unit(stack.unit);
    let is_bomber = unit.has_ability(UnitAbilityTag::StrategicBomber);
    let is_escort = escorts_allowed && unit.has_ability(UnitAbilityTag::BomberEscort);
    if !is_bomber && !is_escort {
        return (Vec::new(), HashMap::new());
    }
    bfs_travel(
        state,
        board,
        origin,
        stack,
        TurnPhase::CombatMove,
        travel_budget(&state.catalogs, stack),
        |dest| is_valid_strategic_bombing_destination(&state.control, &state.structures, dest, stack, escorts_allowed, &state.catalogs),
    )
}

/// Topology-only reachability parent map (no destination predicate).
fn bfs_reachability<'a>(
    state: &GameState,
    board: &BoardTopology,
    origin: TerritoryId,
    stack: &UnitStack,
    phase: TurnPhase,
) -> HashMap<TerritoryId, TerritoryId> {
    bfs_travel(state, board, origin, stack, phase, travel_budget(&state.catalogs, stack), |_| false).1
}

fn travel_unit_move<'a>(path: &[TerritoryId], stack: &UnitStack, catalogs: &Catalogs) -> Option<UnitMove> {
    if path.len() < 2 {
        return None;
    }
    let origin = path[0];
    let actions: Vec<_> = path[1..].iter().map(|&id| MoveAction::Travel(id)).collect();
    UnitMove::new(origin, actions, stack.clone(), Default::default(), catalogs).ok()
}

fn needs_air_landing_check(catalogs: &Catalogs, stack: &UnitStack, phase: TurnPhase) -> bool {
    match phase {
        TurnPhase::CombatMove | TurnPhase::NoncombatMove => stack.abilities(catalogs).fuel().is_some(),
        TurnPhase::StrandedAircraftLanding { .. } => true,
        _ => false,
    }
}

fn air_landing_ok<'a>(state: &GameState, board: &BoardTopology, stack: &UnitStack, phase: TurnPhase, other_moves: &UnitMoves, path: &[TerritoryId]) -> bool {
    match phase {
        TurnPhase::CombatMove if stack.abilities(&state.catalogs).fuel().is_some() => {
            let Some(unit_move) = travel_unit_move(path, stack, &state.catalogs) else {
                return false;
            };
            validate_air_combat_landing_reachable(state, board, other_moves, &unit_move).is_ok()
        }
        TurnPhase::NoncombatMove if stack.abilities(&state.catalogs).fuel().is_some() => {
            let Some(unit_move) = travel_unit_move(path, stack, &state.catalogs) else {
                return false;
            };
            validate_air_noncombat_destination(state, board, other_moves, &unit_move).is_ok()
        }
        TurnPhase::StrandedAircraftLanding { .. } => {
            let dest = board.territory(*path.last().expect("path non-empty"));
            aircraft_can_safely_land_here(
                &state.control,
                &state.board,
                *state.catalogs.expect_power(stack.power),
                state.catalogs.expect_unit(stack.unit),
                dest,
                stack.count,
                &state.catalogs,
            )
        }
        _ => true,
    }
}

fn filter_air_landing_destinations<'a>(
    state: &GameState,
    board: &BoardTopology,
    origin: TerritoryId,
    stack: &UnitStack,
    phase: TurnPhase,
    other_moves: &UnitMoves,
    destinations: Vec<TerritoryId>,
    parent: &HashMap<TerritoryId, TerritoryId>,
) -> Vec<TerritoryId> {
    if !needs_air_landing_check(&state.catalogs, stack, phase) {
        return destinations;
    }
    destinations
        .into_iter()
        .filter(|&dest| {
            let Some(path) = reconstruct_path(origin, dest, parent) else {
                return false;
            };
            air_landing_ok(state, board, stack, phase, other_moves, &path)
        })
        .collect()
}

/// Territories reachable by Travel-only paths that are valid destinations for `phase`.
///
/// Does not include `origin`. Order is BFS discovery order (shortest distance first).
/// Aircraft destinations also require a legal landing (combat reserve / noncombat landing /
/// stranded safe landing), using `other_moves` for ACC capacity across the draft batch.
pub fn legal_travel_destinations<'a>(
    state: &GameState,
    board: &BoardTopology,
    origin: TerritoryId,
    stack: &UnitStack,
    phase: TurnPhase,
    other_moves: &UnitMoves,
) -> Vec<TerritoryId> {
    legal_travel_destinations_with_budget(state, board, origin, stack, phase, other_moves, travel_budget(&state.catalogs, stack))
}

/// Like [`legal_travel_destinations`], but caps Travel hops at `budget` (e.g. remaining movement
/// from a mid-path tip). For fuel stacks, callers should set `stack.abilities.fuel` to that same
/// remaining budget so air-landing checks stay aligned.
pub(super) fn legal_travel_destinations_with_budget<'a>(
    state: &GameState,
    board: &BoardTopology,
    origin: TerritoryId,
    stack: &UnitStack,
    phase: TurnPhase,
    other_moves: &UnitMoves,
    budget: u16,
) -> Vec<TerritoryId> {
    let (destinations, parent) = bfs_assault_travel(state, board, origin, stack, phase, budget);
    filter_air_landing_destinations(state, board, origin, stack, phase, other_moves, destinations, &parent)
}

/// Shortest Travel-only path from `origin` to `destination`, including `origin`.
///
/// Topology-generic: hop budget, domain, canals, and passability only — not assault/SBR
/// destination legality (callers gate with [`legal_travel_destinations`] /
/// [`legal_strategic_bombing_destinations`]). Impassable and domain-illegal ends are rejected.
/// Aircraft paths also require a legal landing given `other_moves`.
///
/// Returns `None` when unreachable or `destination == origin`. Client Travel hops are `path[1..]`.
pub fn shortest_travel_path<'a>(
    state: &GameState,
    board: &BoardTopology,
    origin: TerritoryId,
    destination: TerritoryId,
    stack: &UnitStack,
    phase: TurnPhase,
    other_moves: &UnitMoves,
) -> Option<Vec<TerritoryId>> {
    if destination == origin || !board.has_territory(destination) {
        return None;
    }
    let dest_def = board.territory(destination);
    if validate_domain_on_territory(state.catalogs.expect_unit(stack.unit), dest_def).is_err() {
        return None;
    }
    if dest_def.has_trait(TerritoryTrait::Impassable) {
        return None;
    }
    let parent = bfs_reachability(state, board, origin, stack, phase);
    let path = reconstruct_path(origin, destination, &parent)?;
    if !air_landing_ok(state, board, stack, phase, other_moves, &path) {
        return None;
    }
    Some(path)
}

/// Hostile bombing-target lands reachable as Combat Move strategic bombing destinations.
///
/// Empty for non-bombers. Does not include `origin`. Aircraft also require a combat landing
/// reserve given `other_moves` (SBR sibling batch).
pub fn legal_strategic_bombing_destinations<'a>(
    state: &GameState,
    board: &BoardTopology,
    origin: TerritoryId,
    stack: &UnitStack,
    other_moves: &UnitMoves,
    escorts_allowed: bool,
) -> Vec<TerritoryId> {
    let (destinations, parent) = bfs_strategic_bombing_travel(state, board, origin, stack, escorts_allowed);
    filter_air_landing_destinations(state, board, origin, stack, TurnPhase::CombatMove, other_moves, destinations, &parent)
}

#[cfg(test)]
mod tests {
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::*;
    use crate::domain::api::convert::test::{wire_stack_aircraft, wire_stack_new};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, TerritoryTrait, Unit, UnitDomain};
    use crate::domain::catalog::CatalogResolved;
    use crate::domain::catalog::test::{
        BLUE, RED, UNIT_AAA, UNIT_DESTROYER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_TANK, alliances_axis, alliances_axis_allies, powers_red, powers_red_blue,
    };
    use crate::domain::phase::TurnPhase;
    use crate::domain::stack::UnitStack;
    use crate::domain::state::GameState;

    fn no_moves() -> UnitMoves {
        UnitMoves::new(vec![])
    }

    fn stack_from_wire<'a>(catalogs: &'a crate::domain::catalog::Catalogs, power: u16, unit: u16, count: u16) -> UnitStack {
        UnitStack::from_wire(&catalogs, &wire_stack_new(power, unit, count)).expect("stack")
    }

    fn aircraft_from_wire<'a>(catalogs: &'a crate::domain::catalog::Catalogs, power: u16, unit: u16, count: u16, fuel: u16) -> UnitStack {
        UnitStack::from_wire(&catalogs, &wire_stack_aircraft(power, unit, count, fuel)).expect("aircraft")
    }

    fn three_friendly_land() -> GameConfig {
        GameConfigBuilder::new("three-friendly")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units(vec![Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, [])])
            .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, RED), Territory::land(1, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, 0u16, 1))])
            .expect_build("three-friendly")
    }

    #[test]
    fn noncombat_multi_hop_land_destinations_and_path() {
        let game_config = three_friendly_land();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, 0, 1);
        let other = no_moves();

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove, &other);
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(2)]);

        let path = shortest_travel_path(
            &state,
            board,
            TerritoryId::new(0),
            TerritoryId::new(2),
            &stack,
            TurnPhase::NoncombatMove,
            &other,
        );
        assert_eq!(path, Some(vec![TerritoryId::new(0), TerritoryId::new(1), TerritoryId::new(2)]));
    }

    #[test]
    fn movement_limit_blocks_third_hop() {
        let game_config = GameConfigBuilder::new("movement-1")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, RED), Territory::land(1, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, 0u16, 1))])
            .expect_build("movement-1");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, 0, 1);
        let other = no_moves();

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove, &other);
        assert_eq!(dests, vec![TerritoryId::new(1)]);
        assert!(
            shortest_travel_path(
                &state,
                board,
                TerritoryId::new(0),
                TerritoryId::new(2),
                &stack,
                TurnPhase::NoncombatMove,
                &other
            )
            .is_none()
        );
    }

    #[test]
    fn canal_block_excludes_destinations() {
        let game_config = crate::domain::ruleset::test::GameConfigBuilder::new("canal-search")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .sea()
            .sea()
            .land(1, BLUE)
            .edges([(0, 1), (0, 2), (1, 2)])
            .unit(&UNIT_DESTROYER)
            .stack(0, wire_stack_new(RED, 0u16, 1))
            .canal("Test Canal", (0, 1), [2])
            .expect_build("canal-search");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, 0, 1);
        let other = no_moves();

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove, &other);
        assert!(dests.is_empty());
        assert!(
            shortest_travel_path(
                &state,
                board,
                TerritoryId::new(0),
                TerritoryId::new(1),
                &stack,
                TurnPhase::NoncombatMove,
                &other
            )
            .is_none()
        );
    }

    #[test]
    fn friendly_canal_allows_sea_path() {
        let game_config = crate::domain::ruleset::test::GameConfigBuilder::new("canal-open")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .sea()
            .sea()
            .land(1, RED)
            .edges([(0, 1), (0, 2), (1, 2)])
            .unit(&UNIT_DESTROYER)
            .stack(0, wire_stack_new(RED, 0u16, 1))
            .canal("Test Canal", (0, 1), [2])
            .expect_build("canal-open");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, 0, 1);
        let other = no_moves();

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove, &other);
        assert_eq!(dests, vec![TerritoryId::new(1)]);
        assert_eq!(
            shortest_travel_path(
                &state,
                board,
                TerritoryId::new(0),
                TerritoryId::new(1),
                &stack,
                TurnPhase::NoncombatMove,
                &other
            ),
            Some(vec![TerritoryId::new(0), TerritoryId::new(1)])
        );
    }

    #[test]
    fn combat_blitz_allows_path_through_empty_enemy() {
        const TANK: u16 = 0;
        let game_config = GameConfigBuilder::new("blitz-search")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_TANK])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE), Territory::land(2, BLUE)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, TANK, 1))])
            .expect_build("blitz-search");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, TANK, 1);
        let other = no_moves();

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove, &other);
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(2)]);
        assert_eq!(
            shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack, TurnPhase::CombatMove, &other),
            Some(vec![TerritoryId::new(0), TerritoryId::new(1), TerritoryId::new(2)])
        );
    }

    #[test]
    fn noncombat_rejects_blitz_intermediate() {
        const TANK: u16 = 0;
        let game_config = GameConfigBuilder::new("no-blitz-ncm")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_TANK])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE), Territory::land(2, BLUE)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, TANK, 1))])
            .expect_build("no-blitz-ncm");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, TANK, 1);
        let other = no_moves();

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove, &other);
        assert!(dests.is_empty());
    }

    #[test]
    fn fuel_limits_air_reach() {
        let game_config = GameConfigBuilder::new("fuel-search")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_FIGHTER])
            .catalog_territories(vec![
                Territory::land(1, RED),
                Territory::land(1, RED),
                Territory::land(1, RED),
                Territory::land(1, RED),
            ])
            .edges([(0u16, 1u16), (1u16, 2u16), (2u16, 3u16)])
            .stacks([(0u16, wire_stack_aircraft(RED, 0u16, 1, 2))])
            .expect_build("fuel-search");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = aircraft_from_wire(&catalogs, RED, 0, 1, 2);
        let other = no_moves();

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove, &other);
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(2)]);
        assert!(
            shortest_travel_path(
                &state,
                board,
                TerritoryId::new(0),
                TerritoryId::new(3),
                &stack,
                TurnPhase::NoncombatMove,
                &other
            )
            .is_none()
        );
    }

    #[test]
    fn combat_vs_noncombat_destination_filtering() {
        let game_config = GameConfigBuilder::new("phase-dest")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE)])
            .edges([(0u16, 1u16)])
            .stacks([(0u16, wire_stack_new(RED, 0u16, 1))])
            .expect_build("phase-dest");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, 0, 1);
        let other = no_moves();

        let combat = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove, &other);
        assert_eq!(combat, vec![TerritoryId::new(1)]);

        let noncombat = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove, &other);
        assert!(noncombat.is_empty());
    }

    #[test]
    fn combat_friendly_destination_only_when_escaping_hostile_origin() {
        const DESTROYER: u16 = 0;
        let game_config = GameConfigBuilder::new("escape-search")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_DESTROYER])
            .catalog_territories(vec![Territory::sea(), Territory::sea()])
            .edges([(0u16, 1u16)])
            .stacks([(0u16, wire_stack_new(RED, DESTROYER, 1)), (0u16, wire_stack_new(BLUE, DESTROYER, 1))])
            .expect_build("escape-search");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, DESTROYER, 1);
        let other = no_moves();

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove, &other);
        assert_eq!(dests, vec![TerritoryId::new(1)]);
    }

    #[test]
    fn impassable_blocks_path_and_destination() {
        let game_config = GameConfigBuilder::new("impassable-search")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units(vec![Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, [])])
            .catalog_territories(vec![
                Territory::land(1, RED),
                Territory::land_neutral(0).with_trait(TerritoryTrait::Impassable).with_trait(TerritoryTrait::Neutral),
                Territory::land(1, RED),
            ])
            .edges([(0u16, 1u16), (1u16, 2u16), (0u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, 0u16, 1))])
            .expect_build("impassable-search");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, 0, 1);
        let other = no_moves();

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove, &other);
        assert_eq!(dests, vec![TerritoryId::new(2)]);
        assert_eq!(
            shortest_travel_path(
                &state,
                board,
                TerritoryId::new(0),
                TerritoryId::new(2),
                &stack,
                TurnPhase::NoncombatMove,
                &other
            ),
            Some(vec![TerritoryId::new(0), TerritoryId::new(2)])
        );
        assert!(
            shortest_travel_path(
                &state,
                board,
                TerritoryId::new(0),
                TerritoryId::new(1),
                &stack,
                TurnPhase::NoncombatMove,
                &other
            )
            .is_none()
        );
    }

    #[test]
    fn aaa_has_no_combat_destinations() {
        const AAA: u16 = 0;
        let game_config = GameConfigBuilder::new("aaa-search")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_AAA])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE)])
            .edges([(0u16, 1u16)])
            .stacks([(0u16, wire_stack_new(RED, AAA, 1))])
            .expect_build("aaa-search");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, AAA, 1);
        let other = no_moves();

        assert!(legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove, &other).is_empty());
    }

    #[test]
    fn unsupported_phase_returns_empty() {
        let game_config = three_friendly_land();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, 0, 1);
        let other = no_moves();

        assert!(legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::Purchase, &other).is_empty());
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(1), &stack, TurnPhase::Purchase, &other).is_none());
    }

    #[test]
    fn empty_hostile_ic_is_sbr_dest_not_assault() {
        use crate::domain::catalog::test::{BOMBER, HOME_A, HOME_B};
        use crate::domain::ruleset::test::sbr_config;

        let game_config = sbr_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, BOMBER, 1);
        let other = no_moves();

        assert!(legal_travel_destinations(&state, board, TerritoryId::new(HOME_A), &stack, TurnPhase::CombatMove, &other).is_empty());
        assert_eq!(
            legal_strategic_bombing_destinations(&state, board, TerritoryId::new(HOME_A), &stack, &other, false),
            vec![TerritoryId::new(HOME_B)]
        );
        // Topology-generic shortest path reaches the SBR target; assault legal list stays empty.
        assert_eq!(
            shortest_travel_path(
                &state,
                board,
                TerritoryId::new(HOME_A),
                TerritoryId::new(HOME_B),
                &stack,
                TurnPhase::CombatMove,
                &other
            ),
            Some(vec![TerritoryId::new(HOME_A), TerritoryId::new(HOME_B)])
        );
    }

    #[test]
    fn occupied_hostile_ic_is_both_assault_and_sbr() {
        use crate::domain::catalog::test::{BOMBER, HOME_A, HOME_B};
        use crate::domain::ruleset::test::split_bomber_config;

        let game_config = split_bomber_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, BOMBER, 1);
        let other = no_moves();

        assert_eq!(
            legal_travel_destinations(&state, board, TerritoryId::new(HOME_A), &stack, TurnPhase::CombatMove, &other),
            vec![TerritoryId::new(HOME_B)]
        );
        assert_eq!(
            legal_strategic_bombing_destinations(&state, board, TerritoryId::new(HOME_A), &stack, &other, false),
            vec![TerritoryId::new(HOME_B)]
        );
    }

    #[test]
    fn fighter_has_no_sbr_destinations() {
        use crate::domain::ruleset::test::air_fuel_empty_enemy_b_config;

        let game_config = air_fuel_empty_enemy_b_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = aircraft_from_wire(&catalogs, RED, 0, 1, 4);
        let other = no_moves();

        assert!(legal_strategic_bombing_destinations(&state, board, TerritoryId::new(0), &stack, &other, false).is_empty());
    }

    #[test]
    fn sbr_path_respects_fuel_budget() {
        use crate::domain::catalog::test::UNIT_BOMBER;
        use crate::domain::structure::test::industrial_complex;

        const BOMBER_UNIT: u16 = 0;
        let game_config = GameConfigBuilder::new("sbr-fuel")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_BOMBER])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE), Territory::land(2, BLUE)])
            .catalog_structures(vec![industrial_complex()])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_aircraft(RED, BOMBER_UNIT, 1, 1))])
            .structure_placements([(2u16, 0u16)])
            .expect_build("sbr-fuel");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = aircraft_from_wire(&catalogs, RED, BOMBER_UNIT, 1, 1);
        let other = no_moves();

        // Adjacent empty hostile has no IC; two-hop IC needs 2 fuel to reach.
        assert!(legal_strategic_bombing_destinations(&state, board, TerritoryId::new(0), &stack, &other, false).is_empty());
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack, TurnPhase::CombatMove, &other).is_none());

        // Fuel 2 reaches the IC but leaves no reserve to return to ally land — excluded.
        let no_reserve = aircraft_from_wire(&catalogs, RED, BOMBER_UNIT, 1, 2);
        assert!(legal_strategic_bombing_destinations(&state, board, TerritoryId::new(0), &no_reserve, &other, false).is_empty());
        assert!(
            shortest_travel_path(
                &state,
                board,
                TerritoryId::new(0),
                TerritoryId::new(2),
                &no_reserve,
                TurnPhase::CombatMove,
                &other
            )
            .is_none()
        );

        // Fuel 4: 2 hops out, 2 back to origin landing.
        let fueled = aircraft_from_wire(&catalogs, RED, BOMBER_UNIT, 1, 4);
        assert_eq!(
            legal_strategic_bombing_destinations(&state, board, TerritoryId::new(0), &fueled, &other, false),
            vec![TerritoryId::new(2)]
        );
        assert_eq!(
            shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &fueled, TurnPhase::CombatMove, &other),
            Some(vec![TerritoryId::new(0), TerritoryId::new(1), TerritoryId::new(2)])
        );
    }

    #[test]
    fn combat_air_excludes_dest_with_no_landing_reserve() {
        use crate::domain::catalog::test::HOME_C;
        use crate::domain::ruleset::test::air_assault_linear_config;

        let game_config = air_assault_linear_config(2);
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = aircraft_from_wire(&catalogs, RED, 0, 1, 2);
        let other = no_moves();

        // Path burns all fuel into enemy land with no landing reserve.
        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove, &other);
        assert!(!dests.contains(&TerritoryId::new(HOME_C)));
        assert!(
            shortest_travel_path(
                &state,
                board,
                TerritoryId::new(0),
                TerritoryId::new(HOME_C),
                &stack,
                TurnPhase::CombatMove,
                &other
            )
            .is_none()
        );
    }

    #[test]
    fn noncombat_air_excludes_empty_sea_keeps_ally_land() {
        let game_config = GameConfigBuilder::new("ncm-air-sea")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_FIGHTER])
            .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_aircraft(RED, 0u16, 1, 4))])
            .expect_build("ncm-air-sea");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = aircraft_from_wire(&catalogs, RED, 0, 1, 4);
        let other = no_moves();

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove, &other);
        assert!(!dests.contains(&TerritoryId::new(1)), "empty sea is not a landing");
        assert!(dests.contains(&TerritoryId::new(2)), "ally land is a landing");
    }
}

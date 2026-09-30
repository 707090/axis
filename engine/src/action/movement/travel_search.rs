//! Travel-only reachability and shortest-path search.
//!
//! Reuses domain, canal, passability, and phase-destination predicates from
//! [`super::path`] so search stays aligned with submit-time validation.
//! Load/unload and air combat landing across a move batch are out of scope.

use super::path::{check_canal_edge, check_domain_on_territory, check_territory_passable, is_valid_travel_destination, travel_budget};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, TerritoryDef, TerritoryId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::UnitStack;
use crate::domain::state::GameState;
use crate::domain::structure::{PlacedStructures, has_bombing_target};
use crate::domain::territory_status;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// Whether combat-move search may blitz through empty hostile intermediates.
fn allow_blitz(phase: TurnPhase) -> bool {
    matches!(phase, TurnPhase::CombatMove)
}

fn search_supported(phase: TurnPhase, stack: &UnitStack<'_>) -> bool {
    match phase {
        TurnPhase::CombatMove => !stack.unit.has_ability(UnitAbilityTag::AntiAircraft),
        TurnPhase::NoncombatMove => true,
        TurnPhase::StrandedAircraftLanding => stack.unit.domain == UnitDomain::Air,
        _ => false,
    }
}

/// Destination filter matching [`super::combat::plan_strategic_bombing_moves`].
fn is_valid_strategic_bombing_destination(
    control: &BTreeMap<TerritoryDef<'_>, PowerDef<'_>>,
    structures: &PlacedStructures<'_>,
    dest: TerritoryDef<'_>,
    stack: &UnitStack<'_>,
    escorts_allowed: bool,
) -> bool {
    let is_bomber = stack.unit.has_ability(UnitAbilityTag::StrategicBomber);
    let is_escort = escorts_allowed && stack.unit.has_ability(UnitAbilityTag::BomberEscort);
    if !is_bomber && !is_escort {
        return false;
    }
    if dest.kind != TerritoryKind::Land {
        return false;
    }
    // Land hostility is control-only.
    if !territory_status::owner(control, dest.id).is_some_and(|owner| owner.alliance != stack.power.alliance) {
        return false;
    }
    let Some(placement) = structures.get(&dest.id).copied() else {
        return false;
    };
    has_bombing_target(placement)
}

/// BFS over legal Travel edges within the stack's hop budget.
///
/// Returns `(legal_destinations, parent)` where `parent[id]` is the previous
/// territory on a shortest path from `origin` (origin itself is absent).
/// `is_destination` decides which reachable territories count as destinations.
fn bfs_travel<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    origin: TerritoryId,
    stack: &UnitStack<'a>,
    phase: TurnPhase,
    is_destination: impl Fn(TerritoryDef<'_>) -> bool,
) -> (Vec<TerritoryId>, HashMap<TerritoryId, TerritoryId>) {
    let mut destinations = Vec::new();
    let mut parent: HashMap<TerritoryId, TerritoryId> = HashMap::new();

    if !search_supported(phase, stack) || !board.has_territory(origin) {
        return (destinations, parent);
    }

    let origin_def = board.territory(origin);
    if check_domain_on_territory(stack.unit, origin_def).is_err() {
        return (destinations, parent);
    }

    let budget = travel_budget(stack);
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
        for &next_def in board.neighbors(current) {
            let next = next_def.id;
            if visited.contains(&next) {
                continue;
            }
            if check_domain_on_territory(stack.unit, next_def).is_err() {
                continue;
            }
            if check_canal_edge(&state.turn_history, board, current, next, stack.unit, stack.power).is_err() {
                continue;
            }

            visited.insert(next);
            parent.insert(next, current);

            if is_destination(next_def) {
                destinations.push(next);
            }

            // Expand only through territories that would be valid intermediates.
            if check_territory_passable(state, next_def, stack.power, stack.unit, blitz).is_ok() {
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
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    origin: TerritoryId,
    stack: &UnitStack<'a>,
    phase: TurnPhase,
) -> (Vec<TerritoryId>, HashMap<TerritoryId, TerritoryId>) {
    let origin_def = if board.has_territory(origin) {
        board.territory(origin)
    } else {
        return (Vec::new(), HashMap::new());
    };
    bfs_travel(state, board, origin, stack, phase, |dest| {
        is_valid_travel_destination(state, origin_def, dest, stack, phase, false)
    })
}

fn bfs_strategic_bombing_travel<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    origin: TerritoryId,
    stack: &UnitStack<'a>,
) -> (Vec<TerritoryId>, HashMap<TerritoryId, TerritoryId>) {
    let escorts_allowed = state.sbr_escorts_interceptors;
    let is_bomber = stack.unit.has_ability(UnitAbilityTag::StrategicBomber);
    let is_escort = escorts_allowed && stack.unit.has_ability(UnitAbilityTag::BomberEscort);
    if !is_bomber && !is_escort {
        return (Vec::new(), HashMap::new());
    }
    bfs_travel(state, board, origin, stack, TurnPhase::CombatMove, |dest| {
        is_valid_strategic_bombing_destination(&state.control, &state.structures, dest, stack, escorts_allowed)
    })
}

/// Territories reachable by Travel-only paths that are valid destinations for `phase`.
///
/// Does not include `origin`. Order is BFS discovery order (shortest distance first).
/// Air combat landing feasibility across a full move batch is not checked here.
pub fn legal_travel_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    origin: TerritoryId,
    stack: &UnitStack<'a>,
    phase: TurnPhase,
) -> Vec<TerritoryId> {
    bfs_assault_travel(state, board, origin, stack, phase).0
}

/// Shortest Travel-only path from `origin` to `destination`, including `origin`.
///
/// Returns `None` when unreachable, when `destination == origin`, or when the
/// destination is not a valid phase destination. Client Travel hops are `path[1..]`.
pub fn shortest_travel_path<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    origin: TerritoryId,
    destination: TerritoryId,
    stack: &UnitStack<'a>,
    phase: TurnPhase,
) -> Option<Vec<TerritoryId>> {
    if destination == origin || !board.has_territory(destination) {
        return None;
    }
    let origin_def = board.territory(origin);
    let dest_def = board.territory(destination);
    if !is_valid_travel_destination(state, origin_def, dest_def, stack, phase, false) {
        return None;
    }
    let (_, parent) = bfs_assault_travel(state, board, origin, stack, phase);
    reconstruct_path(origin, destination, &parent)
}

/// Hostile bombing-target lands reachable as Combat Move strategic bombing destinations.
///
/// Empty for non-bombers. Does not include `origin`. Air landing across a batch is not checked.
pub fn legal_strategic_bombing_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    origin: TerritoryId,
    stack: &UnitStack<'a>,
) -> Vec<TerritoryId> {
    bfs_strategic_bombing_travel(state, board, origin, stack).0
}

/// Shortest Travel path from `origin` to an SBR destination, including `origin`.
///
/// Returns `None` when unreachable, when `destination == origin`, or when the
/// destination is not a valid strategic bombing target. Client Travel hops are `path[1..]`.
pub fn shortest_strategic_bombing_path<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    origin: TerritoryId,
    destination: TerritoryId,
    stack: &UnitStack<'a>,
) -> Option<Vec<TerritoryId>> {
    if destination == origin || !board.has_territory(destination) {
        return None;
    }
    let dest_def = board.territory(destination);
    if !is_valid_strategic_bombing_destination(&state.control, &state.structures, dest_def, stack, state.sbr_escorts_interceptors) {
        return None;
    }
    let (_, parent) = bfs_strategic_bombing_travel(state, board, origin, stack);
    reconstruct_path(origin, destination, &parent)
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

    fn stack_from_wire<'a>(catalogs: &'a crate::domain::catalog::Catalogs, power: u16, unit: u16, count: u16) -> UnitStack<'a> {
        UnitStack::from_wire(&catalogs, &wire_stack_new(power, unit, count)).expect("stack")
    }

    fn aircraft_from_wire<'a>(catalogs: &'a crate::domain::catalog::Catalogs, power: u16, unit: u16, count: u16, fuel: u16) -> UnitStack<'a> {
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

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(2)]);

        let path = shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack, TurnPhase::NoncombatMove);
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

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert_eq!(dests, vec![TerritoryId::new(1)]);
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack, TurnPhase::NoncombatMove,).is_none());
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

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert!(dests.is_empty());
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(1), &stack, TurnPhase::NoncombatMove,).is_none());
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

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert_eq!(dests, vec![TerritoryId::new(1)]);
        assert_eq!(
            shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(1), &stack, TurnPhase::NoncombatMove,),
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

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove);
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(2)]);
        assert_eq!(
            shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack, TurnPhase::CombatMove,),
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

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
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

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(2)]);
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(3), &stack, TurnPhase::NoncombatMove,).is_none());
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

        let combat = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove);
        assert_eq!(combat, vec![TerritoryId::new(1)]);

        let noncombat = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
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

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove);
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

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert_eq!(dests, vec![TerritoryId::new(2)]);
        assert_eq!(
            shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack, TurnPhase::NoncombatMove,),
            Some(vec![TerritoryId::new(0), TerritoryId::new(2)])
        );
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(1), &stack, TurnPhase::NoncombatMove,).is_none());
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

        assert!(legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove).is_empty());
    }

    #[test]
    fn unsupported_phase_returns_empty() {
        let game_config = three_friendly_land();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = stack_from_wire(&catalogs, RED, 0, 1);

        assert!(legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::Purchase).is_empty());
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(1), &stack, TurnPhase::Purchase,).is_none());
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

        assert!(legal_travel_destinations(&state, board, TerritoryId::new(HOME_A), &stack, TurnPhase::CombatMove).is_empty());
        assert_eq!(
            legal_strategic_bombing_destinations(&state, board, TerritoryId::new(HOME_A), &stack),
            vec![TerritoryId::new(HOME_B)]
        );
        assert_eq!(
            shortest_strategic_bombing_path(&state, board, TerritoryId::new(HOME_A), TerritoryId::new(HOME_B), &stack),
            Some(vec![TerritoryId::new(HOME_A), TerritoryId::new(HOME_B)])
        );
        assert!(shortest_travel_path(&state, board, TerritoryId::new(HOME_A), TerritoryId::new(HOME_B), &stack, TurnPhase::CombatMove).is_none());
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

        assert_eq!(
            legal_travel_destinations(&state, board, TerritoryId::new(HOME_A), &stack, TurnPhase::CombatMove),
            vec![TerritoryId::new(HOME_B)]
        );
        assert_eq!(
            legal_strategic_bombing_destinations(&state, board, TerritoryId::new(HOME_A), &stack),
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

        assert!(legal_strategic_bombing_destinations(&state, board, TerritoryId::new(0), &stack).is_empty());
        assert!(shortest_strategic_bombing_path(&state, board, TerritoryId::new(0), TerritoryId::new(1), &stack).is_none());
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

        // Adjacent empty hostile has no IC; two-hop IC needs 2 fuel.
        assert!(legal_strategic_bombing_destinations(&state, board, TerritoryId::new(0), &stack).is_empty());
        assert!(shortest_strategic_bombing_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack).is_none());

        let fueled = aircraft_from_wire(&catalogs, RED, BOMBER_UNIT, 1, 2);
        assert_eq!(
            legal_strategic_bombing_destinations(&state, board, TerritoryId::new(0), &fueled),
            vec![TerritoryId::new(2)]
        );
        assert_eq!(
            shortest_strategic_bombing_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &fueled),
            Some(vec![TerritoryId::new(0), TerritoryId::new(1), TerritoryId::new(2)])
        );
    }
}

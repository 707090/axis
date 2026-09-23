//! Travel-only reachability and shortest-path search.
//!
//! Reuses domain, canal, passability, and phase-destination predicates from
//! [`super::path`] so search stays aligned with submit-time validation.
//! Load/unload and air combat landing across a move batch are out of scope.

use super::path::{check_canal_edge, check_domain_on_territory, check_territory_passable, is_blitzable_territory, is_valid_travel_destination, travel_budget};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{TerritoryDef, TerritoryId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::UnitStack;
use crate::domain::state::GameState;
use crate::domain::structure::has_bombing_target;

use std::collections::{HashMap, HashSet, VecDeque};

/// Whether combat-move search may blitz through empty hostile intermediates.
fn allow_blitz(phase: TurnPhase) -> bool {
    matches!(phase, TurnPhase::CombatMove)
}

fn search_supported(phase: TurnPhase, stack: &UnitStack<'_>) -> bool {
    match phase {
        TurnPhase::CombatMove => !stack.unit.has_ability(UnitAbilityTag::AntiAircraft),
        TurnPhase::NoncombatMove => true,
        _ => false,
    }
}

/// Destination filter matching [`super::combat::plan_strategic_bombing_moves`].
fn is_valid_strategic_bombing_destination(state: &GameState<'_>, dest: TerritoryDef<'_>, stack: &UnitStack<'_>) -> bool {
    if !stack.unit.has_ability(UnitAbilityTag::StrategicBomber) {
        return false;
    }
    if dest.kind != TerritoryKind::Land {
        return false;
    }
    if !state.is_territory_hostile(dest, stack.power) {
        return false;
    }
    let Some(placement) = state.structure_at(dest.id) else {
        return false;
    };
    has_bombing_target(placement)
}

/// Whether the path from `origin` to `last_intermediate` (inclusive) includes a blitz hop.
fn path_via_blitz(
    state: &GameState<'_>,
    board: &BoardTopology<'_>,
    origin: TerritoryId,
    last_intermediate: TerritoryId,
    parent: &HashMap<TerritoryId, TerritoryId>,
    stack: &UnitStack<'_>,
) -> bool {
    if last_intermediate == origin {
        return false;
    }
    let mut cursor = last_intermediate;
    loop {
        let def = board.territory(cursor);
        if is_blitzable_territory(state, def, stack.power, stack.unit) {
            return true;
        }
        if cursor == origin {
            return false;
        }
        cursor = match parent.get(&cursor) {
            Some(&prev) => prev,
            None => return false,
        };
    }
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
    is_destination: impl Fn(TerritoryDef<'_>, TerritoryId, &HashMap<TerritoryId, TerritoryId>) -> bool,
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
                // Blitz may end back at the origin (rulebook page 24). Require a blitz hop so
                // combat-escape (hostile origin) does not list origin as a destination.
                if next == origin
                    && path_via_blitz(state, board, origin, current, &parent, stack)
                    && is_destination(next_def, current, &parent)
                    && !destinations.contains(&origin)
                {
                    parent.insert(origin, current);
                    destinations.push(origin);
                }
                continue;
            }
            if check_domain_on_territory(stack.unit, next_def).is_err() {
                continue;
            }
            if check_canal_edge(state, board, current, next, stack.unit, stack.power).is_err() {
                continue;
            }

            visited.insert(next);
            parent.insert(next, current);

            if is_destination(next_def, current, &parent) {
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
        // Blitz return: `parent[origin]` is the last intermediate before hopping home.
        let mut path = vec![origin];
        let mut cursor = *parent.get(&origin)?;
        path.push(cursor);
        while cursor != origin {
            cursor = *parent.get(&cursor)?;
            path.push(cursor);
            if path.len() > parent.len() + 2 {
                return None;
            }
        }
        path.reverse();
        return Some(path);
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
    bfs_travel(state, board, origin, stack, phase, |dest, last_intermediate, parent| {
        let via_blitz = path_via_blitz(state, board, origin, last_intermediate, parent, stack);
        is_valid_travel_destination(state, origin_def, dest, stack, phase, via_blitz)
    })
}

fn bfs_strategic_bombing_travel<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    origin: TerritoryId,
    stack: &UnitStack<'a>,
) -> (Vec<TerritoryId>, HashMap<TerritoryId, TerritoryId>) {
    if !stack.unit.has_ability(UnitAbilityTag::StrategicBomber) {
        return (Vec::new(), HashMap::new());
    }
    bfs_travel(state, board, origin, stack, TurnPhase::CombatMove, |dest, _, _| {
        is_valid_strategic_bombing_destination(state, dest, stack)
    })
}

/// Territories reachable by Travel-only paths that are valid destinations for `phase`.
///
/// Usually excludes `origin`; Combat Move blitz may include `origin` when ending back home.
/// Order is BFS discovery order (shortest distance first).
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
/// Returns `None` when unreachable or when the destination is not a valid phase destination.
/// `destination == origin` is allowed for a Combat Move blitz that returns home.
/// Client Travel hops are `path[1..]`.
pub fn shortest_travel_path<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    origin: TerritoryId,
    destination: TerritoryId,
    stack: &UnitStack<'a>,
    phase: TurnPhase,
) -> Option<Vec<TerritoryId>> {
    if !board.has_territory(destination) {
        return None;
    }
    let (destinations, parent) = bfs_assault_travel(state, board, origin, stack, phase);
    if !destinations.contains(&destination) {
        return None;
    }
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
    if !is_valid_strategic_bombing_destination(state, dest_def, stack) {
        return None;
    }
    let (_, parent) = bfs_strategic_bombing_travel(state, board, origin, stack);
    reconstruct_path(origin, destination, &parent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::{wire_stack_aircraft, wire_stack_new};
    use crate::domain::api::loaded::LoadedRuleset;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, TerritoryTrait, Unit, UnitDomain};
    use crate::domain::catalog::CatalogResolved;
    use crate::domain::phase::TurnPhase;
    use crate::domain::stack::UnitStack;
    use crate::domain::state::GameState;
    use crate::test_support::ids::{BLUE, RED};
    use crate::test_support::{
        UNIT_AAA, UNIT_DESTROYER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_TANK, alliances_axis, alliances_axis_allies, powers_red, powers_red_blue,
    };

    fn stack_from_wire<'a>(catalogs: &'a crate::domain::catalog::Catalogs, power: u16, unit: u16, count: u16) -> UnitStack<'a> {
        UnitStack::from_wire(&catalogs, &wire_stack_new(power, unit, count)).expect("stack")
    }

    fn aircraft_from_wire<'a>(catalogs: &'a crate::domain::catalog::Catalogs, power: u16, unit: u16, count: u16, fuel: u16) -> UnitStack<'a> {
        UnitStack::from_wire(&catalogs, &wire_stack_aircraft(power, unit, count, fuel)).expect("aircraft")
    }

    fn three_friendly_land() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "three-friendly",
            alliances_axis(),
            powers_red(),
            vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, [])],
            vec![Territory::land("A", 1, RED), Territory::land("B", 1, RED), Territory::land("C", 1, RED)],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, 0u16, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("three-friendly")
    }

    #[test]
    fn noncombat_multi_hop_land_destinations_and_path() {
        let loaded = three_friendly_land();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, 0, 1);

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(2)]);

        let path = shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack, TurnPhase::NoncombatMove);
        assert_eq!(path, Some(vec![TerritoryId::new(0), TerritoryId::new(1), TerritoryId::new(2)]));
    }

    #[test]
    fn movement_limit_blocks_third_hop() {
        let loaded = LoadedRuleset::from_parts(
            "movement-1",
            alliances_axis(),
            powers_red(),
            vec![UNIT_INFANTRY.clone()],
            vec![Territory::land("A", 1, RED), Territory::land("B", 1, RED), Territory::land("C", 1, RED)],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, 0u16, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("movement-1");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, 0, 1);

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert_eq!(dests, vec![TerritoryId::new(1)]);
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack, TurnPhase::NoncombatMove,).is_none());
    }

    #[test]
    fn canal_block_excludes_destinations() {
        let loaded = crate::test_support::RulesetBuilder::new("canal-search")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .sea("West Sea")
            .sea("East Sea")
            .land("Bank", 1, BLUE)
            .edges([(0, 1), (0, 2), (1, 2)])
            .unit(&UNIT_DESTROYER)
            .stack(0, wire_stack_new(RED, 0u16, 1))
            .canal("Test Canal", (0, 1), [2])
            .expect_build("canal-search");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, 0, 1);

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert!(dests.is_empty());
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(1), &stack, TurnPhase::NoncombatMove,).is_none());
    }

    #[test]
    fn friendly_canal_allows_sea_path() {
        let loaded = crate::test_support::RulesetBuilder::new("canal-open")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .sea("West Sea")
            .sea("East Sea")
            .land("Bank", 1, RED)
            .edges([(0, 1), (0, 2), (1, 2)])
            .unit(&UNIT_DESTROYER)
            .stack(0, wire_stack_new(RED, 0u16, 1))
            .canal("Test Canal", (0, 1), [2])
            .expect_build("canal-open");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, 0, 1);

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
        let loaded = LoadedRuleset::from_parts(
            "blitz-search",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_TANK.clone()],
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
        .expect("blitz-search");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, TANK, 1);

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove);
        // Hostile B, hostile C via blitz, and origin return via blitz.
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(0), TerritoryId::new(2)]);
        assert_eq!(
            shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack, TurnPhase::CombatMove,),
            Some(vec![TerritoryId::new(0), TerritoryId::new(1), TerritoryId::new(2)])
        );
        assert_eq!(
            shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(0), &stack, TurnPhase::CombatMove,),
            Some(vec![TerritoryId::new(0), TerritoryId::new(1), TerritoryId::new(0)])
        );
    }

    #[test]
    fn combat_blitz_allows_friendly_end_and_origin_return() {
        const TANK: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "blitz-friendly-search",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_TANK.clone()],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Enemy B", 2, BLUE),
                Territory::land("Home C", 2, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, TANK, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("blitz-friendly-search");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, TANK, 1);

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove);
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(0), TerritoryId::new(2)]);
        assert_eq!(
            shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack, TurnPhase::CombatMove,),
            Some(vec![TerritoryId::new(0), TerritoryId::new(1), TerritoryId::new(2)])
        );
    }

    #[test]
    fn noncombat_rejects_blitz_intermediate() {
        const TANK: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "no-blitz-ncm",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_TANK.clone()],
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
        .expect("no-blitz-ncm");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, TANK, 1);

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert!(dests.is_empty());
    }

    #[test]
    fn fuel_limits_air_reach() {
        let loaded = LoadedRuleset::from_parts(
            "fuel-search",
            alliances_axis(),
            powers_red(),
            vec![UNIT_FIGHTER.clone()],
            vec![
                Territory::land("A", 1, RED),
                Territory::land("B", 1, RED),
                Territory::land("C", 1, RED),
                Territory::land("D", 1, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16), (2u16, 3u16)],
            vec![(0u16, wire_stack_aircraft(RED, 0u16, 1, 2))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("fuel-search");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = aircraft_from_wire(catalogs, RED, 0, 1, 2);

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(2)]);
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(3), &stack, TurnPhase::NoncombatMove,).is_none());
    }

    #[test]
    fn combat_vs_noncombat_destination_filtering() {
        let loaded = LoadedRuleset::from_parts(
            "phase-dest",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_INFANTRY.clone()],
            vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
            vec![],
            vec![(0u16, 1u16)],
            vec![(0u16, wire_stack_new(RED, 0u16, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("phase-dest");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, 0, 1);

        let combat = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove);
        assert_eq!(combat, vec![TerritoryId::new(1)]);

        let noncombat = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::NoncombatMove);
        assert!(noncombat.is_empty());
    }

    #[test]
    fn combat_friendly_destination_only_when_escaping_hostile_origin() {
        const DESTROYER: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "escape-search",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_DESTROYER.clone()],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(0u16, 1u16)],
            vec![(0u16, wire_stack_new(RED, DESTROYER, 1)), (0u16, wire_stack_new(BLUE, DESTROYER, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("escape-search");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, DESTROYER, 1);

        let dests = legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove);
        assert_eq!(dests, vec![TerritoryId::new(1)]);
    }

    #[test]
    fn impassable_blocks_path_and_destination() {
        let loaded = LoadedRuleset::from_parts(
            "impassable-search",
            alliances_axis(),
            powers_red(),
            vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, [])],
            vec![
                Territory::land("A", 1, RED),
                Territory::land_neutral("Neutral", 0).with_trait(TerritoryTrait::Impassable).with_trait(TerritoryTrait::Neutral),
                Territory::land("C", 1, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16), (0u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, 0u16, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("impassable-search");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, 0, 1);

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
        let loaded = LoadedRuleset::from_parts(
            "aaa-search",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_AAA.clone()],
            vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
            vec![],
            vec![(0u16, 1u16)],
            vec![(0u16, wire_stack_new(RED, AAA, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("aaa-search");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, AAA, 1);

        assert!(legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::CombatMove).is_empty());
    }

    #[test]
    fn unsupported_phase_returns_empty() {
        let loaded = three_friendly_land();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, 0, 1);

        assert!(legal_travel_destinations(&state, board, TerritoryId::new(0), &stack, TurnPhase::Purchase).is_empty());
        assert!(shortest_travel_path(&state, board, TerritoryId::new(0), TerritoryId::new(1), &stack, TurnPhase::Purchase,).is_none());
    }

    #[test]
    fn empty_hostile_ic_is_sbr_dest_not_assault() {
        use crate::test_support::ids::{BOMBER, HOME_A, HOME_B};
        use crate::test_support::sbr_ruleset;

        let loaded = sbr_ruleset();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, BOMBER, 1);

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
        use crate::test_support::ids::{BOMBER, HOME_A, HOME_B};
        use crate::test_support::split_bomber_ruleset;

        let loaded = split_bomber_ruleset();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = stack_from_wire(catalogs, RED, BOMBER, 1);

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
        use crate::test_support::air_fuel_empty_enemy_b_loaded;

        let loaded = air_fuel_empty_enemy_b_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = aircraft_from_wire(catalogs, RED, 0, 1, 4);

        assert!(legal_strategic_bombing_destinations(&state, board, TerritoryId::new(0), &stack).is_empty());
        assert!(shortest_strategic_bombing_path(&state, board, TerritoryId::new(0), TerritoryId::new(1), &stack).is_none());
    }

    #[test]
    fn sbr_path_respects_fuel_budget() {
        use crate::test_support::{UNIT_BOMBER, industrial_complex};

        const BOMBER_UNIT: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "sbr-fuel",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_BOMBER.clone()],
            vec![Territory::land("A", 2, RED), Territory::land("B", 2, BLUE), Territory::land("C", 2, BLUE)],
            vec![industrial_complex()],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_aircraft(RED, BOMBER_UNIT, 1, 1))],
            vec![(2u16, 0u16)],
        )
        .expect("sbr-fuel");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_loaded(catalogs, &ruleset);
        let stack = aircraft_from_wire(catalogs, RED, BOMBER_UNIT, 1, 1);

        // Adjacent empty hostile has no IC; two-hop IC needs 2 fuel.
        assert!(legal_strategic_bombing_destinations(&state, board, TerritoryId::new(0), &stack).is_empty());
        assert!(shortest_strategic_bombing_path(&state, board, TerritoryId::new(0), TerritoryId::new(2), &stack).is_none());

        let fueled = aircraft_from_wire(catalogs, RED, BOMBER_UNIT, 1, 2);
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

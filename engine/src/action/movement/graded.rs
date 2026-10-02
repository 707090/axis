//! Graded travel / load / unload destinations for tentative move UI.
//!
//! Candidates are classified by extending a search seed with a path suffix and running
//! per-move `plan_*_order` validators (no batch error laundering). Results bucket by nested
//! [`NeedsContinuation`] / [`NeedsCompanion`] on [`MovementError`].

use super::combat::plan_combat_move_order;
use super::error::{MovementError, NeedsContinuation};
use super::load::{legal_load_destinations, legal_unload_destinations};
use super::noncombat::plan_noncombat_move_order;
use super::path::{check_canal_edge, check_domain_on_territory, check_territory_passable, travel_budget};
use super::stranded::plan_stranded_move_order;
use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{TerritoryDef, TerritoryId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardLayer, MoveAction, UnitMove, UnitMoves, UnitStack, UnitStacks};
use crate::domain::state::GameState;

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

/// Carrier hold after applying Load/Unload steps on `seed.path` (tip stack for load/unload search).
fn stack_after_path<'a>(seed: &UnitMove<'a>) -> UnitStack<'a> {
    let mut stack = seed.stack.clone();
    if stack.abilities.cargo.is_none() {
        return stack;
    }
    let mut cargo = stack.abilities.cargo.take().unwrap_or_else(UnitStacks::new);
    for step in seed.path() {
        match step {
            MoveAction::Load { cargo: incoming, .. } => cargo.merge(incoming.clone()),
            MoveAction::Unload(_) => cargo = UnitStacks::new(),
            MoveAction::Travel(_) => {}
        }
    }
    stack.abilities.cargo = Some(cargo);
    stack
}

/// One path suffix that failed plan with a resolvable grade (continuation or companion).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GradedDestinationError<'a> {
    /// Suffix to append onto the search seed’s existing path.
    pub path: Vec<MoveAction<'a>>,
    pub error: MovementError,
}

/// Destinations bucketed for map highlights and dock status.
///
/// Each entry’s `path` is the **suffix** to append onto the search seed (tip → candidate).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GradedDestinations<'a> {
    pub legal: Vec<Vec<MoveAction<'a>>>,
    pub needs_continuation: Vec<GradedDestinationError<'a>>,
    pub needs_companion: Vec<GradedDestinationError<'a>>,
}

impl<'a> GradedDestinations<'a> {
    fn push_result(&mut self, path: Vec<MoveAction<'a>>, result: Result<(), MovementError>) {
        match result {
            Ok(()) => self.legal.push(path),
            Err(error @ MovementError::NeedsContinuation(_)) => self.needs_continuation.push(GradedDestinationError { path, error }),
            Err(error @ MovementError::NeedsCompanion(_)) => self.needs_companion.push(GradedDestinationError { path, error }),
            Err(_) => {}
        }
    }
}

fn remaining_budget(unit_move: &UnitMove<'_>) -> u16 {
    travel_budget(&unit_move.stack).saturating_sub(unit_move.hops())
}

fn allow_blitz(phase: TurnPhase) -> bool {
    matches!(phase, TurnPhase::CombatMove)
}

/// BFS from `tip` with an explicit hop `budget`, collecting every domain-reachable territory.
fn bfs_candidates_from_tip<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    tip: TerritoryId,
    stack: &UnitStack<'a>,
    phase: TurnPhase,
    budget: u16,
) -> (Vec<TerritoryId>, HashMap<TerritoryId, TerritoryId>) {
    let mut destinations = Vec::new();
    let mut parent: HashMap<TerritoryId, TerritoryId> = HashMap::new();
    if budget == 0 || !board.has_territory(tip) {
        return (destinations, parent);
    }
    if check_domain_on_territory(stack.unit, board.territory(tip)).is_err() {
        return (destinations, parent);
    }
    let blitz = allow_blitz(phase);
    let mut visited = HashSet::from([tip]);
    let mut queue = VecDeque::from([(tip, 0u16)]);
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
            destinations.push(next);
            if check_territory_passable(state, next_def, stack.power, stack.unit, blitz).is_ok() {
                queue.push_back((next, dist + 1));
            }
        }
    }
    (destinations, parent)
}

fn reconstruct_path(tip: TerritoryId, destination: TerritoryId, parent: &HashMap<TerritoryId, TerritoryId>) -> Option<Vec<TerritoryId>> {
    if destination == tip {
        return None;
    }
    let mut path = vec![destination];
    let mut cursor = destination;
    while cursor != tip {
        cursor = *parent.get(&cursor)?;
        path.push(cursor);
    }
    path.reverse();
    Some(path)
}

/// Travel suffix from tip→dest (`tip_to_dest` is tip-first including tip).
fn travel_suffix<'a>(board: &BoardTopology<'a>, tip_to_dest: &[TerritoryId]) -> Vec<MoveAction<'a>> {
    tip_to_dest.iter().skip(1).map(|&id| MoveAction::Travel(board.territory(id))).collect()
}

fn extend_seed_with_suffix<'a>(seed: &UnitMove<'a>, suffix: &[MoveAction<'a>]) -> Result<UnitMove<'a>, MovementError> {
    let mut path = seed.path().to_vec();
    path.extend(suffix.iter().cloned());
    UnitMove::for_search(seed.origin, path, seed.stack.clone(), seed.destination_layer)
}

/// Siblings excluding any draft move for the same origin/stack peel as `seed`.
fn siblings_for_seed<'a>(siblings: &UnitMoves<'a>, seed: &UnitMove<'a>) -> UnitMoves<'a> {
    UnitMoves::new(siblings.moves.iter().filter(|m| !(m.origin.id == seed.origin.id && m.stack.same_identity(&seed.stack))).cloned().collect())
}

fn plan_one<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    phase: TurnPhase,
    unit_move: &UnitMove<'a>,
    other_moves: &UnitMoves<'a>,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> Result<(), MovementError> {
    match phase {
        TurnPhase::CombatMove => plan_combat_move_order(state, board, unit_move, other_moves, disengaged, escorts_allowed),
        TurnPhase::NoncombatMove => plan_noncombat_move_order(state, board, unit_move, other_moves),
        TurnPhase::StrandedAircraftLanding => {
            let power = unit_move.stack.power;
            plan_stranded_move_order(state, board, power, unit_move)
        }
        _ => Err(MovementError::InvalidPath),
    }
}

/// Graded Travel destinations extending `seed` (empty path ⇒ tip at origin).
///
/// `siblings` are other draft moves (not including `seed`). Layer on `seed` selects assault vs SBR.
/// Returned paths are **suffixes** (Travel steps from tip) to append onto `seed.path`.
pub fn graded_travel_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'a>,
    seed: &UnitMove<'a>,
    phase: TurnPhase,
    siblings: &UnitMoves<'a>,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> GradedDestinations<'a> {
    let mut out = GradedDestinations::default();
    if !matches!(phase, TurnPhase::CombatMove | TurnPhase::NoncombatMove | TurnPhase::StrandedAircraftLanding) {
        return out;
    }
    if seed.destination_layer == BoardLayer::StructureAirspace && phase != TurnPhase::CombatMove {
        return out;
    }
    if seed.destination_layer == BoardLayer::StructureAirspace
        && !seed.stack.unit.has_ability(UnitAbilityTag::StrategicBomber)
        && !(escorts_allowed && seed.stack.unit.has_ability(UnitAbilityTag::BomberEscort))
    {
        return out;
    }

    let tip = seed.destination().id;
    let budget = remaining_budget(seed);
    let (candidates, parent) = bfs_candidates_from_tip(state, board, tip, &seed.stack, phase, budget);
    let other = siblings_for_seed(siblings, seed);

    for dest in candidates {
        let Some(tip_path) = reconstruct_path(tip, dest, &parent) else {
            debug_assert!(false, "BFS candidate {dest:?} missing parent chain from tip {tip:?}");
            continue;
        };
        let suffix = travel_suffix(board, &tip_path);
        let Ok(extended) = extend_seed_with_suffix(seed, &suffix) else {
            continue;
        };
        let result = plan_one(state, board, phase, &extended, &other, disengaged, escorts_allowed);
        out.push_result(suffix, result);
    }
    out
}

/// Graded unload lands from the carrier tip of `seed`.
///
/// Returned path suffix is `[Unload(land)]`.
pub fn graded_unload_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'a>,
    seed: &UnitMove<'a>,
    phase: TurnPhase,
    siblings: &UnitMoves<'a>,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> GradedDestinations<'a> {
    let mut out = GradedDestinations::default();
    let tip = seed.destination().id;
    let carrier = stack_after_path(seed);
    let lands = legal_unload_destinations(state, board, tip, &carrier, phase);
    let other = siblings_for_seed(siblings, seed);
    for land in lands {
        let suffix = vec![MoveAction::Unload(board.territory(land))];
        let Ok(extended) = extend_seed_with_suffix(seed, &suffix) else {
            continue;
        };
        let result = plan_one(state, board, phase, &extended, &other, disengaged, escorts_allowed);
        out.push_result(suffix, result);
    }
    out
}

/// Graded load lands from the carrier tip of `seed`.
///
/// Load requires a follow-up cargo pick, so eligible lands are `NeedsContinuation::Incomplete`
/// with an empty suffix; the land is carried on that nested error.
pub fn graded_load_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    seed: &UnitMove<'a>,
    phase: TurnPhase,
    _siblings: &UnitMoves<'a>,
    _disengaged: &BTreeSet<TerritoryDef<'a>>,
    _escorts_allowed: bool,
) -> GradedDestinations<'a> {
    let mut out = GradedDestinations::default();
    let tip = seed.destination().id;
    let carrier = stack_after_path(seed);
    for land in legal_load_destinations(state, board, tip, &carrier, phase) {
        out.needs_continuation.push(GradedDestinationError {
            path: vec![],
            error: MovementError::NeedsContinuation(NeedsContinuation::Incomplete(land)),
        });
    }
    out
}

/// Re-grade a completed draft move against its siblings (confirm gate / dock refresh).
pub fn grade_unit_move<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    unit_move: &UnitMove<'a>,
    phase: TurnPhase,
    siblings: &UnitMoves<'a>,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> Result<(), MovementError> {
    let other = siblings_for_seed(siblings, unit_move);
    plan_one(state, board, phase, unit_move, &other, disengaged, escorts_allowed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_carrier, wire_stack_new};
    use crate::domain::api::openapi_gen::{CombatStats, GameConfig, HitConstraint, Territory, Unit, UnitDomain};
    use crate::domain::catalog::CatalogResolved;
    use crate::domain::catalog::test::{HOME_A, HOME_C, RED, alliances_axis, powers_red};
    use crate::domain::ruleset::test::{GameConfigBuilder, transport_config};
    use crate::domain::stack::BoardLayer;
    use crate::domain::state::GameState;

    fn three_friendly_land() -> GameConfig {
        GameConfigBuilder::new("graded-three-friendly")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units(vec![Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, [])])
            .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, RED), Territory::land(1, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, 0u16, 1))])
            .expect_build("graded-three-friendly")
    }

    fn last_travel_id(path: &[MoveAction<'_>]) -> TerritoryId {
        path.iter()
            .rev()
            .find_map(|step| match step {
                MoveAction::Travel(t) => Some(t.id),
                _ => None,
            })
            .expect("travel")
    }

    #[test]
    fn graded_travel_marks_plain_land_hop_legal() {
        let game_config = three_friendly_land();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = UnitStack::from_wire(&catalogs, &wire_stack_new(RED, 0u16, 1)).expect("stack");
        let seed = UnitMove::for_search(board.territory(TerritoryId::new(0)), vec![], stack, BoardLayer::Default).unwrap();
        let graded = graded_travel_destinations(&state, board, &seed, TurnPhase::NoncombatMove, &UnitMoves::new(vec![]), &BTreeSet::new(), false);
        let dests: Vec<_> = graded.legal.iter().map(|p| last_travel_id(p)).collect();
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(2)]);
        assert!(graded.needs_continuation.is_empty());
        assert!(graded.needs_companion.is_empty());
    }

    #[test]
    fn grade_unit_move_does_not_launder_sibling_continuation() {
        let game_config = three_friendly_land();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = UnitStack::from_wire(&catalogs, &wire_stack_new(RED, 0u16, 1)).expect("stack");
        let legal = UnitMove::new(
            board.territory(TerritoryId::new(0)),
            vec![MoveAction::Travel(board.territory(TerritoryId::new(1)))],
            stack.clone(),
            BoardLayer::Default,
        )
        .unwrap();
        // Force different abilities identity via moved flag so both stay in siblings_for_seed.
        let mut other_stack = stack.clone();
        other_stack.moved = true;
        let incomplete = UnitMove::for_search(board.territory(TerritoryId::new(0)), vec![], other_stack, BoardLayer::Default).unwrap();
        // Empty default path cannot be submitted — grading `legal` with incomplete as sibling must still Ok.
        let siblings = UnitMoves::new(vec![incomplete]);
        assert!(grade_unit_move(&state, board, &legal, TurnPhase::NoncombatMove, &siblings, &BTreeSet::new(), false).is_ok());
    }

    #[test]
    fn graded_load_marks_adjacent_lands_needs_continuation() {
        let game_config = transport_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack = UnitStack::from_wire(&catalogs, &wire_stack_carrier(RED, 1u16, Vec::new())).expect("carrier");
        let seed = UnitMove::for_search(board.territory(TerritoryId::new(1)), vec![], stack, BoardLayer::Default).unwrap();
        let graded = graded_load_destinations(&state, board, &seed, TurnPhase::NoncombatMove, &UnitMoves::new(vec![]), &BTreeSet::new(), false);
        assert!(graded.legal.is_empty());
        assert!(graded.needs_companion.is_empty());
        assert_eq!(
            graded.needs_continuation.iter().map(|e| (&e.path, &e.error)).collect::<Vec<_>>(),
            vec![(
                &vec![],
                &MovementError::NeedsContinuation(NeedsContinuation::Incomplete(TerritoryId::new(HOME_A)))
            )]
        );
    }

    #[test]
    fn graded_unload_marks_friendly_land_legal_in_noncombat() {
        let game_config = transport_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let stack =
            UnitStack::from_wire(&catalogs, &wire_stack_carrier(RED, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1)))).expect("carrier with cargo");
        let seed = UnitMove::for_search(board.territory(TerritoryId::new(1)), vec![], stack, BoardLayer::Default).unwrap();
        let graded = graded_unload_destinations(&state, board, &seed, TurnPhase::NoncombatMove, &UnitMoves::new(vec![]), &BTreeSet::new(), false);
        let lands: BTreeSet<_> = graded
            .legal
            .iter()
            .map(|path| match path.as_slice() {
                [MoveAction::Unload(land)] => land.id,
                other => panic!("expected unload suffix, got {other:?}"),
            })
            .collect();
        assert_eq!(lands, BTreeSet::from([TerritoryId::new(HOME_A), TerritoryId::new(HOME_C)]));
        assert!(graded.needs_continuation.is_empty());
        assert!(graded.needs_companion.is_empty());
    }

    #[test]
    fn graded_unload_uses_stack_after_path_load() {
        let game_config = transport_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let empty = UnitStack::from_wire(&catalogs, &wire_stack_carrier(RED, 1u16, Vec::new())).expect("empty carrier");
        let cargo = UnitStack::from_wire(&catalogs, &wire_stack_new(RED, 0u16, 1)).expect("infantry");
        let seed = UnitMove::for_search(
            board.territory(TerritoryId::new(1)),
            vec![MoveAction::Load {
                territory: board.territory(TerritoryId::new(HOME_A)),
                cargo,
            }],
            empty,
            BoardLayer::Default,
        )
        .unwrap();
        let graded = graded_unload_destinations(&state, board, &seed, TurnPhase::NoncombatMove, &UnitMoves::new(vec![]), &BTreeSet::new(), false);
        let lands: BTreeSet<_> = graded
            .legal
            .iter()
            .filter_map(|path| match path.as_slice() {
                [MoveAction::Unload(land)] => Some(land.id),
                _ => None,
            })
            .collect();
        assert!(lands.contains(&TerritoryId::new(HOME_C)), "loaded tip should unlock unload lands: {lands:?}");
    }
}

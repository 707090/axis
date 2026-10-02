//! Graded travel / load / unload destinations for tentative move UI.
//!
//! Candidates are classified by merging an extended [`UnitMove`] into the draft batch and running
//! the same `plan_*` validators as submit. Results bucket by [`ErrorGrade`].

use super::combat::plan_combat_move_orders;
use super::combat_move::CombatMoveOrders;
use super::error::{ErrorGrade, MovementError};
use super::load::{legal_load_destinations, legal_unload_destinations};
use super::noncombat::plan_noncombat_moves;
use super::path::{check_canal_edge, check_domain_on_territory, check_territory_passable, travel_budget};
use super::stranded::plan_stranded_moves;
use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{TerritoryDef, TerritoryId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardLayer, MoveAction, UnitMove, UnitMoves, UnitStack};
use crate::domain::state::GameState;

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

/// One destination that failed plan with a resolvable grade (continuation or companion).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GradedDestinationError {
    pub territory: TerritoryId,
    pub error: MovementError,
}

/// Destinations bucketed for map highlights and dock status.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GradedDestinations {
    pub legal: Vec<TerritoryId>,
    pub needs_continuation: Vec<GradedDestinationError>,
    pub needs_companion: Vec<GradedDestinationError>,
}

impl GradedDestinations {
    fn push_result(&mut self, territory: TerritoryId, result: Result<(), MovementError>) {
        match result {
            Ok(()) => self.legal.push(territory),
            Err(error) => match error.error_grade() {
                ErrorGrade::NeedsContinuation => self.needs_continuation.push(GradedDestinationError { territory, error }),
                ErrorGrade::NeedsCompanion => self.needs_companion.push(GradedDestinationError { territory, error }),
                ErrorGrade::Invalid => {}
            },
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

fn extend_seed_travel<'a>(board: &BoardTopology<'a>, seed: &UnitMove<'a>, tip_to_dest: &[TerritoryId]) -> Result<UnitMove<'a>, MovementError> {
    // tip_to_dest[0] is tip; append Travel for the rest.
    let mut path = seed.path().to_vec();
    for &id in tip_to_dest.iter().skip(1) {
        path.push(MoveAction::Travel(board.territory(id)));
    }
    UnitMove::for_search(seed.origin, path, seed.stack.clone(), seed.destination_layer)
}

fn plan_batch<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    phase: TurnPhase,
    moves: UnitMoves<'a>,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> Result<(), MovementError> {
    match phase {
        TurnPhase::CombatMove => {
            let orders = CombatMoveOrders::new(moves, disengaged.clone());
            plan_combat_move_orders(state, board, &orders, escorts_allowed)
        }
        TurnPhase::NoncombatMove => plan_noncombat_moves(state, board, &moves),
        TurnPhase::StrandedAircraftLanding => {
            let power = moves.moves.first().map(|m| m.stack.power).ok_or(MovementError::InvalidPath)?;
            plan_stranded_moves(state, board, power, &moves)
        }
        _ => Err(MovementError::InvalidPath),
    }
}

fn same_stack_identity(a: &UnitStack<'_>, b: &UnitStack<'_>) -> bool {
    a.power.id == b.power.id && a.unit.id == b.unit.id && a.abilities == b.abilities && a.moved == b.moved
}

/// Draft siblings plus the candidate move (replacing any draft move for the same origin/stack peel).
fn batch_with_candidate<'a>(siblings: &UnitMoves<'a>, seed: &UnitMove<'a>, candidate: UnitMove<'a>) -> UnitMoves<'a> {
    let mut moves: Vec<UnitMove<'a>> =
        siblings.moves.iter().filter(|m| !(m.origin.id == seed.origin.id && same_stack_identity(&m.stack, &seed.stack))).cloned().collect();
    moves.push(candidate);
    UnitMoves::new(moves)
}

/// Graded Travel destinations extending `seed` (empty path ⇒ tip at origin).
///
/// `siblings` are other draft moves (not including `seed`). Layer on `seed` selects assault vs SBR
/// planning rules via `plan_*`.
pub fn graded_travel_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    seed: &UnitMove<'a>,
    phase: TurnPhase,
    siblings: &UnitMoves<'a>,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> GradedDestinations {
    let mut out = GradedDestinations::default();
    if !matches!(phase, TurnPhase::CombatMove | TurnPhase::NoncombatMove | TurnPhase::StrandedAircraftLanding) {
        return out;
    }
    // SBR layer only in Combat Move.
    if seed.destination_layer == BoardLayer::StructureAirspace && phase != TurnPhase::CombatMove {
        return out;
    }
    if seed.destination_layer == BoardLayer::StructureAirspace {
        let is_bomber = seed.stack.unit.has_ability(UnitAbilityTag::StrategicBomber);
        let is_escort = escorts_allowed && seed.stack.unit.has_ability(UnitAbilityTag::BomberEscort);
        if !is_bomber && !is_escort {
            return out;
        }
    }

    let tip = seed.destination().id;
    let budget = remaining_budget(seed);
    let (candidates, parent) = bfs_candidates_from_tip(state, board, tip, &seed.stack, phase, budget);

    for dest in candidates {
        let Some(tip_path) = reconstruct_path(tip, dest, &parent) else {
            continue;
        };
        // reconstruct_path returns [dest,...,tip] reversed to tip-first... actually we reverse to tip-first?
        // Looking at reconstruct: starts at dest, walks to tip, then reverses → [tip, ..., dest]. Wait:
        // path = [dest], walk to tip pushing, reverse → [tip, ..., dest]. Good.
        // But reconstruct_path above builds [dest,...] then reverses to [tip,...,dest].
        // Wait I wrote: path starts vec![destination], push toward tip, reverse → [tip, ..., dest]. Yes.
        let Ok(extended) = extend_seed_travel(board, seed, &tip_path) else {
            continue;
        };
        // For SBR, still require landing check via plan; non-target lands fail as Invalid/NotBombingTarget.
        let batch = batch_with_candidate(siblings, seed, extended);
        let result = plan_batch(state, board, phase, batch, disengaged, escorts_allowed);
        out.push_result(dest, result);
    }
    out
}

/// Graded unload lands from the carrier tip of `seed`.
pub fn graded_unload_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    seed: &UnitMove<'a>,
    phase: TurnPhase,
    siblings: &UnitMoves<'a>,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> GradedDestinations {
    let mut out = GradedDestinations::default();
    let tip = seed.destination().id;
    let lands = legal_unload_destinations(state, board, tip, &seed.stack, phase);
    for land in lands {
        let mut path = seed.path().to_vec();
        path.push(MoveAction::Unload(board.territory(land)));
        let Ok(extended) = UnitMove::for_search(seed.origin, path, seed.stack.clone(), seed.destination_layer) else {
            continue;
        };
        let batch = batch_with_candidate(siblings, seed, extended);
        let result = plan_batch(state, board, phase, batch, disengaged, escorts_allowed);
        out.push_result(land, result);
    }
    out
}

/// Graded load lands from the carrier tip of `seed`.
///
/// Load requires a follow-up cargo pick, so eligible lands are `NeedsContinuation` until a Load
/// step is on the path.
pub fn graded_load_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    seed: &UnitMove<'a>,
    phase: TurnPhase,
    _siblings: &UnitMoves<'a>,
    _disengaged: &BTreeSet<TerritoryDef<'a>>,
    _escorts_allowed: bool,
) -> GradedDestinations {
    let mut out = GradedDestinations::default();
    let tip = seed.destination().id;
    for land in legal_load_destinations(state, board, tip, &seed.stack, phase) {
        out.needs_continuation.push(GradedDestinationError {
            territory: land,
            error: MovementError::NeedsContinuation(land),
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
    let batch = batch_with_candidate(siblings, unit_move, unit_move.clone());
    plan_batch(state, board, phase, batch, disengaged, escorts_allowed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::test::wire_stack_new;
    use crate::domain::api::openapi_gen::{CombatStats, GameConfig, HitConstraint, Territory, Unit, UnitDomain};
    use crate::domain::catalog::CatalogResolved;
    use crate::domain::catalog::test::{RED, alliances_axis, powers_red};
    use crate::domain::ruleset::test::GameConfigBuilder;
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
        assert_eq!(graded.legal, vec![TerritoryId::new(1), TerritoryId::new(2)]);
        assert!(graded.needs_continuation.is_empty());
        assert!(graded.needs_companion.is_empty());
    }
}

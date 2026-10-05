//! Graded travel / load / unload destinations for tentative move UI.
//!
//! Candidates are classified by extending a selected draft move with a path suffix and running
//! per-move `validate_*_order` validators (no batch error laundering). Queueable results are a flat
//! list of [`GradedDestination`]: `error: None` is legal; [`NeedsContinuation`] /
//! [`NeedsCompanion`] are the highlightable failures (hard validation errors are dropped).

use super::combat::validate_combat_move;
use super::error::{MovementError, NeedsContinuation};
use super::load::{legal_load_destinations, legal_unload_destinations};
use super::noncombat::validate_noncombat_move_order;
use super::path::{travel_budget, validate_canal_edge, validate_domain_on_territory, validate_territory_passable};
use super::stranded::validate_stranded_move_order;
use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{TerritoryDef, TerritoryId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardLayer, MoveAction, UnitMove, UnitMoveInBatch, UnitStack, UnitStacks};
use crate::domain::state::GameState;

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

/// Carrier hold after applying Load/Unload steps on the selected move's path (tip stack for load/unload search).
fn stack_after_path<'a>(unit_move: &UnitMove<'a>) -> UnitStack<'a> {
    let mut stack = unit_move.stack.clone();
    if stack.abilities.cargo.is_none() {
        return stack;
    }
    let mut cargo = stack.abilities.cargo.take().unwrap_or_else(UnitStacks::new);
    for step in unit_move.path() {
        match step {
            MoveAction::Load { cargo: incoming, .. } => cargo.merge(incoming.clone()),
            MoveAction::Unload(_) => cargo = UnitStacks::new(),
            MoveAction::Travel(_) => {}
        }
    }
    stack.abilities.cargo = Some(cargo);
    stack
}

/// One path suffix from the selected move tip to a candidate destination.
///
/// `error: None` means the extended move plans cleanly. Otherwise the error is a nested
/// [`NeedsContinuation`] / [`NeedsCompanion`] the UI can highlight; other plan failures are omitted.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GradedDestination<'a> {
    /// Suffix to append onto the selected move’s existing path.
    pub path: Vec<MoveAction<'a>>,
    pub error: Option<MovementError>,
}

fn push_result<'a>(out: &mut Vec<GradedDestination<'a>>, path: Vec<MoveAction<'a>>, result: Result<(), MovementError>) {
    match result {
        Ok(()) => out.push(GradedDestination { path, error: None }),
        Err(error @ MovementError::NeedsContinuation(_)) | Err(error @ MovementError::NeedsCompanion(_)) => {
            out.push(GradedDestination { path, error: Some(error) })
        }
        Err(_) => {}
    }
}

fn remaining_budget(unit_move: &UnitMove<'_>) -> u16 {
    travel_budget(&unit_move.stack).saturating_sub(unit_move.distance_travelled())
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
    if validate_domain_on_territory(stack.unit, board.territory(tip)).is_err() {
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
            if validate_domain_on_territory(stack.unit, next_def).is_err() {
                continue;
            }
            if validate_canal_edge(&state.turn_history, board, current, next, stack.unit, stack.power).is_err() {
                continue;
            }
            visited.insert(next);
            parent.insert(next, current);
            destinations.push(next);
            if validate_territory_passable(state, next_def, stack.power, stack.unit, blitz).is_ok() {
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

fn extend_with_suffix<'a>(unit_move: &UnitMove<'a>, suffix: &[MoveAction<'a>]) -> Result<UnitMove<'a>, MovementError> {
    let mut path = unit_move.path().to_vec();
    path.extend(suffix.iter().cloned());
    UnitMove::for_search(unit_move.origin, path, unit_move.stack.clone(), unit_move.destination_layer)
}

fn validate_one<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    phase: TurnPhase,
    ctx: UnitMoveInBatch<'a, '_>,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> Result<(), MovementError> {
    match phase {
        TurnPhase::CombatMove => validate_combat_move(state, board, ctx, disengaged, escorts_allowed),
        TurnPhase::NoncombatMove => validate_noncombat_move_order(state, board, ctx),
        TurnPhase::StrandedAircraftLanding { .. } => {
            // Validate against the stranded owner whose turn it is to land, not merely the stack's power.
            validate_stranded_move_order(state, board, state.acting_power(), ctx.selected())
        }
        _ => Err(MovementError::InvalidPath),
    }
}

/// Graded Travel destinations extending the selected draft move (empty path ⇒ tip at origin).
///
/// Layer on the selected move selects assault vs SBR. Returned paths are **suffixes** (Travel
/// steps from tip) to append onto the selected move's path.
pub fn graded_travel_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'a>,
    ctx: UnitMoveInBatch<'a, '_>,
    phase: TurnPhase,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> Vec<GradedDestination<'a>> {
    let mut out = Vec::new();
    if !matches!(
        phase,
        TurnPhase::CombatMove | TurnPhase::NoncombatMove | TurnPhase::StrandedAircraftLanding { .. }
    ) {
        return out;
    }
    let unit_move = ctx.selected();
    if unit_move.destination_layer == BoardLayer::StructureAirspace && phase != TurnPhase::CombatMove {
        return out;
    }
    if unit_move.destination_layer == BoardLayer::StructureAirspace
        && !unit_move.stack.unit.has_ability(UnitAbilityTag::StrategicBomber)
        && !(escorts_allowed && unit_move.stack.unit.has_ability(UnitAbilityTag::BomberEscort))
    {
        return out;
    }

    let tip = unit_move.destination().id;
    let budget = remaining_budget(unit_move);
    let (candidates, parent) = bfs_candidates_from_tip(state, board, tip, &unit_move.stack, phase, budget);
    let index = ctx.index();
    let mut batch = ctx.batch().clone();

    for dest in candidates {
        let Some(tip_path) = reconstruct_path(tip, dest, &parent) else {
            debug_assert!(false, "BFS candidate {dest:?} missing parent chain from tip {tip:?}");
            continue;
        };
        let suffix = travel_suffix(board, &tip_path);
        let Ok(extended) = extend_with_suffix(unit_move, &suffix) else {
            continue;
        };
        batch.moves[index] = extended;
        let result = validate_one(state, board, phase, batch.select(index), disengaged, escorts_allowed);
        push_result(&mut out, suffix, result);
    }
    out
}

/// Graded unload lands from the carrier tip of the selected draft move.
///
/// Returned path suffix is `[Unload(land)]`.
pub fn graded_unload_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'a>,
    ctx: UnitMoveInBatch<'a, '_>,
    phase: TurnPhase,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> Vec<GradedDestination<'a>> {
    let mut out = Vec::new();
    let unit_move = ctx.selected();
    let tip = unit_move.destination().id;
    let carrier = stack_after_path(unit_move);
    let lands = legal_unload_destinations(state, board, tip, &carrier, phase);
    let index = ctx.index();
    let mut batch = ctx.batch().clone();
    for land in lands {
        let suffix = vec![MoveAction::Unload(board.territory(land))];
        let Ok(extended) = extend_with_suffix(unit_move, &suffix) else {
            continue;
        };
        batch.moves[index] = extended;
        let result = validate_one(state, board, phase, batch.select(index), disengaged, escorts_allowed);
        push_result(&mut out, suffix, result);
    }
    out
}

/// Graded load lands from the carrier tip of the selected draft move.
///
/// Load requires a follow-up cargo pick, so eligible lands are `NeedsContinuation::Incomplete`
/// with an empty suffix; the land is carried on that nested error.
pub fn graded_load_destinations<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    ctx: UnitMoveInBatch<'a, '_>,
    phase: TurnPhase,
    _disengaged: &BTreeSet<TerritoryDef<'a>>,
    _escorts_allowed: bool,
) -> Vec<GradedDestination<'a>> {
    let mut out = Vec::new();
    let unit_move = ctx.selected();
    let tip = unit_move.destination().id;
    let carrier = stack_after_path(unit_move);
    for land in legal_load_destinations(state, board, tip, &carrier, phase) {
        out.push(GradedDestination {
            path: vec![],
            error: Some(MovementError::NeedsContinuation(NeedsContinuation::Incomplete(land))),
        });
    }
    out
}

/// Re-grade the selected draft move against its batch (confirm gate / dock refresh).
pub fn grade_unit_move<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'_>,
    ctx: UnitMoveInBatch<'a, '_>,
    phase: TurnPhase,
    disengaged: &BTreeSet<TerritoryDef<'a>>,
    escorts_allowed: bool,
) -> Result<(), MovementError> {
    validate_one(state, board, phase, ctx, disengaged, escorts_allowed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_carrier, wire_stack_new};
    use crate::domain::api::openapi_gen::{CombatStats, GameConfig, HitConstraint, Territory, Unit, UnitDomain};
    use crate::domain::catalog::CatalogResolved;
    use crate::domain::catalog::test::{BLUE, HOME_A, HOME_B, HOME_C, RED, UNIT_TANK, alliances_axis, alliances_axis_allies, powers_red, powers_red_blue};
    use crate::domain::ruleset::test::{GameConfigBuilder, transport_config};
    use crate::domain::stack::{BoardLayer, UnitMoves};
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

    /// Friendly A–B, hostile C: combat-move tank from A marks B Incomplete and C legal.
    fn three_land_friendly_mid_hostile_end() -> GameConfig {
        GameConfigBuilder::new("graded-tank-mid-hostile")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .unit(&UNIT_TANK)
            .land(2, RED)
            .land(2, RED)
            .land(2, BLUE)
            .edges([(HOME_A, HOME_B), (HOME_B, HOME_C)])
            .stacks([(HOME_A, wire_stack_new(RED, 0u16, 1)), (HOME_C, wire_stack_new(BLUE, 0u16, 1))])
            .expect_build("graded-tank-mid-hostile")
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
        let batch = UnitMoves::new(vec![seed]);
        let graded = graded_travel_destinations(&state, board, batch.select(0), TurnPhase::NoncombatMove, &BTreeSet::new(), false);
        let dests: Vec<_> = graded.iter().filter(|e| e.error.is_none()).map(|e| last_travel_id(&e.path)).collect();
        assert_eq!(dests, vec![TerritoryId::new(1), TerritoryId::new(2)]);
        assert!(graded.iter().all(|e| e.error.is_none()));
    }

    #[test]
    fn graded_combat_travel_marks_friendly_midpath_incomplete() {
        let game_config = three_land_friendly_mid_hostile_end();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        let stack = UnitStack::from_wire(&catalogs, &wire_stack_new(RED, 0u16, 1)).expect("stack");
        let seed = UnitMove::for_search(board.territory(TerritoryId::new(HOME_A)), vec![], stack, BoardLayer::Default).unwrap();
        let batch = UnitMoves::new(vec![seed]);
        let graded = graded_travel_destinations(&state, board, batch.select(0), TurnPhase::CombatMove, &BTreeSet::new(), false);

        let mid = graded.iter().find(|e| e.error.is_some() && last_travel_id(&e.path) == TerritoryId::new(HOME_B)).expect("friendly midpath");
        assert_eq!(
            mid.error,
            Some(MovementError::NeedsContinuation(NeedsContinuation::Incomplete(TerritoryId::new(HOME_B))))
        );

        let hostile = graded.iter().find(|e| e.error.is_none() && last_travel_id(&e.path) == TerritoryId::new(HOME_C)).expect("hostile end");
        assert!(hostile.error.is_none(), "hostile combat end should be legal");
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
        // Distinct stack identity so both entries coexist in the batch.
        let mut other_stack = stack.clone();
        other_stack.moved = true;
        let incomplete = UnitMove::for_search(board.territory(TerritoryId::new(0)), vec![], other_stack, BoardLayer::Default).unwrap();
        // Empty default path cannot be submitted — grading `legal` with incomplete as sibling must still Ok.
        let batch = UnitMoves::new(vec![incomplete, legal]);
        assert!(grade_unit_move(&state, board, batch.select(1), TurnPhase::NoncombatMove, &BTreeSet::new(), false).is_ok());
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
        let batch = UnitMoves::new(vec![seed]);
        let graded = graded_load_destinations(&state, board, batch.select(0), TurnPhase::NoncombatMove, &BTreeSet::new(), false);
        assert_eq!(
            graded.iter().map(|e| (&e.path, &e.error)).collect::<Vec<_>>(),
            vec![(
                &vec![],
                &Some(MovementError::NeedsContinuation(NeedsContinuation::Incomplete(TerritoryId::new(HOME_A))))
            )]
        );
    }

    #[test]
    fn graded_unload_marks_friendly_land_legal_in_noncombat() {
        let game_config = transport_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;
        let stack =
            UnitStack::from_wire(&catalogs, &wire_stack_carrier(RED, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1)))).expect("carrier with cargo");
        let seed = UnitMove::for_search(board.territory(TerritoryId::new(1)), vec![], stack, BoardLayer::Default).unwrap();
        let batch = UnitMoves::new(vec![seed]);
        let graded = graded_unload_destinations(&state, board, batch.select(0), TurnPhase::NoncombatMove, &BTreeSet::new(), false);
        let lands: BTreeSet<_> = graded
            .iter()
            .filter(|e| e.error.is_none())
            .map(|e| match e.path.as_slice() {
                [MoveAction::Unload(land)] => land.id,
                other => panic!("expected unload suffix, got {other:?}"),
            })
            .collect();
        assert_eq!(lands, BTreeSet::from([TerritoryId::new(HOME_A), TerritoryId::new(HOME_C)]));
        assert!(graded.iter().all(|e| e.error.is_none()));
    }

    #[test]
    fn graded_unload_uses_stack_after_path_load() {
        let game_config = transport_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let board = &ruleset.board;
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;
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
        let batch = UnitMoves::new(vec![seed]);
        let graded = graded_unload_destinations(&state, board, batch.select(0), TurnPhase::NoncombatMove, &BTreeSet::new(), false);
        let lands: BTreeSet<_> = graded
            .iter()
            .filter(|e| e.error.is_none())
            .filter_map(|e| match e.path.as_slice() {
                [MoveAction::Unload(land)] => Some(land.id),
                _ => None,
            })
            .collect();
        assert!(lands.contains(&TerritoryId::new(HOME_C)), "loaded tip should unlock unload lands: {lands:?}");
    }
}

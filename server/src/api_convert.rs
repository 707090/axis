//! Convert between engine types and generated OpenAPI models.
//!
//! Encoding maps borrowed [`GameState`] + ruleset → OpenAPI (no intermediate snapshot DTO).
//! Catalog and ID-stack conversions are free functions (`*_from_openapi` / `*_to_openapi`).

use std::collections::{BTreeMap, BTreeSet};

use crate::Session;
use crate::action::{BattleKind, PendingBattle, TurnPhase};
use crate::catalog::{PowerId, TerritoryId, UnitId};
use crate::combat::{ActiveBattle, CombatHits};
use crate::dto::stack::{UnitMoveIds, UnitMovesIds};
use crate::openapi_gen;
use crate::ruleset::{Ruleset, ValidateError};
use crate::stack::{MAX_UNIT_MOVE_PATH_LEN, PlacedUnitStacks, StackError, UnitMove, UnitStacks};
use crate::state::GameState;
use crate::unit::HitConstraint;

#[derive(Debug)]
pub struct ConvertError(String);

impl ConvertError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for ConvertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConvertError {}

fn turn_phase_to_openapi(phase: TurnPhase) -> openapi_gen::TurnPhase {
    match phase {
        TurnPhase::Purchase => openapi_gen::TurnPhase::Purchase,
        TurnPhase::CombatMove => openapi_gen::TurnPhase::CombatMove,
        TurnPhase::CombatSelectBattle => openapi_gen::TurnPhase::CombatSelectBattle,
        TurnPhase::CombatAaaCasualties => openapi_gen::TurnPhase::CombatAaaCasualties,
        TurnPhase::CombatAttackerSubmerge => openapi_gen::TurnPhase::CombatAttackerSubmerge,
        TurnPhase::CombatDefenderSubmerge => openapi_gen::TurnPhase::CombatDefenderSubmerge,
        TurnPhase::CombatDefenderFirstStrikeCasualties => {
            openapi_gen::TurnPhase::CombatDefenderFirstStrikeCasualties
        }
        TurnPhase::CombatAttackerFirstStrikeCasualties => {
            openapi_gen::TurnPhase::CombatAttackerFirstStrikeCasualties
        }
        TurnPhase::CombatDefenderCasualties => openapi_gen::TurnPhase::CombatDefenderCasualties,
        TurnPhase::CombatAttackerDecision => openapi_gen::TurnPhase::CombatAttackerDecision,
        TurnPhase::NoncombatMove => openapi_gen::TurnPhase::NoncombatMove,
        TurnPhase::Mobilization => openapi_gen::TurnPhase::Mobilization,
    }
}

fn battle_kind_to_openapi(kind: BattleKind) -> openapi_gen::BattleKind {
    match kind {
        BattleKind::Amphibious => openapi_gen::BattleKind::Amphibious,
        BattleKind::StrategicBombing => openapi_gen::BattleKind::StrategicBombing,
        BattleKind::Regular => openapi_gen::BattleKind::Regular,
    }
}

fn hit_constraint_to_openapi(constraint: HitConstraint) -> openapi_gen::HitConstraint {
    constraint
}

fn combat_hits_to_openapi(hits: &CombatHits) -> openapi_gen::CombatHits {
    let mut additional_properties = BTreeMap::new();
    for (constraint, count) in &hits.by_constraint {
        additional_properties.insert(
            hit_constraint_to_openapi(*constraint).as_str().to_string(),
            *count,
        );
    }
    openapi_gen::CombatHits {
        by_constraint: openapi_gen::CombatHitsByConstraint {
            additional_properties,
        },
    }
}

fn borrowed_unit_stacks_to_openapi(
    ruleset: &Ruleset,
    stacks: &UnitStacks<'_>,
) -> openapi_gen::UnitStacks {
    ruleset.stacks_ids(stacks)
}

fn placed_stacks_to_game_state(
    ruleset: &Ruleset,
    stacks: &PlacedUnitStacks<'_>,
) -> openapi_gen::GameStateStacks {
    let mut additional_properties = BTreeMap::new();
    for (territory, unit_stacks) in stacks.iter() {
        additional_properties.insert(
            territory.get().to_string(),
            Box::new(borrowed_unit_stacks_to_openapi(ruleset, unit_stacks)),
        );
    }
    openapi_gen::GameStateStacks {
        additional_properties,
    }
}

fn pending_battle_to_openapi(battle: &PendingBattle) -> openapi_gen::PendingBattle {
    openapi_gen::PendingBattle {
        territory: battle.territory.get(),
        kind: battle_kind_to_openapi(battle.kind),
    }
}

fn active_battle_to_openapi(
    ruleset: &Ruleset,
    battle: &ActiveBattle<'_>,
) -> openapi_gen::ActiveBattle {
    openapi_gen::ActiveBattle {
        territory: battle.territory.get(),
        round: battle.round,
        attacker_hits: combat_hits_to_openapi(&battle.attacker_hits),
        defender_hits: combat_hits_to_openapi(&battle.defender_hits),
        submerged: Box::new(borrowed_unit_stacks_to_openapi(ruleset, &battle.submerged)),
    }
}

pub fn game_state_to_openapi(
    ruleset: &Ruleset,
    state: &GameState<'_>,
) -> Result<openapi_gen::GameState, ConvertError> {
    Ok(openapi_gen::GameState {
        control: state
            .control
            .iter()
            .map(|owner| owner.map(|power| ruleset.power_id(power).get()))
            .collect(),
        stacks: placed_stacks_to_game_state(ruleset, &state.stacks),
        ipc: state.ipc.clone(),
        current_power: ruleset.power_id(state.current_power).get(),
        phase: turn_phase_to_openapi(state.phase),
        pending_purchases: Box::new(borrowed_unit_stacks_to_openapi(
            ruleset,
            &state.pending_purchases,
        )),
        rng_seed: state.rng_seed,
        active_battle: state
            .active_battle
            .as_ref()
            .map(|battle| active_battle_to_openapi(ruleset, battle)),
        pending_battles: state
            .pending_battles()
            .iter()
            .map(pending_battle_to_openapi)
            .collect(),
    })
}

pub fn game_response(
    id: uuid::Uuid,
    session: &Session<'_>,
) -> Result<openapi_gen::GameResponse, ConvertError> {
    Ok(openapi_gen::GameResponse {
        id,
        state: game_state_to_openapi(session.ruleset, &session.state)?,
        history_len: u64::try_from(session.history.len())
            .map_err(|_| ConvertError::new("history_len exceeds u64"))?,
    })
}

pub fn wire_stack_power(stack: &openapi_gen::UnitStack) -> PowerId {
    match stack {
        openapi_gen::UnitStack::UnitStackGeneric(stack) => PowerId::new(stack.power),
        openapi_gen::UnitStack::UnitStackCarrier(stack) => PowerId::new(stack.power),
        openapi_gen::UnitStack::UnitStackAircraft(stack) => PowerId::new(stack.stack.power),
    }
}

pub fn wire_stack_unit(stack: &openapi_gen::UnitStack) -> UnitId {
    match stack {
        openapi_gen::UnitStack::UnitStackGeneric(stack) => UnitId::new(stack.unit),
        openapi_gen::UnitStack::UnitStackCarrier(stack) => UnitId::new(stack.unit),
        openapi_gen::UnitStack::UnitStackAircraft(stack) => UnitId::new(stack.stack.unit),
    }
}

/// Carriers are always a single unit; other stacks use their stored count.
pub fn wire_stack_count(stack: &openapi_gen::UnitStack) -> u16 {
    match stack {
        openapi_gen::UnitStack::UnitStackGeneric(stack) => stack.count,
        openapi_gen::UnitStack::UnitStackCarrier(_) => 1,
        openapi_gen::UnitStack::UnitStackAircraft(stack) => stack.stack.count,
    }
}

pub fn wire_stack_moved(stack: &openapi_gen::UnitStack) -> bool {
    match stack {
        openapi_gen::UnitStack::UnitStackGeneric(stack) => stack.moved.unwrap_or(false),
        openapi_gen::UnitStack::UnitStackCarrier(stack) => stack.moved.unwrap_or(false),
        openapi_gen::UnitStack::UnitStackAircraft(_) => false,
    }
}

pub fn wire_stack_cargo(stack: &openapi_gen::UnitStack) -> Option<&openapi_gen::UnitStacks> {
    match stack {
        openapi_gen::UnitStack::UnitStackCarrier(stack) => Some(stack.cargo.as_ref()),
        _ => None,
    }
}

pub fn wire_stack_new(
    power: impl Into<PowerId>,
    unit: impl Into<UnitId>,
    count: u16,
) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack::UnitStackGeneric(openapi_gen::UnitStackGeneric {
        power: power.into().get(),
        unit: unit.into().get(),
        count,
        moved: None,
    })
}

pub fn wire_stack_carrier(
    power: impl Into<PowerId>,
    unit: impl Into<UnitId>,
    cargo: openapi_gen::UnitStacks,
) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack::UnitStackCarrier(Box::new(openapi_gen::UnitStackCarrier {
        power: power.into().get(),
        unit: unit.into().get(),
        cargo: Box::new(cargo),
        moved: None,
    }))
}

pub fn wire_stack_aircraft(
    power: impl Into<PowerId>,
    unit: impl Into<UnitId>,
    count: u16,
    fuel: u16,
) -> openapi_gen::UnitStack {
    let power = power.into().get();
    let unit = unit.into().get();
    openapi_gen::UnitStack::UnitStackAircraft(openapi_gen::UnitStackAircraft {
        stack: openapi_gen::GenericStack {
            power,
            unit,
            count,
            moved: None,
        },
        fuel,
    })
}

fn wire_stack_same_unit_identity(a: &openapi_gen::UnitStack, b: &openapi_gen::UnitStack) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
        && wire_stack_power(a) == wire_stack_power(b)
        && wire_stack_unit(a) == wire_stack_unit(b)
        && match (a, b) {
            (
                openapi_gen::UnitStack::UnitStackAircraft(a),
                openapi_gen::UnitStack::UnitStackAircraft(b),
            ) => a.fuel == b.fuel,
            (
                openapi_gen::UnitStack::UnitStackGeneric(_),
                openapi_gen::UnitStack::UnitStackGeneric(_),
            )
            | (
                openapi_gen::UnitStack::UnitStackCarrier(_),
                openapi_gen::UnitStack::UnitStackCarrier(_),
            ) => true,
            _ => false,
        }
}

fn wire_stack_same_identity(a: &openapi_gen::UnitStack, b: &openapi_gen::UnitStack) -> bool {
    wire_stack_same_unit_identity(a, b) && wire_stack_moved(a) == wire_stack_moved(b)
}

fn wire_stack_with_count(
    stack: &openapi_gen::UnitStack,
    count: u16,
) -> Result<openapi_gen::UnitStack, StackError> {
    match stack {
        openapi_gen::UnitStack::UnitStackGeneric(stack) => Ok(
            openapi_gen::UnitStack::UnitStackGeneric(openapi_gen::UnitStackGeneric {
                count,
                ..stack.clone()
            }),
        ),
        openapi_gen::UnitStack::UnitStackAircraft(stack) => Ok(
            openapi_gen::UnitStack::UnitStackAircraft(openapi_gen::UnitStackAircraft {
                stack: openapi_gen::GenericStack {
                    count,
                    ..stack.stack.clone()
                },
                fuel: stack.fuel,
            }),
        ),
        openapi_gen::UnitStack::UnitStackCarrier(_) => Err(StackError::NonStackable),
    }
}

/// Merge two wire stacks when they share merge identity (setup validation).
pub fn wire_stack_try_add(
    a: &openapi_gen::UnitStack,
    b: &openapi_gen::UnitStack,
) -> Result<openapi_gen::UnitStack, StackError> {
    if matches!(a, openapi_gen::UnitStack::UnitStackCarrier(_))
        || matches!(b, openapi_gen::UnitStack::UnitStackCarrier(_))
    {
        return Err(StackError::NonStackable);
    }
    if !wire_stack_same_identity(a, b) {
        return Err(StackError::Incompatible);
    }
    wire_stack_try_add_count(a, wire_stack_count(b))
}

pub fn wire_stack_try_add_count(
    stack: &openapi_gen::UnitStack,
    count: u16,
) -> Result<openapi_gen::UnitStack, StackError> {
    if matches!(stack, openapi_gen::UnitStack::UnitStackCarrier(_)) {
        return Err(StackError::NonStackable);
    }
    wire_stack_with_count(stack, wire_stack_count(stack).saturating_add(count))
}

/// Build wire-format stacks, dropping zero-count entries.
pub fn unit_stacks_from_wire(
    stacks: impl IntoIterator<Item = openapi_gen::UnitStack>,
) -> openapi_gen::UnitStacks {
    stacks
        .into_iter()
        .filter(|stack| wire_stack_count(stack) > 0)
        .map(|stack| Box::new(stack))
        .collect()
}

/// Single non-zero stack as wire-format stacks.
pub fn unit_stacks_single(stack: openapi_gen::UnitStack) -> openapi_gen::UnitStacks {
    unit_stacks_from_wire([stack])
}

pub fn unit_move_from_openapi(mv: &openapi_gen::UnitMove) -> Result<UnitMoveIds, ConvertError> {
    let path: Vec<_> = mv.path.iter().copied().map(TerritoryId::new).collect();
    if path.len() < 2 {
        return Err(ConvertError::new(
            "movement path must include origin and destination",
        ));
    }
    if path.len() > MAX_UNIT_MOVE_PATH_LEN {
        return Err(ConvertError::new("movement path is too long"));
    }
    Ok(UnitMoveIds {
        path,
        stack: mv.stack.as_ref().clone(),
    })
}

pub fn unit_move_to_openapi(mv: &UnitMoveIds) -> openapi_gen::UnitMove {
    openapi_gen::UnitMove {
        path: mv.path.iter().map(|t| t.get()).collect(),
        stack: Box::new(mv.stack.clone()),
    }
}

pub fn unit_moves_from_openapi(
    moves: &openapi_gen::UnitMoves,
) -> Result<UnitMovesIds, ConvertError> {
    Ok(UnitMovesIds {
        moves: moves
            .moves
            .iter()
            .map(unit_move_from_openapi)
            .collect::<Result<_, _>>()?,
    })
}

pub fn unit_moves_to_openapi(moves: &UnitMovesIds) -> openapi_gen::UnitMoves {
    openapi_gen::UnitMoves {
        moves: moves.moves.iter().map(unit_move_to_openapi).collect(),
    }
}

pub fn combat_move_from_openapi(
    action: &openapi_gen::PhaseActionCombatMove,
) -> Result<UnitMovesIds, ConvertError> {
    Ok(UnitMovesIds {
        moves: action
            .moves
            .iter()
            .map(unit_move_from_openapi)
            .collect::<Result<_, _>>()?,
    })
}

pub fn noncombat_move_from_openapi(
    action: &openapi_gen::PhaseActionNoncombatMove,
) -> Result<UnitMovesIds, ConvertError> {
    Ok(UnitMovesIds {
        moves: action
            .moves
            .iter()
            .map(unit_move_from_openapi)
            .collect::<Result<_, _>>()?,
    })
}

pub fn borrowed_unit_move_to_ids(ruleset: &Ruleset, unit_move: &UnitMove<'_>) -> UnitMoveIds {
    UnitMoveIds {
        path: unit_move
            .path()
            .iter()
            .map(|territory| ruleset.territory_id(territory))
            .collect(),
        stack: ruleset.stack_to_wire(&unit_move.stack),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackOrderWire {
    Press,
    Retreat(TerritoryId),
}

pub fn attack_order_from_openapi(order: &openapi_gen::AttackOrder) -> AttackOrderWire {
    match order {
        openapi_gen::AttackOrder::AttackOrderPress(_) => AttackOrderWire::Press,
        openapi_gen::AttackOrder::AttackOrderRetreat(retreat) => {
            AttackOrderWire::Retreat(TerritoryId::new(retreat.territory))
        }
    }
}

pub fn parse_mobilization_placements(
    placements: &openapi_gen::MobilizationActionPlacements,
) -> Result<BTreeMap<TerritoryId, openapi_gen::UnitStacks>, ConvertError> {
    let mut out = BTreeMap::new();
    for (key, stacks) in &placements.additional_properties {
        let territory = key.parse::<u16>().map_err(|_| {
            ConvertError::new(format!(
                "invalid territory id key `{key}` in mobilization placements"
            ))
        })?;
        if !stacks.is_empty() {
            out.insert(TerritoryId::new(territory), stacks.as_ref().clone());
        }
    }
    Ok(out)
}

pub fn mobilization_placements_to_openapi(
    placements: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>,
) -> openapi_gen::MobilizationActionPlacements {
    let mut additional_properties = BTreeMap::new();
    for (territory, stacks) in placements {
        if !stacks.is_empty() {
            additional_properties.insert(territory.get().to_string(), Box::new(stacks.clone()));
        }
    }
    openapi_gen::MobilizationActionPlacements {
        additional_properties,
    }
}

fn pairs_from_openapi_edges(
    edges: &[Vec<openapi_gen::TerritoryId>],
    errors: &mut Vec<ValidateError>,
) -> Vec<(TerritoryId, TerritoryId)> {
    let mut out = Vec::new();
    for (index, pair) in edges.iter().enumerate() {
        if pair.len() != 2 {
            errors.push(ValidateError::EdgeLength {
                index,
                len: pair.len(),
            });
            continue;
        }
        out.push((TerritoryId::new(pair[0]), TerritoryId::new(pair[1])));
    }
    out
}

fn validate_geometry_labels(geometry: &openapi_gen::BoardGeometry) -> Vec<ValidateError> {
    geometry
        .labels
        .iter()
        .enumerate()
        .filter_map(|(index, pair)| {
            if pair.len() == 2 {
                None
            } else {
                Some(ValidateError::GeometryLabelLength {
                    index,
                    len: pair.len(),
                })
            }
        })
        .collect()
}

pub fn ruleset_from_openapi(file: openapi_gen::RulesetFile) -> Result<Ruleset, Vec<ValidateError>> {
    let mut errors = Vec::new();
    let edges = pairs_from_openapi_edges(&file.edges, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }

    let setup: Vec<(TerritoryId, openapi_gen::UnitStack)> = file
        .setup
        .iter()
        .map(|placement| {
            (
                TerritoryId::new(placement.territory),
                placement.stack.as_ref().clone(),
            )
        })
        .collect();

    let mut ruleset = Ruleset::from_catalogs(
        file.name,
        file.alliances,
        file.powers,
        file.units,
        file.territories,
        edges,
        setup,
    )?;

    if let Some(geometry) = file.geometry {
        errors.extend(validate_geometry_labels(&geometry));
        if !errors.is_empty() {
            return Err(errors);
        }
        ruleset.geometry = Some(geometry);
        errors.extend(ruleset.geometry_errors());
        if !errors.is_empty() {
            return Err(errors);
        }
    }
    Ok(ruleset)
}

pub fn ruleset_to_openapi(ruleset: &Ruleset) -> openapi_gen::RulesetFile {
    let mut edges = Vec::new();
    let mut seen = BTreeSet::new();
    for (a, _) in ruleset.board.iter() {
        for &b in ruleset.board.neighbors(a) {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            if seen.insert((lo, hi)) {
                edges.push(vec![lo.get(), hi.get()]);
            }
        }
    }
    let mut setup = Vec::new();
    for (territory, stacks) in &ruleset.setup {
        for stack in stacks {
            setup.push(openapi_gen::SetupPlacement {
                territory: territory.get(),
                stack: stack.clone(),
            });
        }
    }
    openapi_gen::RulesetFile {
        name: ruleset.name.clone(),
        alliances: ruleset.alliances.clone(),
        powers: ruleset.powers.clone(),
        units: ruleset.units.clone(),
        territories: ruleset.board.territories.clone(),
        edges,
        setup,
        geometry: ruleset.geometry.clone(),
    }
}

pub fn phase_action_purchase(orders: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionPurchase(openapi_gen::PhaseActionPurchase {
        orders: Box::new(orders),
    })
}

pub fn phase_action_combat_move(moves: UnitMovesIds) -> openapi_gen::PhaseAction {
    let openapi = unit_moves_to_openapi(&moves);
    openapi_gen::PhaseAction::PhaseActionCombatMove(openapi_gen::PhaseActionCombatMove {
        moves: openapi.moves,
    })
}

pub fn phase_action_noncombat_move(moves: UnitMovesIds) -> openapi_gen::PhaseAction {
    let openapi = unit_moves_to_openapi(&moves);
    openapi_gen::PhaseAction::PhaseActionNoncombatMove(openapi_gen::PhaseActionNoncombatMove {
        moves: openapi.moves,
    })
}

pub fn phase_action_resolve_combat(territory: TerritoryId) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionResolveCombat(openapi_gen::PhaseActionResolveCombat {
        resolve_combat: territory.get(),
    })
}

pub fn phase_action_select_aaa_casualties(
    stacks: openapi_gen::UnitStacks,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAaaCasualties(
        openapi_gen::PhaseActionSelectAaaCasualties {
            select_aaa_casualties: Box::new(stacks),
        },
    )
}

pub fn phase_action_select_attacker_submerge(
    stacks: openapi_gen::UnitStacks,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAttackerSubmerge(
        openapi_gen::PhaseActionSelectAttackerSubmerge {
            select_attacker_submerge: Box::new(stacks),
        },
    )
}

pub fn phase_action_select_defender_submerge(
    stacks: openapi_gen::UnitStacks,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderSubmerge(
        openapi_gen::PhaseActionSelectDefenderSubmerge {
            select_defender_submerge: Box::new(stacks),
        },
    )
}

pub fn phase_action_select_defender_casualties(
    stacks: openapi_gen::UnitStacks,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderCasualties(
        openapi_gen::PhaseActionSelectDefenderCasualties {
            select_defender_casualties: Box::new(stacks),
        },
    )
}

pub fn phase_action_attacker_press(
    casualties: openapi_gen::UnitStacks,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(
        openapi_gen::PhaseActionAttackerCombatDecision {
            casualties: Box::new(casualties),
            order: openapi_gen::AttackOrder::AttackOrderPress(openapi_gen::AttackOrderPress {}),
        },
    )
}

pub fn phase_action_attacker_retreat(
    casualties: openapi_gen::UnitStacks,
    territory: TerritoryId,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(
        openapi_gen::PhaseActionAttackerCombatDecision {
            casualties: Box::new(casualties),
            order: openapi_gen::AttackOrder::AttackOrderRetreat(openapi_gen::AttackOrderRetreat {
                territory: territory.get(),
            }),
        },
    )
}

pub fn phase_action_mobilization(
    placements: BTreeMap<TerritoryId, openapi_gen::UnitStacks>,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionMobilization(openapi_gen::PhaseActionMobilization {
        placements: mobilization_placements_to_openapi(&placements),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::StackError;

    #[test]
    fn game_state_converts_control_and_stacks_explicitly() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 42);
        state.control = vec![Some(&ruleset.powers[0]), None, Some(&ruleset.powers[1])];
        state.phase = TurnPhase::CombatMove;

        let openapi = game_state_to_openapi(&ruleset, &state).unwrap();
        assert_eq!(openapi.control, vec![Some(0), None, Some(1)]);
        assert_eq!(openapi.current_power, 0);
        assert_eq!(openapi.rng_seed, 42u64);
        assert_eq!(openapi.phase, openapi_gen::TurnPhase::CombatMove);
        assert!(openapi.active_battle.is_none());
        assert!(!openapi.stacks.additional_properties.is_empty());
    }

    #[test]
    fn pending_purchases_encode() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 1);
        state.pending_purchases = ruleset
            .resolve_stacks(&unit_stacks_single(wire_stack_new(0u16, 0u16, 2)))
            .unwrap();
        let openapi = game_state_to_openapi(&ruleset, &state).unwrap();
        assert_eq!(openapi.pending_purchases.len(), 1);
    }

    #[test]
    fn unit_move_from_openapi_rejects_overlong_path() {
        let mv = openapi_gen::UnitMove {
            path: vec![0; MAX_UNIT_MOVE_PATH_LEN + 1],
            stack: Box::new(openapi_gen::UnitStack::UnitStackGeneric(
                openapi_gen::UnitStackGeneric {
                    power: 0,
                    unit: 0,
                    count: 1,
                    moved: None,
                },
            )),
        };
        let err = unit_move_from_openapi(&mv).unwrap_err();
        assert!(err.to_string().contains("too long"));
    }

    #[test]
    fn wire_stack_add_merges_compatible_generic_stacks() {
        let a = wire_stack_new(0u16, 1u16, 2);
        let b = wire_stack_new(0u16, 1u16, 3);
        let merged = wire_stack_try_add(&a, &b).expect("compatible");
        assert_eq!(wire_stack_count(&merged), 5);
        assert_eq!(wire_stack_count(&a), 2);
        assert_eq!(wire_stack_count(&b), 3);
        assert!(matches!(
            merged,
            openapi_gen::UnitStack::UnitStackGeneric(_)
        ));
    }

    #[test]
    fn wire_stack_add_rejects_incompatible_stacks() {
        let a = wire_stack_new(0u16, 1u16, 2);
        let b = wire_stack_aircraft(0u16, 1u16, 1, 3);
        assert_eq!(wire_stack_try_add(&a, &b), Err(StackError::Incompatible));
    }

    #[test]
    fn wire_stack_add_rejects_carrier_stacks() {
        let a = wire_stack_carrier(0u16, 1u16, Vec::new());
        let b = wire_stack_carrier(0u16, 1u16, Vec::new());
        assert_eq!(wire_stack_try_add(&a, &b), Err(StackError::NonStackable));
        assert_eq!(
            wire_stack_try_add_count(&a, 1u16),
            Err(StackError::NonStackable)
        );
    }

    #[test]
    fn wire_stack_carrier_count_is_always_one() {
        let stack = wire_stack_carrier(0u16, 1u16, Vec::new());
        assert_eq!(wire_stack_count(&stack), 1);
    }

    #[test]
    fn wire_stack_add_count_saturates_instead_of_overflowing() {
        let stack = wire_stack_new(0u16, 1u16, u16::MAX);
        assert_eq!(
            wire_stack_try_add_count(&stack, 1u16).expect("saturating add"),
            wire_stack_new(0u16, 1u16, u16::MAX)
        );
    }

    #[test]
    fn unit_stacks_from_wire_filters_zero_count_stacks() {
        let stacks =
            unit_stacks_from_wire([wire_stack_new(0u16, 1u16, 2), wire_stack_new(0u16, 1u16, 0)]);
        assert_eq!(stacks.len(), 1);
        assert_eq!(wire_stack_count(&stacks[0]), 2);
    }
}

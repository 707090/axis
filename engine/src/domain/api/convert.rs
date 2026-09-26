//! Convert between engine types and generated OpenAPI models.
//!
//! Encoding maps borrowed [`GameState`] + ruleset → OpenAPI (no intermediate snapshot DTO).
//! Catalog and ID-stack conversions are free functions (`*_from_openapi` / `*_to_openapi`).

use std::collections::{BTreeMap, BTreeSet};

use super::openapi_gen;
use crate::action::movement::{BombardSelection, CombatMoveOrders};
use crate::action::{AttackOrder, MobilizationAction, PhaseAction, PurchaseAction};
use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::loaded::LoadedRuleset;
use crate::domain::catalog::{AllianceId, CatalogResolved, Catalogs, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitId};
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatHits;
use crate::domain::phase::TurnPhase;
use crate::domain::purchases::Purchases;
use crate::domain::ruleset::{Ruleset, ValidateError};
use crate::domain::stack::{
    BoardLayer, BoardPlacements, LayeredUnitStacks, MAX_UNIT_MOVE_PATH_LEN, MoveAction, PlacedUnitStacks, StackError, UnitMove, UnitMoves, UnitStack,
    UnitStacks, empty_board_placements,
};
use crate::domain::state::GameState;
use crate::domain::structure::{PlacedStructures, StructurePlacement};
use crate::domain::turn_history::TurnHistory;
use crate::random::RollSeed;

mod error;

pub use error::{ConvertError, TerritoryKeyContext};

fn turn_phase_to_openapi(phase: TurnPhase) -> openapi_gen::TurnPhase {
    match phase {
        TurnPhase::Purchase => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::Purchase),
        TurnPhase::CombatMove => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatMove),
        TurnPhase::CommitInterceptors => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CommitInterceptors),
        TurnPhase::CombatSelectBattle => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatSelectBattle),
        TurnPhase::CombatSelectBombardment => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatSelectBombardment),
        TurnPhase::CombatBombardCasualties => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatBombardCasualties),
        TurnPhase::CombatAaaCasualties => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatAaaCasualties),
        TurnPhase::CombatAttackerSubmerge => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatAttackerSubmerge),
        TurnPhase::CombatDefenderSubmerge => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatDefenderSubmerge),
        TurnPhase::CombatDefenderFirstStrikeCasualties => {
            openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatDefenderFirstStrikeCasualties)
        }
        TurnPhase::CombatAttackerFirstStrikeCasualties => {
            openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatAttackerFirstStrikeCasualties)
        }
        TurnPhase::CombatDefenderCasualties => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatDefenderCasualties),
        TurnPhase::CombatAttackerCasualties => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatAttackerCasualties),
        TurnPhase::CombatAttackerDecision => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatAttackerDecision),
        TurnPhase::StrategicBombingDefenderCasualties => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::StrategicBombingDefenderCasualties),
        TurnPhase::StrategicBombingAttackerCasualties => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::StrategicBombingAttackerCasualties),
        TurnPhase::StrategicBombingAaaCasualties => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::StrategicBombingAaaCasualties),
        TurnPhase::StrandedAircraftLanding => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::StrandedAircraftLanding),
        TurnPhase::NoncombatMove => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::NoncombatMove),
        TurnPhase::Mobilization => openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::Mobilization),
        TurnPhase::GameOver { victor } => openapi_gen::TurnPhase::TurnPhaseGameOver(openapi_gen::TurnPhaseGameOver {
            kind: openapi_gen::TurnPhaseGameOverKind::GameOver,
            victor: victor.get(),
        }),
    }
}

pub(crate) fn turn_phase_from_openapi(phase: openapi_gen::TurnPhase) -> TurnPhase {
    match phase {
        openapi_gen::TurnPhase::TurnPhaseLive(live) => match live {
            openapi_gen::TurnPhaseLive::Purchase => TurnPhase::Purchase,
            openapi_gen::TurnPhaseLive::CombatMove => TurnPhase::CombatMove,
            openapi_gen::TurnPhaseLive::CommitInterceptors => TurnPhase::CommitInterceptors,
            openapi_gen::TurnPhaseLive::CombatSelectBattle => TurnPhase::CombatSelectBattle,
            openapi_gen::TurnPhaseLive::CombatSelectBombardment => TurnPhase::CombatSelectBombardment,
            openapi_gen::TurnPhaseLive::CombatBombardCasualties => TurnPhase::CombatBombardCasualties,
            openapi_gen::TurnPhaseLive::CombatAaaCasualties => TurnPhase::CombatAaaCasualties,
            openapi_gen::TurnPhaseLive::CombatAttackerSubmerge => TurnPhase::CombatAttackerSubmerge,
            openapi_gen::TurnPhaseLive::CombatDefenderSubmerge => TurnPhase::CombatDefenderSubmerge,
            openapi_gen::TurnPhaseLive::CombatDefenderFirstStrikeCasualties => TurnPhase::CombatDefenderFirstStrikeCasualties,
            openapi_gen::TurnPhaseLive::CombatAttackerFirstStrikeCasualties => TurnPhase::CombatAttackerFirstStrikeCasualties,
            openapi_gen::TurnPhaseLive::CombatDefenderCasualties => TurnPhase::CombatDefenderCasualties,
            openapi_gen::TurnPhaseLive::CombatAttackerCasualties => TurnPhase::CombatAttackerCasualties,
            openapi_gen::TurnPhaseLive::CombatAttackerDecision => TurnPhase::CombatAttackerDecision,
            openapi_gen::TurnPhaseLive::StrategicBombingDefenderCasualties => TurnPhase::StrategicBombingDefenderCasualties,
            openapi_gen::TurnPhaseLive::StrategicBombingAttackerCasualties => TurnPhase::StrategicBombingAttackerCasualties,
            openapi_gen::TurnPhaseLive::StrategicBombingAaaCasualties => TurnPhase::StrategicBombingAaaCasualties,
            openapi_gen::TurnPhaseLive::StrandedAircraftLanding => TurnPhase::StrandedAircraftLanding,
            openapi_gen::TurnPhaseLive::NoncombatMove => TurnPhase::NoncombatMove,
            openapi_gen::TurnPhaseLive::Mobilization => TurnPhase::Mobilization,
        },
        openapi_gen::TurnPhase::TurnPhaseGameOver(over) => TurnPhase::GameOver {
            victor: AllianceId::new(over.victor),
        },
    }
}

fn battle_kind_from_openapi(kind: openapi_gen::BattleKind) -> BattleKind {
    match kind {
        openapi_gen::BattleKind::Amphibious => BattleKind::Amphibious,
        openapi_gen::BattleKind::StrategicBombing => BattleKind::StrategicBombing,
        openapi_gen::BattleKind::Regular => BattleKind::Regular,
    }
}

fn battle_kind_to_openapi(kind: BattleKind) -> openapi_gen::BattleKind {
    match kind {
        BattleKind::Amphibious => openapi_gen::BattleKind::Amphibious,
        BattleKind::StrategicBombing => openapi_gen::BattleKind::StrategicBombing,
        BattleKind::Regular => openapi_gen::BattleKind::Regular,
    }
}

pub(crate) fn combat_hits_to_openapi(hits: &CombatHits) -> openapi_gen::CombatHits {
    let mut additional_properties = BTreeMap::new();
    for (unit_id, count) in &hits.by_unit {
        additional_properties.insert(unit_id.get().to_string(), *count);
    }
    openapi_gen::CombatHits {
        by_unit: openapi_gen::CombatHitsByUnit { additional_properties },
    }
}

fn borrowed_unit_stacks_to_openapi(catalogs: &Catalogs, stacks: &UnitStacks<'_>) -> openapi_gen::UnitStacks {
    UnitStacks::to_wire(&catalogs, stacks)
}

fn control_to_openapi(control: &BTreeMap<TerritoryDef<'_>, PowerDef<'_>>) -> openapi_gen::GameStateControl {
    let mut additional_properties = BTreeMap::new();
    for (territory, power) in control {
        additional_properties.insert(territory.id.get().to_string(), power.id.get());
    }
    openapi_gen::GameStateControl { additional_properties }
}

fn placed_stacks_to_territory_unit_stacks(catalogs: &Catalogs, stacks: &PlacedUnitStacks<'_>) -> openapi_gen::TerritoryUnitStacks {
    let mut additional_properties = BTreeMap::new();
    for (territory, unit_stacks) in stacks.iter() {
        additional_properties.insert(territory.id.get().to_string(), Box::new(borrowed_unit_stacks_to_openapi(catalogs, unit_stacks)));
    }
    openapi_gen::TerritoryUnitStacks { additional_properties }
}

fn board_to_openapi(catalogs: &Catalogs, board: &BoardPlacements<'_>) -> openapi_gen::GameStateBoard {
    openapi_gen::GameStateBoard {
        default: placed_stacks_to_territory_unit_stacks(catalogs, &board[BoardLayer::Default]),
        structure_airspace: placed_stacks_to_territory_unit_stacks(catalogs, &board[BoardLayer::StructureAirspace]),
        beaches: placed_stacks_to_territory_unit_stacks(catalogs, &board[BoardLayer::Beaches]),
        retreated: placed_stacks_to_territory_unit_stacks(catalogs, &board[BoardLayer::Retreated]),
    }
}

fn active_battle_to_openapi(catalogs: &Catalogs, battle: &ActiveBattle<'_>) -> openapi_gen::ActiveBattle {
    openapi_gen::ActiveBattle {
        territory: battle.territory.id.get(),
        kind: battle_kind_to_openapi(battle.kind),
        attacker_hits: combat_hits_to_openapi(&battle.attacker_hits),
        defender_hits: combat_hits_to_openapi(&battle.defender_hits),
        roll_seed: battle.roll_seed.as_ref().map(RollSeed::to_hex),
        defender_actor: battle.defender_actor.id.get(),
        staged_casualties: layered_unit_stacks_to_openapi(catalogs, &battle.staged_casualties),
        amphibious_target: battle.amphibious_target.map(|territory| territory.id.get()),
    }
}

fn turn_history_to_openapi(history: &TurnHistory<'_>) -> openapi_gen::TurnHistory {
    let mut combat_attack_sources = BTreeMap::new();
    for (battle, sources) in history.combat_attack_sources() {
        let mut ids: Vec<u16> = sources.iter().map(|id| id.get()).collect();
        ids.sort_unstable();
        combat_attack_sources.insert(battle.get().to_string(), ids);
    }
    let mut sea_friendly_at_turn_start: Vec<u16> = history.sea_friendly_at_turn_start().iter().map(|id| id.get()).collect();
    sea_friendly_at_turn_start.sort_unstable();
    let mut disengaged_territories: Vec<u16> = history.disengaged_territories().iter().map(|id| id.get()).collect();
    disengaged_territories.sort_unstable();
    let mut sbr_interceptor_commit_done: Vec<u16> = history.sbr_interceptor_commit_done().iter().map(|id| id.get()).collect();
    sbr_interceptor_commit_done.sort_unstable();
    openapi_gen::TurnHistory {
        control_at_turn_start: openapi_gen::TurnHistoryControlAtTurnStart {
            additional_properties: control_to_openapi(history.control_at_turn_start()).additional_properties,
        },
        sea_friendly_at_turn_start,
        combat_unloads: history.combat_unloads().iter().map(|&(sea, land, count)| vec![sea.get(), land.get(), count]).collect(),
        combat_attack_sources: openapi_gen::TurnHistoryCombatAttackSources {
            additional_properties: combat_attack_sources,
        },
        concluded_combats: history.concluded_combats().iter().map(|id| id.get()).collect(),
        disengaged_territories,
        sbr_interceptor_commit_done,
    }
}

/// Rebuild live [`TurnHistory`] from the OpenAPI wire snapshot.
pub fn turn_history_from_openapi<'a>(catalogs: &'a Catalogs, wire: &openapi_gen::TurnHistory) -> Result<TurnHistory<'a>, ConvertError> {
    let mut control_at_turn_start = BTreeMap::new();
    for (key, power_id) in &wire.control_at_turn_start.additional_properties {
        let territory_id = parse_territory_key(key, TerritoryKeyContext::TurnHistoryControl)?;
        let territory = TerritoryDef::from_wire(&catalogs, &(territory_id)).map_err(ConvertError::from_validate)?;
        let power = PowerDef::from_wire(&catalogs, &(PowerId::new(*power_id))).map_err(ConvertError::from_validate)?;
        control_at_turn_start.insert(territory, power);
    }

    let mut sea_friendly_at_turn_start = BTreeSet::new();
    for &sea in &wire.sea_friendly_at_turn_start {
        let sea_id = TerritoryId::new(sea);
        let territory = TerritoryDef::from_wire(&catalogs, &(sea_id)).map_err(ConvertError::from_validate)?;
        if territory.kind != crate::domain::api::openapi_gen::TerritoryKind::Sea {
            return Err(ConvertError::InvalidWire(format!("sea_friendly_at_turn_start entry `{sea}` is not a sea zone")));
        }
        sea_friendly_at_turn_start.insert(sea_id);
    }

    let mut combat_unloads = Vec::with_capacity(wire.combat_unloads.len());
    for entry in &wire.combat_unloads {
        if entry.len() != 3 {
            return Err(ConvertError::InvalidWire(format!(
                "combat_unloads entry must be [sea, land, count], got {} ids",
                entry.len()
            )));
        }
        let sea = TerritoryId::new(entry[0]);
        let land = TerritoryId::new(entry[1]);
        let count = entry[2];
        TerritoryDef::from_wire(&catalogs, &(sea)).map_err(ConvertError::from_validate)?;
        TerritoryDef::from_wire(&catalogs, &(land)).map_err(ConvertError::from_validate)?;
        combat_unloads.push((sea, land, count));
    }

    let mut combat_attack_sources = BTreeMap::new();
    for (key, sources) in &wire.combat_attack_sources.additional_properties {
        let battle = parse_territory_key(key, TerritoryKeyContext::TurnHistoryAttackSources)?;
        TerritoryDef::from_wire(&catalogs, &(battle)).map_err(ConvertError::from_validate)?;
        let mut set = BTreeSet::new();
        for &source in sources {
            let source_id = TerritoryId::new(source);
            TerritoryDef::from_wire(&catalogs, &(source_id)).map_err(ConvertError::from_validate)?;
            set.insert(source_id);
        }
        combat_attack_sources.insert(battle, set);
    }

    let mut concluded_combats = BTreeSet::new();
    for &territory in &wire.concluded_combats {
        let territory_id = TerritoryId::new(territory);
        TerritoryDef::from_wire(&catalogs, &(territory_id)).map_err(ConvertError::from_validate)?;
        concluded_combats.insert(territory_id);
    }

    let mut disengaged_territories = BTreeSet::new();
    for &territory in &wire.disengaged_territories {
        let territory_id = TerritoryId::new(territory);
        TerritoryDef::from_wire(&catalogs, &(territory_id)).map_err(ConvertError::from_validate)?;
        disengaged_territories.insert(territory_id);
    }

    let mut sbr_interceptor_commit_done = BTreeSet::new();
    for &power in &wire.sbr_interceptor_commit_done {
        let power_id = PowerId::new(power);
        PowerDef::from_wire(&catalogs, &(power_id)).map_err(ConvertError::from_validate)?;
        sbr_interceptor_commit_done.insert(power_id);
    }

    Ok(TurnHistory::from_parts(
        control_at_turn_start,
        sea_friendly_at_turn_start,
        combat_unloads,
        combat_attack_sources,
        concluded_combats,
        disengaged_territories,
        sbr_interceptor_commit_done,
    ))
}

pub fn game_state_to_openapi(catalogs: &Catalogs, state: &GameState<'_>) -> Result<openapi_gen::GameState, ConvertError> {
    Ok(openapi_gen::GameState {
        control: control_to_openapi(&state.control),
        board: board_to_openapi(catalogs, &state.board),
        structures: {
            let mut additional_properties = BTreeMap::new();
            for (territory_id, placement) in PlacedStructures::to_wire(&catalogs, &state.structures) {
                additional_properties.insert(territory_id.get().to_string(), placement);
            }
            openapi_gen::GameStateStructures { additional_properties }
        },
        ipc: state.ipc.clone(),
        current_power: state.current_power().id.get(),
        phase: turn_phase_to_openapi(state.phase),
        pending_purchases: Purchases::to_wire(&catalogs, &state.pending_purchases),
        active_battle: state.active_battle.as_ref().map(|battle| active_battle_to_openapi(catalogs, battle)),
        turn_history: turn_history_to_openapi(&state.turn_history),
        sbr_escorts_interceptors: Some(state.sbr_escorts_interceptors),
    })
}

fn control_from_openapi<'a>(
    catalogs: &'a Catalogs,
    control: &openapi_gen::GameStateControl,
    context: TerritoryKeyContext,
) -> Result<BTreeMap<TerritoryDef<'a>, PowerDef<'a>>, ConvertError> {
    let mut out = BTreeMap::new();
    for (key, power_id) in &control.additional_properties {
        let territory_id = parse_territory_key(key, context)?;
        let territory = TerritoryDef::from_wire(&catalogs, &(territory_id)).map_err(ConvertError::from_validate)?;
        let power = PowerDef::from_wire(&catalogs, &(PowerId::new(*power_id))).map_err(ConvertError::from_validate)?;
        out.insert(territory, power);
    }
    Ok(out)
}

fn game_state_stacks_from_openapi<'a>(
    catalogs: &'a Catalogs,
    stacks: &BTreeMap<String, Box<openapi_gen::UnitStacks>>,
    context: TerritoryKeyContext,
) -> Result<PlacedUnitStacks<'a>, ConvertError> {
    let mut placements = BTreeMap::new();
    for (key, unit_stacks) in stacks {
        let territory = parse_territory_key(key, context)?;
        TerritoryDef::from_wire(&catalogs, &(territory)).map_err(ConvertError::from_validate)?;
        if !unit_stacks.is_empty() {
            placements.insert(territory, unit_stacks.as_ref().clone());
        }
    }
    PlacedUnitStacks::from_wire(&catalogs, &placements).map_err(ConvertError::from_validate)
}

fn board_from_openapi<'a>(catalogs: &'a Catalogs, board: &openapi_gen::GameStateBoard) -> Result<BoardPlacements<'a>, ConvertError> {
    let mut out = empty_board_placements();
    out[BoardLayer::Default] = game_state_stacks_from_openapi(catalogs, &board.default.additional_properties, TerritoryKeyContext::GameStateBoardDefault)?;
    out[BoardLayer::StructureAirspace] = game_state_stacks_from_openapi(
        catalogs,
        &board.structure_airspace.additional_properties,
        TerritoryKeyContext::GameStateBoardAirspace,
    )?;
    out[BoardLayer::Beaches] = game_state_stacks_from_openapi(catalogs, &board.beaches.additional_properties, TerritoryKeyContext::GameStateBoardBeaches)?;
    out[BoardLayer::Retreated] =
        game_state_stacks_from_openapi(catalogs, &board.retreated.additional_properties, TerritoryKeyContext::GameStateBoardRetreated)?;
    Ok(out)
}

fn structures_from_openapi<'a>(catalogs: &'a Catalogs, structures: &openapi_gen::GameStateStructures) -> Result<PlacedStructures<'a>, ConvertError> {
    let mut placements = BTreeMap::new();
    for (key, placement) in &structures.additional_properties {
        let territory = parse_territory_key(key, TerritoryKeyContext::GameStateStructures)?;
        TerritoryDef::from_wire(&catalogs, &(territory)).map_err(ConvertError::from_validate)?;
        placements.insert(territory, placement.clone());
    }
    PlacedStructures::from_wire(&catalogs, &placements).map_err(ConvertError::from_validate)
}

fn combat_hits_from_openapi(hits: &openapi_gen::CombatHits) -> Result<CombatHits, ConvertError> {
    let mut by_unit = BTreeMap::new();
    for (key, count) in &hits.by_unit.additional_properties {
        let unit_id = key.parse::<u16>().map(UnitId::new).map_err(|_| ConvertError::InvalidWire(format!("invalid combat hit unit id `{key}`")))?;
        by_unit.insert(unit_id, *count);
    }
    Ok(CombatHits { by_unit })
}

fn parse_roll_seed(hex: &str) -> Result<RollSeed, ConvertError> {
    RollSeed::from_hex(hex).ok_or_else(|| ConvertError::InvalidWire(format!("invalid roll seed {hex:?}")))
}

fn active_battle_from_openapi<'a>(catalogs: &'a Catalogs, battle: &openapi_gen::ActiveBattle) -> Result<ActiveBattle<'a>, ConvertError> {
    let territory = TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(battle.territory))).map_err(ConvertError::from_validate)?;
    let defender_actor = PowerDef::from_wire(&catalogs, &(PowerId::new(battle.defender_actor))).map_err(ConvertError::from_validate)?;
    Ok(ActiveBattle {
        territory,
        kind: battle_kind_from_openapi(battle.kind.clone()),
        attacker_hits: combat_hits_from_openapi(&battle.attacker_hits)?,
        defender_hits: combat_hits_from_openapi(&battle.defender_hits)?,
        roll_seed: battle.roll_seed.as_deref().map(parse_roll_seed).transpose()?,
        defender_actor,
        staged_casualties: layered_unit_stacks_from_openapi(catalogs, &battle.staged_casualties)?,
        amphibious_target: battle
            .amphibious_target
            .map(|id| TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(id))).map_err(ConvertError::from_validate))
            .transpose()?,
    })
}

/// Rebuild live [`GameState`] from an OpenAPI wire snapshot.
///
/// Derived pending battles are not on the wire; use [`GameState::pending_battles`] after decode.
pub fn game_state_from_openapi<'a>(catalogs: &'a Catalogs, wire: &openapi_gen::GameState) -> Result<GameState<'a>, ConvertError> {
    if wire.ipc.len() != catalogs.power_index_span() {
        return Err(ConvertError::InvalidWire(format!(
            "ipc length {} does not match power index span {}",
            wire.ipc.len(),
            catalogs.power_index_span()
        )));
    }

    let control = control_from_openapi(catalogs, &wire.control, TerritoryKeyContext::GameStateControl)?;
    let board = board_from_openapi(catalogs, &wire.board)?;
    let structures = structures_from_openapi(catalogs, &wire.structures)?;
    let current_power = PowerDef::from_wire(&catalogs, &(PowerId::new(wire.current_power))).map_err(ConvertError::from_validate)?;
    let pending_purchases = Purchases::from_wire(&catalogs, &wire.pending_purchases).map_err(ConvertError::from_validate)?;
    let active_battle = wire.active_battle.as_ref().map(|battle| active_battle_from_openapi(catalogs, battle)).transpose()?;
    let turn_history = turn_history_from_openapi(catalogs, &wire.turn_history)?;

    let mut state = GameState::from_parts(
        control,
        board,
        structures,
        wire.ipc.clone(),
        current_power,
        turn_phase_from_openapi(wire.phase.clone()),
        pending_purchases,
        active_battle,
        turn_history,
    );
    state.sbr_escorts_interceptors = wire.sbr_escorts_interceptors.unwrap_or(false);
    Ok(state)
}

pub fn wire_stack_power(stack: &openapi_gen::UnitStack) -> PowerId {
    PowerId::new(stack.power)
}

pub fn wire_stack_unit(stack: &openapi_gen::UnitStack) -> UnitId {
    UnitId::new(stack.unit)
}

pub fn wire_stack_count(stack: &openapi_gen::UnitStack) -> u16 {
    stack.count
}

pub fn wire_stack_moved(stack: &openapi_gen::UnitStack) -> bool {
    stack.moved.unwrap_or(false)
}

pub fn wire_stack_cargo(stack: &openapi_gen::UnitStack) -> Option<&openapi_gen::UnitStacks> {
    stack.abilities.cargo.as_deref()
}

fn wire_stacks_equal(a: &openapi_gen::UnitStacks, b: &openapi_gen::UnitStacks) -> bool {
    a.len() == b.len() && a.iter().zip(b.iter()).all(|(left, right)| wire_stack_full_equal(left, right))
}

fn wire_stack_full_equal(a: &openapi_gen::UnitStack, b: &openapi_gen::UnitStack) -> bool {
    wire_stack_same_identity(a, b)
        && a.count == b.count
        && match (wire_stack_cargo(a), wire_stack_cargo(b)) {
            (None, None) => true,
            (Some(left), Some(right)) => wire_stacks_equal(left, right),
            _ => false,
        }
}

fn wire_abilities_equal(a: &openapi_gen::AbilityState, b: &openapi_gen::AbilityState) -> bool {
    match (a.cargo.as_deref(), b.cargo.as_deref()) {
        (None, None) => {}
        (Some(left), Some(right)) if wire_stacks_equal(left, right) => {}
        _ => return false,
    }
    a.fuel == b.fuel && a.sustain_damage == b.sustain_damage && a.bombarded == b.bombarded
}

pub fn wire_stack_new(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack {
        power: power.into().get(),
        unit: unit.into().get(),
        count,
        moved: None,
        abilities: Box::new(openapi_gen::AbilityState::default()),
    }
}

pub fn wire_stack_carrier(power: impl Into<PowerId>, unit: impl Into<UnitId>, cargo: openapi_gen::UnitStacks) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack {
        power: power.into().get(),
        unit: unit.into().get(),
        count: 1,
        moved: None,
        abilities: Box::new(openapi_gen::AbilityState {
            cargo: Some(Box::new(cargo)),
            fuel: None,
            sustain_damage: None,
            bombarded: None,
        }),
    }
}

pub fn wire_stack_aircraft(power: impl Into<PowerId>, unit: impl Into<UnitId>, count: u16, fuel: u16) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack {
        power: power.into().get(),
        unit: unit.into().get(),
        count,
        moved: None,
        abilities: Box::new(openapi_gen::AbilityState {
            cargo: None,
            fuel: Some(i64::from(fuel)),
            sustain_damage: None,
            bombarded: None,
        }),
    }
}

fn wire_stack_same_unit_identity(a: &openapi_gen::UnitStack, b: &openapi_gen::UnitStack) -> bool {
    wire_stack_power(a) == wire_stack_power(b) && wire_stack_unit(a) == wire_stack_unit(b) && wire_abilities_equal(&a.abilities, &b.abilities)
}

fn wire_stack_same_identity(a: &openapi_gen::UnitStack, b: &openapi_gen::UnitStack) -> bool {
    wire_stack_same_unit_identity(a, b) && wire_stack_moved(a) == wire_stack_moved(b)
}

fn wire_stack_with_count(stack: &openapi_gen::UnitStack, count: u16) -> openapi_gen::UnitStack {
    openapi_gen::UnitStack { count, ..stack.clone() }
}

/// Merge two wire stacks when they share merge identity (setup validation).
pub fn wire_stack_try_add(a: &openapi_gen::UnitStack, b: &openapi_gen::UnitStack) -> Result<openapi_gen::UnitStack, StackError> {
    if !wire_stack_same_identity(a, b) {
        return Err(StackError::Incompatible);
    }
    wire_stack_try_add_count(a, wire_stack_count(b))
}

pub fn wire_stack_try_add_count(stack: &openapi_gen::UnitStack, count: u16) -> Result<openapi_gen::UnitStack, StackError> {
    Ok(wire_stack_with_count(stack, wire_stack_count(stack).saturating_add(count)))
}

/// Build wire-format stacks, dropping zero-count entries.
pub fn unit_stacks_from_wire(stacks: impl IntoIterator<Item = openapi_gen::UnitStack>) -> openapi_gen::UnitStacks {
    stacks.into_iter().filter(|stack| wire_stack_count(stack) > 0).map(|stack| Box::new(stack)).collect()
}

/// Single non-zero stack as wire-format stacks.
pub fn unit_stacks_single(stack: openapi_gen::UnitStack) -> openapi_gen::UnitStacks {
    unit_stacks_from_wire([stack])
}

pub fn wire_travel(territory: impl Into<TerritoryId>) -> openapi_gen::MoveAction {
    openapi_gen::MoveAction::MoveActionTravel(openapi_gen::MoveActionTravel {
        territory: territory.into().get(),
    })
}

pub fn wire_load(territory: impl Into<TerritoryId>, cargo: openapi_gen::UnitStack) -> openapi_gen::MoveAction {
    openapi_gen::MoveAction::MoveActionLoad(openapi_gen::MoveActionLoad {
        territory: territory.into().get(),
        cargo: Box::new(cargo),
    })
}

pub fn wire_unload(territory: impl Into<TerritoryId>) -> openapi_gen::MoveAction {
    openapi_gen::MoveAction::MoveActionUnload(openapi_gen::MoveActionUnload {
        territory: territory.into().get(),
    })
}

pub fn wire_travel_path(
    origin: impl Into<TerritoryId>,
    destinations: impl IntoIterator<Item = impl Into<TerritoryId>>,
    stack: openapi_gen::UnitStack,
) -> openapi_gen::UnitMove {
    wire_move_with_actions(origin, destinations.into_iter().map(|t| wire_travel(t)), stack)
}

/// Build a move: first territory id is `origin`, remaining ids are consecutive `Travel` steps.
pub fn wire_move_new(territories: impl IntoIterator<Item = impl Into<TerritoryId>>, stack: openapi_gen::UnitStack) -> openapi_gen::UnitMove {
    let mut iter = territories.into_iter().map(Into::into);
    let origin = iter.next().expect("unit move requires at least an origin territory");
    wire_travel_path(origin, iter, stack)
}

pub fn wire_move_with_actions(
    origin: impl Into<TerritoryId>,
    path: impl IntoIterator<Item = openapi_gen::MoveAction>,
    stack: openapi_gen::UnitStack,
) -> openapi_gen::UnitMove {
    openapi_gen::UnitMove {
        origin: origin.into().get(),
        path: path.into_iter().collect(),
        stack: Box::new(stack),
    }
}

pub fn validate_wire_move(mv: &openapi_gen::UnitMove) -> Result<(), ConvertError> {
    if mv.path.is_empty() {
        return Err(ConvertError::EmptyMovementPath);
    }
    if mv.path.len() > MAX_UNIT_MOVE_PATH_LEN {
        return Err(ConvertError::MovementPathTooLong);
    }
    Ok(())
}

pub fn validate_wire_moves(moves: &[openapi_gen::UnitMove]) -> Result<(), ConvertError> {
    for unit_move in moves {
        validate_wire_move(unit_move)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackOrderWire {
    Press,
    Retreat(Option<TerritoryId>),
}

pub fn attack_order_wire_from_openapi(order: &openapi_gen::AttackOrder) -> AttackOrderWire {
    match order {
        openapi_gen::AttackOrder::AttackOrderPress(_) => AttackOrderWire::Press,
        openapi_gen::AttackOrder::AttackOrderRetreat(retreat) => AttackOrderWire::Retreat(retreat.territory.map(TerritoryId::new)),
    }
}

pub fn parse_ruleset_unit_setup(setup: &openapi_gen::RulesetOverlayUnitSetup) -> Result<BTreeMap<TerritoryId, openapi_gen::UnitStacks>, ConvertError> {
    let mut out = BTreeMap::new();
    for (key, stacks) in &setup.additional_properties {
        let territory = key.parse::<u16>().map_err(|_| ConvertError::InvalidTerritoryKey {
            key: key.clone(),
            context: TerritoryKeyContext::UnitSetup,
        })?;
        if !stacks.is_empty() {
            out.insert(TerritoryId::new(territory), stacks.as_ref().clone());
        }
    }
    Ok(out)
}

pub fn ruleset_unit_setup_to_wire(setup: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>) -> openapi_gen::RulesetOverlayUnitSetup {
    let mut additional_properties = BTreeMap::new();
    for (territory, stacks) in setup {
        if !stacks.is_empty() {
            additional_properties.insert(territory.get().to_string(), Box::new(stacks.clone()));
        }
    }
    openapi_gen::RulesetOverlayUnitSetup { additional_properties }
}

pub fn parse_ruleset_structure_setup(
    setup: &openapi_gen::RulesetOverlayStructureSetup,
) -> Result<BTreeMap<TerritoryId, openapi_gen::StructurePlacement>, ConvertError> {
    let mut out = BTreeMap::new();
    for (key, placement) in &setup.additional_properties {
        let territory = key.parse::<u16>().map_err(|_| ConvertError::InvalidTerritoryKey {
            key: key.clone(),
            context: TerritoryKeyContext::StructureSetup,
        })?;
        out.insert(TerritoryId::new(territory), placement.clone());
    }
    Ok(out)
}

pub fn ruleset_structure_setup_to_wire(setup: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>) -> openapi_gen::RulesetOverlayStructureSetup {
    let mut additional_properties = BTreeMap::new();
    for (territory, placement) in setup {
        additional_properties.insert(territory.get().to_string(), placement.clone());
    }
    openapi_gen::RulesetOverlayStructureSetup { additional_properties }
}

/// Wire mobilization placements: industrial-complex territory → destination territory → stacks.
pub type WireMobilizationPlacements = BTreeMap<TerritoryId, BTreeMap<TerritoryId, openapi_gen::UnitStacks>>;

pub fn parse_mobilization_placements(placements: &openapi_gen::MobilizationActionPlacements) -> Result<WireMobilizationPlacements, ConvertError> {
    let mut out = BTreeMap::new();
    for (key, destinations) in &placements.additional_properties {
        let factory = parse_territory_key(key, TerritoryKeyContext::UnitStackPlacements)?;
        let dest_map = parse_territory_unit_stacks_wire(&destinations.additional_properties)?;
        if !dest_map.is_empty() {
            out.insert(factory, dest_map);
        }
    }
    Ok(out)
}

fn parse_territory_key(key: &str, context: TerritoryKeyContext) -> Result<TerritoryId, ConvertError> {
    let territory = key.parse::<u16>().map_err(|_| ConvertError::InvalidTerritoryKey { key: key.to_string(), context })?;
    Ok(TerritoryId::new(territory))
}

fn parse_territory_unit_stacks_wire(
    placements: &BTreeMap<String, Box<openapi_gen::UnitStacks>>,
) -> Result<BTreeMap<TerritoryId, openapi_gen::UnitStacks>, ConvertError> {
    let mut out = BTreeMap::new();
    for (key, stacks) in placements {
        let territory = parse_territory_key(key, TerritoryKeyContext::UnitStackPlacements)?;
        if !stacks.is_empty() {
            out.insert(territory, stacks.as_ref().clone());
        }
    }
    Ok(out)
}

fn placed_unit_stacks_from_territory_unit_stacks<'a>(
    catalogs: &'a Catalogs,
    wire: &openapi_gen::TerritoryUnitStacks,
) -> Result<PlacedUnitStacks<'a>, ConvertError> {
    let placements = parse_territory_unit_stacks_wire(&wire.additional_properties)?;
    PlacedUnitStacks::from_wire(&catalogs, &placements).map_err(ConvertError::from_validate)
}

pub fn placed_unit_stacks_to_openapi(placements: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>) -> openapi_gen::PlacedUnitStacks {
    let mut additional_properties = BTreeMap::new();
    for (territory, stacks) in placements {
        if !stacks.is_empty() {
            additional_properties.insert(territory.get().to_string(), Box::new(stacks.clone()));
        }
    }
    openapi_gen::PlacedUnitStacks { additional_properties }
}

pub fn mobilization_placements_to_openapi(placements: &WireMobilizationPlacements) -> openapi_gen::MobilizationActionPlacements {
    let mut additional_properties = BTreeMap::new();
    for (factory, destinations) in placements {
        let inner = placed_unit_stacks_to_openapi(destinations);
        if !inner.additional_properties.is_empty() {
            additional_properties.insert(factory.get().to_string(), inner);
        }
    }
    openapi_gen::MobilizationActionPlacements { additional_properties }
}

/// Resolve a wire unit move into catalog borrows from `catalogs`.
pub fn unit_move_from_openapi<'a>(catalogs: &'a Catalogs, mv: &openapi_gen::UnitMove) -> Result<UnitMove<'a>, ConvertError> {
    let stack = UnitStack::from_wire(&catalogs, mv.stack.as_ref()).map_err(ConvertError::from_validate)?;
    let origin = TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(mv.origin))).map_err(ConvertError::from_validate)?;
    let mut path = Vec::with_capacity(mv.path.len());
    for step in &mv.path {
        path.push(move_action_from_openapi(catalogs, step)?);
    }
    UnitMove::new(origin, path, stack).map_err(|err| ConvertError::from_movement_wire(catalogs, err))
}

fn bombard_selection_from_openapi<'a>(catalogs: &'a Catalogs, selection: &openapi_gen::BombardSelection) -> Result<BombardSelection<'a>, ConvertError> {
    Ok(BombardSelection {
        sea: TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(selection.sea))).map_err(ConvertError::from_validate)?,
        land: TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(selection.land))).map_err(ConvertError::from_validate)?,
        stack: UnitStack::from_wire(&catalogs, selection.stack.as_ref()).map_err(ConvertError::from_validate)?,
    })
}

fn move_action_from_openapi<'a>(catalogs: &'a Catalogs, step: &openapi_gen::MoveAction) -> Result<MoveAction<'a>, ConvertError> {
    Ok(match step {
        openapi_gen::MoveAction::MoveActionTravel(travel) => {
            MoveAction::Travel(TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(travel.territory))).map_err(ConvertError::from_validate)?)
        }
        openapi_gen::MoveAction::MoveActionLoad(load) => MoveAction::Load {
            territory: TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(load.territory))).map_err(ConvertError::from_validate)?,
            cargo: UnitStack::from_wire(&catalogs, load.cargo.as_ref()).map_err(ConvertError::from_validate)?,
        },
        openapi_gen::MoveAction::MoveActionUnload(unload) => {
            MoveAction::Unload(TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(unload.territory))).map_err(ConvertError::from_validate)?)
        }
    })
}

/// Resolve wire unit moves into catalog borrows from `catalogs`.
pub fn unit_moves_from_openapi<'a>(catalogs: &'a Catalogs, moves: &[openapi_gen::UnitMove]) -> Result<UnitMoves<'a>, ConvertError> {
    let mut out = Vec::with_capacity(moves.len());
    for unit_move in moves {
        out.push(unit_move_from_openapi(catalogs, unit_move)?);
    }
    Ok(UnitMoves::new(out))
}

pub fn combat_move_orders_from_openapi<'a>(catalogs: &'a Catalogs, action: &openapi_gen::PhaseActionCombatMove) -> Result<CombatMoveOrders<'a>, ConvertError> {
    let mut disengaged = BTreeSet::new();
    for &id in &action.disengaged_territories {
        disengaged.insert(TerritoryDef::from_wire(catalogs, &(TerritoryId::new(id))).map_err(ConvertError::from_validate)?);
    }
    Ok(CombatMoveOrders::new(
        unit_moves_from_openapi(catalogs, &action.moves)?,
        unit_moves_from_openapi(catalogs, &action.strategic_bombing_moves)?,
        disengaged,
    ))
}

/// Resolve wire purchase orders into catalog borrows from `catalogs`.
pub fn purchase_action_from_openapi<'a>(catalogs: &'a Catalogs, orders: &openapi_gen::Purchases) -> Result<PurchaseAction<'a>, ConvertError> {
    Ok(PurchaseAction::new(
        Purchases::from_wire(&catalogs, orders).map_err(ConvertError::from_validate)?,
    ))
}

/// Resolve wire mobilization placements into catalog borrows from `catalogs`.
pub fn mobilization_action_from_openapi<'a>(
    catalogs: &'a Catalogs,
    placements: &WireMobilizationPlacements,
    structure_placements: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
) -> Result<MobilizationAction<'a>, ConvertError> {
    let mut unit_placements = BTreeMap::new();
    for (factory_id, destinations) in placements {
        let factory = TerritoryDef::from_wire(&catalogs, &(*factory_id)).map_err(ConvertError::from_validate)?;
        let placed = PlacedUnitStacks::from_wire(&catalogs, destinations).map_err(ConvertError::from_validate)?;
        unit_placements.insert(factory, placed);
    }
    let mut resolved_structures = BTreeMap::new();
    for (territory_id, placement) in structure_placements {
        let territory = TerritoryDef::from_wire(&catalogs, &(*territory_id)).map_err(ConvertError::from_validate)?;
        let resolved = StructurePlacement::from_wire(&catalogs, placement).map_err(ConvertError::from_validate)?;
        resolved_structures.insert(territory, resolved);
    }
    Ok(MobilizationAction::new(unit_placements, resolved_structures))
}

/// Resolve a wire attack order into catalog borrows from `catalogs`.
pub fn attack_order_from_openapi<'a>(catalogs: &'a Catalogs, order: &openapi_gen::AttackOrder) -> Result<AttackOrder<'a>, ConvertError> {
    match attack_order_wire_from_openapi(order) {
        AttackOrderWire::Press => Ok(AttackOrder::Press),
        AttackOrderWire::Retreat(None) => Ok(AttackOrder::Retreat(None)),
        AttackOrderWire::Retreat(Some(territory)) => Ok(AttackOrder::Retreat(Some(
            TerritoryDef::from_wire(&catalogs, &(territory)).map_err(ConvertError::from_validate)?,
        ))),
    }
}

/// Resolve an OpenAPI wire action into catalog borrows from `catalogs`.
///
/// This is the trust boundary for action payloads: unknown ids become
/// [`ConvertError::UnknownPower`] / [`UnknownUnit`](ConvertError::UnknownUnit) /
/// [`UnknownTerritory`](ConvertError::UnknownTerritory). After a successful resolve,
/// engine code may treat the returned refs as belonging to `catalogs`.
pub fn phase_action_from_openapi<'a>(
    catalogs: &'a Catalogs,
    _ruleset: &Ruleset<'a>,
    action: &openapi_gen::PhaseAction,
) -> Result<PhaseAction<'a>, ConvertError> {
    let _ = _ruleset;
    Ok(match action {
        openapi_gen::PhaseAction::PhaseActionPurchase(action) => PhaseAction::Purchase(purchase_action_from_openapi(catalogs, &action.orders)?),
        openapi_gen::PhaseAction::PhaseActionCombatMove(action) => {
            validate_wire_moves(&action.moves)?;
            validate_wire_moves(&action.strategic_bombing_moves)?;
            PhaseAction::CombatMove(combat_move_orders_from_openapi(catalogs, action)?)
        }
        openapi_gen::PhaseAction::PhaseActionCommitInterceptors(action) => {
            PhaseAction::CommitInterceptors(placed_unit_stacks_from_territory_unit_stacks(catalogs, &action.commit_interceptors)?)
        }
        openapi_gen::PhaseAction::PhaseActionResolveCombat(action) => PhaseAction::ResolveCombat {
            territory: TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(action.resolve_combat.territory))).map_err(ConvertError::from_validate)?,
            kind: battle_kind_from_openapi(action.resolve_combat.kind.clone()),
        },
        openapi_gen::PhaseAction::PhaseActionSelectBombardment(action) => {
            let mut selections = Vec::with_capacity(action.select_bombardment.len());
            for selection in &action.select_bombardment {
                selections.push(bombard_selection_from_openapi(catalogs, selection)?);
            }
            PhaseAction::SelectBombardment(selections)
        }
        openapi_gen::PhaseAction::PhaseActionSelectBombardCasualties(action) => {
            PhaseAction::SelectBombardCasualties(layered_unit_stacks_from_openapi(catalogs, &action.select_bombard_casualties)?)
        }
        openapi_gen::PhaseAction::PhaseActionSelectAaaCasualties(action) => {
            PhaseAction::SelectAaaCasualties(layered_unit_stacks_from_openapi(catalogs, &action.select_aaa_casualties)?)
        }
        openapi_gen::PhaseAction::PhaseActionSelectAttackerSubmerge(action) => {
            PhaseAction::SelectAttackerSubmerge(layered_unit_stacks_from_openapi(catalogs, &action.select_attacker_submerge)?)
        }
        openapi_gen::PhaseAction::PhaseActionSelectDefenderSubmerge(action) => {
            PhaseAction::SelectDefenderSubmerge(layered_unit_stacks_from_openapi(catalogs, &action.select_defender_submerge)?)
        }
        openapi_gen::PhaseAction::PhaseActionSelectDefenderFirstStrikeCasualties(action) => {
            PhaseAction::SelectDefenderFirstStrikeCasualties(layered_unit_stacks_from_openapi(catalogs, &action.select_defender_first_strike_casualties)?)
        }
        openapi_gen::PhaseAction::PhaseActionSelectAttackerFirstStrikeCasualties(action) => {
            PhaseAction::SelectAttackerFirstStrikeCasualties(layered_unit_stacks_from_openapi(catalogs, &action.select_attacker_first_strike_casualties)?)
        }
        openapi_gen::PhaseAction::PhaseActionSelectDefenderCasualties(action) => {
            PhaseAction::SelectDefenderCasualties(layered_unit_stacks_from_openapi(catalogs, &action.select_defender_casualties)?)
        }
        openapi_gen::PhaseAction::PhaseActionSelectAttackerCasualties(action) => {
            PhaseAction::SelectAttackerCasualties(layered_unit_stacks_from_openapi(catalogs, &action.select_attacker_casualties)?)
        }
        openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(action) => PhaseAction::AttackerCombatDecision {
            order: attack_order_from_openapi(catalogs, &action.order)?,
        },
        openapi_gen::PhaseAction::PhaseActionSelectStrategicBombingDefenderCasualties(action) => PhaseAction::SelectStrategicBombingDefenderCasualties(
            layered_unit_stacks_from_openapi(catalogs, &action.select_strategic_bombing_defender_casualties)?,
        ),
        openapi_gen::PhaseAction::PhaseActionSelectStrategicBombingAttackerCasualties(action) => PhaseAction::SelectStrategicBombingAttackerCasualties(
            layered_unit_stacks_from_openapi(catalogs, &action.select_strategic_bombing_attacker_casualties)?,
        ),
        openapi_gen::PhaseAction::PhaseActionSelectStrategicBombingAaaCasualties(action) => {
            PhaseAction::SelectStrategicBombingAaaCasualties(layered_unit_stacks_from_openapi(catalogs, &action.select_strategic_bombing_aaa_casualties)?)
        }
        openapi_gen::PhaseAction::PhaseActionStrandedAircraftLanding(action) => {
            validate_wire_moves(&action.moves)?;
            PhaseAction::StrandedAircraftLanding(unit_moves_from_openapi(catalogs, &action.moves)?)
        }
        openapi_gen::PhaseAction::PhaseActionNoncombatMove(action) => {
            validate_wire_moves(&action.moves)?;
            PhaseAction::NoncombatMove(unit_moves_from_openapi(catalogs, &action.moves)?)
        }
        openapi_gen::PhaseAction::PhaseActionMobilization(action) => {
            let placements = parse_mobilization_placements(&action.placements)?;
            let structure_placements = parse_mobilization_structure_placements(&action.structure_placements)?;
            PhaseAction::Mobilization(mobilization_action_from_openapi(catalogs, &placements, &structure_placements)?)
        }
    })
}

pub fn ruleset_from_openapi(file: openapi_gen::RulesetFile) -> Result<LoadedRuleset, Vec<ValidateError>> {
    LoadedRuleset::from_openapi(file)
}

pub fn ruleset_to_openapi(loaded: &LoadedRuleset) -> openapi_gen::RulesetFile {
    loaded.to_file()
}

pub fn parse_mobilization_structure_placements(
    placements: &openapi_gen::MobilizationActionStructurePlacements,
) -> Result<BTreeMap<TerritoryId, openapi_gen::StructurePlacement>, ConvertError> {
    let mut out = BTreeMap::new();
    for (key, placement) in &placements.additional_properties {
        let territory = key.parse::<u16>().map_err(|_| ConvertError::InvalidTerritoryKey {
            key: key.clone(),
            context: TerritoryKeyContext::StructureMobilizationPlacements,
        })?;
        out.insert(TerritoryId::new(territory), placement.clone());
    }
    Ok(out)
}

pub fn mobilization_structure_placements_to_openapi(
    placements: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
) -> openapi_gen::MobilizationActionStructurePlacements {
    let mut additional_properties = BTreeMap::new();
    for (territory, placement) in placements {
        additional_properties.insert(territory.get().to_string(), placement.clone());
    }
    openapi_gen::MobilizationActionStructurePlacements { additional_properties }
}

pub fn empty_purchases() -> openapi_gen::Purchases {
    openapi_gen::Purchases {
        units: Box::new(Vec::new()),
        structures: Vec::new(),
        repairs: openapi_gen::StructureRepairs {
            additional_properties: BTreeMap::new(),
        },
    }
}

pub fn purchases_from_units(orders: openapi_gen::UnitStacks) -> openapi_gen::Purchases {
    openapi_gen::Purchases {
        units: Box::new(orders),
        structures: Vec::new(),
        repairs: openapi_gen::StructureRepairs {
            additional_properties: BTreeMap::new(),
        },
    }
}

pub fn phase_action_purchase(orders: openapi_gen::Purchases) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionPurchase(openapi_gen::PhaseActionPurchase { orders })
}

pub fn phase_action_combat_move(moves: Vec<openapi_gen::UnitMove>, strategic_bombing_moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_combat_move_disengaged(moves, strategic_bombing_moves, Vec::new())
}

pub fn phase_action_commit_interceptors(stacks: openapi_gen::TerritoryUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionCommitInterceptors(openapi_gen::PhaseActionCommitInterceptors { commit_interceptors: stacks })
}

pub fn phase_action_combat_move_disengaged(
    moves: Vec<openapi_gen::UnitMove>,
    strategic_bombing_moves: Vec<openapi_gen::UnitMove>,
    disengaged_territories: Vec<u16>,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionCombatMove(openapi_gen::PhaseActionCombatMove {
        moves,
        strategic_bombing_moves,
        disengaged_territories,
    })
}

pub fn phase_action_noncombat_move(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionNoncombatMove(openapi_gen::PhaseActionNoncombatMove { moves })
}

pub fn phase_action_stranded_aircraft_landing(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionStrandedAircraftLanding(openapi_gen::PhaseActionStrandedAircraftLanding { moves })
}

pub fn phase_action_resolve_combat(territory: TerritoryId, kind: BattleKind) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionResolveCombat(openapi_gen::PhaseActionResolveCombat {
        resolve_combat: openapi_gen::ResolveCombatTarget {
            territory: territory.get(),
            kind: battle_kind_to_openapi(kind),
        },
    })
}

pub fn phase_action_select_bombardment(selections: Vec<openapi_gen::BombardSelection>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectBombardment(openapi_gen::PhaseActionSelectBombardment {
        select_bombardment: selections,
    })
}

/// Wrap `stacks` under a single board-layer key for casualty / submerge wire payloads.
pub fn layered_unit_stacks_on(layer: impl IntoBoardLayerKey, stacks: openapi_gen::UnitStacks) -> openapi_gen::LayeredUnitStacks {
    let mut additional_properties = BTreeMap::new();
    if !stacks.is_empty() {
        additional_properties.insert(layer.into_board_layer_key(), Box::new(stacks));
    }
    openapi_gen::LayeredUnitStacks { additional_properties }
}

pub trait IntoBoardLayerKey {
    fn into_board_layer_key(self) -> String;
}

impl IntoBoardLayerKey for BoardLayer {
    fn into_board_layer_key(self) -> String {
        self.as_str().to_string()
    }
}

impl IntoBoardLayerKey for &str {
    fn into_board_layer_key(self) -> String {
        self.to_string()
    }
}

impl IntoBoardLayerKey for String {
    fn into_board_layer_key(self) -> String {
        self
    }
}

pub fn layered_unit_stacks_to_openapi(catalogs: &Catalogs, layered: &LayeredUnitStacks<'_>) -> openapi_gen::LayeredUnitStacks {
    let mut additional_properties = BTreeMap::new();
    for (layer, stacks) in layered.iter() {
        if !stacks.is_empty() {
            additional_properties.insert(layer.as_str().to_string(), Box::new(borrowed_unit_stacks_to_openapi(catalogs, stacks)));
        }
    }
    openapi_gen::LayeredUnitStacks { additional_properties }
}

pub fn layered_unit_stacks_from_openapi<'a>(catalogs: &'a Catalogs, wire: &openapi_gen::LayeredUnitStacks) -> Result<LayeredUnitStacks<'a>, ConvertError> {
    let mut out = LayeredUnitStacks::new();
    for (key, stacks) in &wire.additional_properties {
        let layer = BoardLayer::parse(key).ok_or_else(|| ConvertError::InvalidWire(format!("invalid board layer `{key}`")))?;
        let resolved = UnitStacks::from_wire(&catalogs, stacks.as_ref()).map_err(ConvertError::from_validate)?;
        if !resolved.is_empty() {
            out.insert(layer, resolved);
        }
    }
    Ok(out)
}

pub fn phase_action_select_bombard_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectBombardCasualties(openapi_gen::PhaseActionSelectBombardCasualties {
        select_bombard_casualties: stacks,
    })
}

pub fn phase_action_select_aaa_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAaaCasualties(openapi_gen::PhaseActionSelectAaaCasualties { select_aaa_casualties: stacks })
}

pub fn phase_action_select_attacker_submerge(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAttackerSubmerge(openapi_gen::PhaseActionSelectAttackerSubmerge {
        select_attacker_submerge: stacks,
    })
}

pub fn phase_action_select_defender_submerge(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderSubmerge(openapi_gen::PhaseActionSelectDefenderSubmerge {
        select_defender_submerge: stacks,
    })
}

pub fn phase_action_select_defender_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderCasualties(openapi_gen::PhaseActionSelectDefenderCasualties {
        select_defender_casualties: stacks,
    })
}

pub fn phase_action_select_attacker_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAttackerCasualties(openapi_gen::PhaseActionSelectAttackerCasualties {
        select_attacker_casualties: stacks,
    })
}

pub fn phase_action_select_strategic_bombing_defender_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectStrategicBombingDefenderCasualties(openapi_gen::PhaseActionSelectStrategicBombingDefenderCasualties {
        select_strategic_bombing_defender_casualties: stacks,
    })
}

pub fn phase_action_select_strategic_bombing_attacker_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectStrategicBombingAttackerCasualties(openapi_gen::PhaseActionSelectStrategicBombingAttackerCasualties {
        select_strategic_bombing_attacker_casualties: stacks,
    })
}

pub fn phase_action_select_strategic_bombing_aaa_casualties(stacks: openapi_gen::LayeredUnitStacks) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectStrategicBombingAaaCasualties(openapi_gen::PhaseActionSelectStrategicBombingAaaCasualties {
        select_strategic_bombing_aaa_casualties: stacks,
    })
}

pub fn phase_action_attacker_press() -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(openapi_gen::PhaseActionAttackerCombatDecision {
        order: openapi_gen::AttackOrder::AttackOrderPress(openapi_gen::AttackOrderPress {}),
    })
}

pub fn phase_action_attacker_retreat(territory: Option<TerritoryId>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(openapi_gen::PhaseActionAttackerCombatDecision {
        order: openapi_gen::AttackOrder::AttackOrderRetreat(openapi_gen::AttackOrderRetreat {
            territory: territory.map(|id| id.get()),
        }),
    })
}

pub fn phase_action_mobilization(
    placements: WireMobilizationPlacements,
    structure_placements: BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionMobilization(openapi_gen::PhaseActionMobilization {
        placements: mobilization_placements_to_openapi(&placements),
        structure_placements: mobilization_structure_placements_to_openapi(&structure_placements),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::loaded::LoadedRuleset;
    use crate::domain::purchases::Purchases;
    use crate::domain::stack::StackError;

    #[test]
    fn game_state_converts_control_and_stacks_explicitly() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let mut state = GameState::from_loaded(catalogs, &loaded.ruleset());
        state.control = BTreeMap::new();
        state.control.insert(
            TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(0))),
            PowerDef::expect_from_wire(&catalogs, &(PowerId::from_index(0))),
        );
        state.control.insert(
            TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(2))),
            PowerDef::expect_from_wire(&catalogs, &(PowerId::from_index(1))),
        );
        state.phase = TurnPhase::CombatMove;

        let openapi = game_state_to_openapi(catalogs, &state).unwrap();
        assert_eq!(openapi.control.additional_properties.get("0"), Some(&0));
        assert!(!openapi.control.additional_properties.contains_key("1"));
        assert_eq!(openapi.control.additional_properties.get("2"), Some(&1));
        assert_eq!(openapi.current_power, 0);
        assert!(matches!(
            openapi.phase,
            openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::CombatMove)
        ));
        assert!(openapi.active_battle.is_none());
        assert!(!openapi.board.default.additional_properties.is_empty());
    }

    #[test]
    fn pending_purchases_encode() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let mut state = GameState::from_loaded(catalogs, &loaded.ruleset());
        state.pending_purchases = Purchases {
            units: UnitStacks::from_wire(&catalogs, &unit_stacks_single(wire_stack_new(0u16, 0u16, 2))).unwrap(),
            ..Purchases::new()
        };
        let openapi = game_state_to_openapi(catalogs, &state).unwrap();
        assert_eq!(openapi.pending_purchases.units.len(), 1);
    }

    #[test]
    fn validate_wire_move_rejects_overlong_path() {
        let path = (0..=MAX_UNIT_MOVE_PATH_LEN).map(|id| wire_travel(TerritoryId::new(id as u16))).collect();
        let mv = openapi_gen::UnitMove {
            origin: 0,
            path,
            stack: Box::new(wire_stack_new(0u16, 0u16, 1)),
        };
        let err = validate_wire_move(&mv).unwrap_err();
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
        assert!(merged.abilities.cargo.is_none() && merged.abilities.fuel.is_none());
    }

    #[test]
    fn wire_stack_add_rejects_incompatible_stacks() {
        let a = wire_stack_new(0u16, 1u16, 2);
        let b = wire_stack_aircraft(0u16, 1u16, 1, 3);
        assert_eq!(wire_stack_try_add(&a, &b), Err(StackError::Incompatible));
    }

    #[test]
    fn wire_stack_add_merges_matching_carrier_stacks() {
        let a = wire_stack_carrier(0u16, 1u16, Vec::new());
        let b = wire_stack_carrier(0u16, 1u16, Vec::new());
        let merged = wire_stack_try_add(&a, &b).expect("matching carriers merge");
        assert_eq!(wire_stack_count(&merged), 2);
        let incremented = wire_stack_try_add_count(&a, 1u16).expect("increment carrier count");
        assert_eq!(wire_stack_count(&incremented), 2);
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
        let stacks = unit_stacks_from_wire([wire_stack_new(0u16, 1u16, 2), wire_stack_new(0u16, 1u16, 0)]);
        assert_eq!(stacks.len(), 1);
        assert_eq!(wire_stack_count(&stacks[0]), 2);
    }
}

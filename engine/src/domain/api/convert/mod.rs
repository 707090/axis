//! Convert between engine types and generated OpenAPI models.
//!
//! Encoding maps borrowed [`GameState`] + ruleset → OpenAPI (no intermediate snapshot DTO).
//! Catalog and ID-stack conversions are free functions (`*_from_openapi` / `*_to_openapi`).

use std::collections::{BTreeMap, BTreeSet};

use super::openapi_gen;
use crate::action::movement::{BombardSelection, CombatMoveOrders};
use crate::action::{AttackOrder, MobilizationAction, PhaseAction, PurchaseAction};
use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::openapi_gen::GameConfig;
use crate::domain::catalog::{CatalogResolved, PowerId, TerritoryId, UnitId};
use crate::domain::combat::CombatHits;
use crate::domain::purchases::Purchases;
use crate::domain::stack::{
    BoardLayer, BoardPlacements, LayeredUnitStacks, MAX_UNIT_MOVE_PATH_LEN, MoveAction, PlacedUnitStacks, StackError, UnitMove, UnitMoves, UnitStack,
    UnitStacks, empty_board_placements,
};
use crate::domain::state::GameState;
use crate::domain::structure::{PlacedStructures, StructureStack};
use crate::domain::turn_history::TurnHistory;
use crate::random::RollSeed;

mod error;

use crate::domain::rules::Rules;
pub use error::{ConvertError, TerritoryKeyContext};

pub(crate) fn combat_hits_to_openapi(hits: &CombatHits) -> openapi_gen::CombatHits {
    let mut additional_properties = BTreeMap::new();
    for (unit_id, count) in &hits.by_unit {
        additional_properties.insert(unit_id.get().to_string(), *count);
    }
    openapi_gen::CombatHits {
        by_unit: openapi_gen::CombatHitsByUnit { additional_properties },
    }
}

fn borrowed_unit_stacks_to_openapi(rules: &Rules, stacks: &UnitStacks) -> openapi_gen::UnitStacks {
    UnitStacks::to_wire(&rules, stacks)
}

fn control_to_openapi(control: &BTreeMap<TerritoryId, PowerId>) -> openapi_gen::GameStateControl {
    let mut additional_properties = BTreeMap::new();
    for (territory, power) in control {
        additional_properties.insert(territory.get().to_string(), power.get());
    }
    openapi_gen::GameStateControl { additional_properties }
}

fn placed_stacks_to_territory_unit_stacks(rules: &Rules, stacks: &PlacedUnitStacks) -> openapi_gen::TerritoryUnitStacks {
    let mut additional_properties = BTreeMap::new();
    for (territory, unit_stacks) in stacks.iter() {
        additional_properties.insert(territory.id.get().to_string(), Box::new(borrowed_unit_stacks_to_openapi(rules, unit_stacks)));
    }
    openapi_gen::TerritoryUnitStacks { additional_properties }
}

fn board_to_openapi(rules: &Rules, board: &BoardPlacements) -> openapi_gen::GameStateBoard {
    openapi_gen::GameStateBoard {
        default: placed_stacks_to_territory_unit_stacks(rules, &board[BoardLayer::Default]),
        structure_airspace: placed_stacks_to_territory_unit_stacks(rules, &board[BoardLayer::StructureAirspace]),
        beaches: placed_stacks_to_territory_unit_stacks(rules, &board[BoardLayer::Beaches]),
        retreated: placed_stacks_to_territory_unit_stacks(rules, &board[BoardLayer::Retreated]),
    }
}

fn active_battle_to_openapi(rules: &Rules, battle: &ActiveBattle) -> openapi_gen::ActiveBattle {
    openapi_gen::ActiveBattle {
        territory: battle.territory.get(),
        kind: battle.kind.into(),
        attacker_hits: combat_hits_to_openapi(&battle.attacker_hits),
        defender_hits: combat_hits_to_openapi(&battle.defender_hits),
        roll_seed: battle.roll_seed.as_ref().map(RollSeed::to_hex),
        defender_actor: battle.defender_actor.get(),
        staged_casualties: layered_unit_stacks_to_openapi(rules, &battle.staged_casualties),
        amphibious_target: battle.amphibious_target.map(|territory| territory.get()),
    }
}

fn turn_history_to_openapi(rules: &Rules, history: &TurnHistory) -> openapi_gen::TurnHistory {
    let mut combat_attack_sources = BTreeMap::new();
    for (battle, sources) in &history.combat_attack_sources {
        let mut ids: Vec<u16> = sources.iter().map(|id| id.get()).collect();
        ids.sort_unstable();
        combat_attack_sources.insert(battle.get().to_string(), ids);
    }
    let mut sea_friendly_at_turn_start: Vec<u16> = history.sea_friendly_at_turn_start.iter().map(|id| id.get()).collect();
    sea_friendly_at_turn_start.sort_unstable();
    let mut disengaged_territories: Vec<u16> = history.disengaged_territories.iter().map(|id| id.get()).collect();
    disengaged_territories.sort_unstable();
    let mut rockets_resolved: Vec<u16> = history.rockets_resolved.iter().map(|id| id.get()).collect();
    rockets_resolved.sort_unstable();
    openapi_gen::TurnHistory {
        control_at_turn_start: openapi_gen::TurnHistoryControlAtTurnStart {
            additional_properties: control_to_openapi(&history.control_at_turn_start).additional_properties,
        },
        sea_friendly_at_turn_start,
        combat_unloads: unit_moves_to_openapi(rules, &history.combat_unloads),
        combat_attack_sources: openapi_gen::TurnHistoryCombatAttackSources {
            additional_properties: combat_attack_sources,
        },
        concluded_combats: history.concluded_combats.iter().map(|id| id.get()).collect(),
        disengaged_territories,
        rockets_resolved,
    }
}

/// Rebuild live [`TurnHistory`] from the OpenAPI wire snapshot.
pub fn turn_history_from_openapi(rules: &Rules, wire: &openapi_gen::TurnHistory) -> Result<TurnHistory, ConvertError> {
    let mut control_at_turn_start = BTreeMap::new();
    for (key, power_id) in &wire.control_at_turn_start.additional_properties {
        let territory_id = parse_territory_key(key, TerritoryKeyContext::TurnHistoryControl)?;
        rules.try_territory(territory_id).map_err(ConvertError::from_validate)?;
        let power_id = rules.try_power(PowerId::new(*power_id)).map_err(ConvertError::from_validate)?.id;
        control_at_turn_start.insert(territory_id, power_id);
    }

    let mut sea_friendly_at_turn_start = BTreeSet::new();
    for &sea in &wire.sea_friendly_at_turn_start {
        let sea_id = TerritoryId::new(sea);
        let territory = rules.try_territory(sea_id).map(|t| t.clone()).map_err(ConvertError::from_validate)?;
        if territory.kind != crate::domain::api::openapi_gen::TerritoryKind::Sea {
            return Err(ConvertError::InvalidWire(format!("sea_friendly_at_turn_start entry `{sea}` is not a sea zone")));
        }
        sea_friendly_at_turn_start.insert(sea_id);
    }

    let combat_unloads = unit_moves_from_openapi(rules, &wire.combat_unloads.moves)?;
    for mv in &combat_unloads.moves {
        if !matches!(mv.path().first(), Some(MoveAction::Unload(_))) || mv.path().len() != 1 {
            return Err(ConvertError::InvalidWire("combat_unloads entry must be a single Unload step".to_string()));
        }
    }

    let mut combat_attack_sources = BTreeMap::new();
    for (key, sources) in &wire.combat_attack_sources.additional_properties {
        let battle = parse_territory_key(key, TerritoryKeyContext::TurnHistoryAttackSources)?;
        rules.try_territory(battle).map(|t| t.clone()).map_err(ConvertError::from_validate)?;
        let mut set = BTreeSet::new();
        for &source in sources {
            let source_id = TerritoryId::new(source);
            rules.try_territory(source_id).map(|t| t.clone()).map_err(ConvertError::from_validate)?;
            set.insert(source_id);
        }
        combat_attack_sources.insert(battle, set);
    }

    let mut concluded_combats = BTreeSet::new();
    for &territory in &wire.concluded_combats {
        let territory_id = TerritoryId::new(territory);
        rules.try_territory(territory_id).map(|t| t.clone()).map_err(ConvertError::from_validate)?;
        concluded_combats.insert(territory_id);
    }

    let mut disengaged_territories = BTreeSet::new();
    for &territory in &wire.disengaged_territories {
        let territory_id = TerritoryId::new(territory);
        rules.try_territory(territory_id).map(|t| t.clone()).map_err(ConvertError::from_validate)?;
        disengaged_territories.insert(territory_id);
    }

    let mut rockets_resolved = BTreeSet::new();
    for &territory in &wire.rockets_resolved {
        let territory_id = TerritoryId::new(territory);
        rules.try_territory(territory_id).map(|t| t.clone()).map_err(ConvertError::from_validate)?;
        rockets_resolved.insert(territory_id);
    }

    Ok(TurnHistory {
        control_at_turn_start,
        sea_friendly_at_turn_start,
        combat_unloads,
        combat_attack_sources,
        concluded_combats,
        disengaged_territories,
        rockets_resolved,
    })
}

pub fn game_state_to_openapi(rules: &Rules, state: &GameState) -> Result<openapi_gen::GameState, ConvertError> {
    Ok(openapi_gen::GameState {
        control: control_to_openapi(&state.control),
        board: board_to_openapi(rules, &state.board),
        structures: {
            let mut additional_properties = BTreeMap::new();
            for (territory_id, placement) in PlacedStructures::to_wire(&rules, &state.structures) {
                additional_properties.insert(territory_id.get().to_string(), placement);
            }
            openapi_gen::GameStateStructures { additional_properties }
        },
        ipc: {
            let mut additional_properties = BTreeMap::new();
            for (power_id, &wallet) in &state.ipc {
                additional_properties.insert(power_id.get().to_string(), wallet);
            }
            openapi_gen::GameStateIpc { additional_properties }
        },
        current_power: state.current_power().id.get(),
        phase: state.phase.into(),
        mobilization_zone: Purchases::to_wire(&rules, &state.mobilization_zone),
        techs: techs_to_openapi(&state.techs),
        active_battle: state.active_battle.as_ref().map(|battle| active_battle_to_openapi(rules, battle)),
        turn_history: turn_history_to_openapi(rules, &state.turn_history),
    })
}

fn ipc_from_openapi(rules: &Rules, wire: &openapi_gen::GameStateIpc) -> Result<BTreeMap<PowerId, u16>, ConvertError> {
    let mut out = BTreeMap::new();
    for (key, &wallet) in &wire.additional_properties {
        let power_id = key.parse::<u16>().map(PowerId::new).map_err(|_| ConvertError::InvalidWire(format!("invalid game state ipc power id `{key}`")))?;
        rules.try_power(power_id).map_err(ConvertError::from_validate)?;
        out.insert(power_id, wallet);
    }
    for power_id in rules.iter_powers() {
        if !out.contains_key(&power_id) {
            return Err(ConvertError::InvalidWire(format!("ipc missing power {}", power_id.get())));
        }
    }
    Ok(out)
}

fn techs_to_openapi(techs: &BTreeMap<PowerId, BTreeSet<crate::domain::catalog::TechId>>) -> openapi_gen::GameStateTechs {
    let mut additional_properties = BTreeMap::new();
    for (power, owned) in techs {
        if owned.is_empty() {
            continue;
        }
        additional_properties.insert(power.get().to_string(), owned.iter().map(|tech| tech.get()).collect());
    }
    openapi_gen::GameStateTechs { additional_properties }
}

fn techs_from_openapi(rules: &Rules, wire: &openapi_gen::GameStateTechs) -> Result<BTreeMap<PowerId, BTreeSet<crate::domain::catalog::TechId>>, ConvertError> {
    use crate::domain::catalog::TechId;
    let mut out = BTreeMap::new();
    for (key, tech_ids) in &wire.additional_properties {
        let power_id = key.parse::<u16>().map(PowerId::new).map_err(|_| ConvertError::InvalidWire(format!("invalid game state techs power id `{key}`")))?;
        rules.try_power(power_id).map_err(ConvertError::from_validate)?;
        let mut owned = BTreeSet::new();
        for &raw in tech_ids {
            let tech_id = TechId::new(raw);
            rules.try_tech(tech_id).map_err(ConvertError::from_validate)?;
            owned.insert(tech_id);
        }
        if !owned.is_empty() {
            out.insert(power_id, owned);
        }
    }
    Ok(out)
}

fn control_from_openapi(
    rules: &Rules,
    control: &openapi_gen::GameStateControl,
    context: TerritoryKeyContext,
) -> Result<BTreeMap<TerritoryId, PowerId>, ConvertError> {
    let mut out = BTreeMap::new();
    for (key, power_id) in &control.additional_properties {
        let territory_id = parse_territory_key(key, context)?;
        rules.try_territory(territory_id).map_err(ConvertError::from_validate)?;
        let power_id = rules.try_power(PowerId::new(*power_id)).map_err(ConvertError::from_validate)?.id;
        out.insert(territory_id, power_id);
    }
    Ok(out)
}

fn game_state_stacks_from_openapi(
    rules: &Rules,
    stacks: &BTreeMap<String, Box<openapi_gen::UnitStacks>>,
    context: TerritoryKeyContext,
) -> Result<PlacedUnitStacks, ConvertError> {
    let mut placements = BTreeMap::new();
    for (key, unit_stacks) in stacks {
        let territory = parse_territory_key(key, context)?;
        rules.try_territory(territory).map(|t| t.clone()).map_err(ConvertError::from_validate)?;
        if !unit_stacks.is_empty() {
            placements.insert(territory, unit_stacks.as_ref().clone());
        }
    }
    PlacedUnitStacks::from_wire(&rules, &placements).map_err(ConvertError::from_validate)
}

fn board_from_openapi(rules: &Rules, board: &openapi_gen::GameStateBoard) -> Result<BoardPlacements, ConvertError> {
    let mut out = empty_board_placements();
    out[BoardLayer::Default] = game_state_stacks_from_openapi(rules, &board.default.additional_properties, TerritoryKeyContext::GameStateBoardDefault)?;
    out[BoardLayer::StructureAirspace] = game_state_stacks_from_openapi(
        rules,
        &board.structure_airspace.additional_properties,
        TerritoryKeyContext::GameStateBoardAirspace,
    )?;
    out[BoardLayer::Beaches] = game_state_stacks_from_openapi(rules, &board.beaches.additional_properties, TerritoryKeyContext::GameStateBoardBeaches)?;
    out[BoardLayer::Retreated] = game_state_stacks_from_openapi(rules, &board.retreated.additional_properties, TerritoryKeyContext::GameStateBoardRetreated)?;
    Ok(out)
}

fn structures_from_openapi(rules: &Rules, structures: &openapi_gen::GameStateStructures) -> Result<PlacedStructures, ConvertError> {
    let mut placements = BTreeMap::new();
    for (key, placement) in &structures.additional_properties {
        let territory = parse_territory_key(key, TerritoryKeyContext::GameStateStructures)?;
        rules.try_territory(territory).map(|t| t.clone()).map_err(ConvertError::from_validate)?;
        placements.insert(territory, placement.clone());
    }
    PlacedStructures::from_wire(&rules, &placements).map_err(ConvertError::from_validate)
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

fn active_battle_from_openapi(rules: &Rules, battle: &openapi_gen::ActiveBattle) -> Result<ActiveBattle, ConvertError> {
    let territory = TerritoryId::new(battle.territory);
    rules.try_territory(territory).map_err(ConvertError::from_validate)?;
    let defender_actor = rules.try_power(PowerId::new(battle.defender_actor)).map_err(ConvertError::from_validate)?.id;
    let amphibious_target = battle
        .amphibious_target
        .map(|id| {
            let id = TerritoryId::new(id);
            rules.try_territory(id).map_err(ConvertError::from_validate)?;
            Ok::<TerritoryId, ConvertError>(id)
        })
        .transpose()?;
    Ok(ActiveBattle {
        territory,
        kind: battle.kind.clone().into(),
        attacker_hits: combat_hits_from_openapi(&battle.attacker_hits)?,
        defender_hits: combat_hits_from_openapi(&battle.defender_hits)?,
        roll_seed: battle.roll_seed.as_deref().map(parse_roll_seed).transpose()?,
        defender_actor,
        staged_casualties: layered_unit_stacks_from_openapi(rules, &battle.staged_casualties)?,
        amphibious_target,
    })
}

/// Rebuild live [`GameState`] from an OpenAPI wire snapshot.
///
/// Derived pending battles are not on the wire; use [`GameState::pending_battles`] after decode.
pub fn game_state_from_openapi(rules: &Rules, wire: &openapi_gen::GameState) -> Result<GameState, ConvertError> {
    let control = control_from_openapi(rules, &wire.control, TerritoryKeyContext::GameStateControl)?;
    let board = board_from_openapi(rules, &wire.board)?;
    let structures = structures_from_openapi(rules, &wire.structures)?;
    let current_power = PowerId::new(wire.current_power);
    rules.try_power(current_power).map_err(ConvertError::from_validate)?;
    let mobilization_zone = Purchases::from_wire(&rules, &wire.mobilization_zone).map_err(ConvertError::from_validate)?;
    let techs = techs_from_openapi(rules, &wire.techs)?;
    let active_battle = wire.active_battle.as_ref().map(|battle| active_battle_from_openapi(rules, battle)).transpose()?;
    let turn_history = turn_history_from_openapi(&rules, &wire.turn_history)?;
    let ipc = ipc_from_openapi(rules, &wire.ipc)?;

    let state = GameState::from_parts(
        std::sync::Arc::new(rules.clone()),
        control,
        board,
        structures,
        ipc,
        current_power,
        wire.phase.clone().into(),
        mobilization_zone,
        techs,
        active_battle,
        turn_history,
    );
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

pub fn validate_wire_move(mv: &openapi_gen::UnitMove) -> Result<(), ConvertError> {
    // Empty path is legal for same-territory layer transfers (submerge / interceptors).
    // Ordinary Combat/Noncombat/stranded validators reject empty paths themselves.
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

pub fn parse_setup_units(setup: &openapi_gen::SetupOverlayUnits) -> Result<BTreeMap<TerritoryId, openapi_gen::UnitStacks>, ConvertError> {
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

pub fn setup_units_to_wire(setup: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>) -> openapi_gen::SetupOverlayUnits {
    let mut additional_properties = BTreeMap::new();
    for (territory, stacks) in setup {
        if !stacks.is_empty() {
            additional_properties.insert(territory.get().to_string(), Box::new(stacks.clone()));
        }
    }
    openapi_gen::SetupOverlayUnits { additional_properties }
}

pub fn parse_setup_structures(setup: &openapi_gen::SetupOverlayStructures) -> Result<BTreeMap<TerritoryId, openapi_gen::StructurePlacement>, ConvertError> {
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

pub fn setup_structures_to_wire(setup: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>) -> openapi_gen::SetupOverlayStructures {
    let mut additional_properties = BTreeMap::new();
    for (territory, placement) in setup {
        additional_properties.insert(territory.get().to_string(), placement.clone());
    }
    openapi_gen::SetupOverlayStructures { additional_properties }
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

/// Resolve a wire unit move into catalog borrows from `rules`.
pub fn unit_move_from_openapi(rules: &Rules, mv: &openapi_gen::UnitMove) -> Result<UnitMove, ConvertError> {
    let stack = UnitStack::from_wire(&rules, mv.stack.as_ref()).map_err(ConvertError::from_validate)?;
    let origin = TerritoryId::new(mv.origin);
    rules.try_territory(origin).map_err(ConvertError::from_validate)?;
    let mut path = Vec::with_capacity(mv.path.len());
    for step in &mv.path {
        path.push(move_action_from_openapi(rules, step)?);
    }
    let destination_layer = mv.destination_layer.as_ref().map(|layer| layer.into()).unwrap_or_default();
    UnitMove::new(origin, path, stack, destination_layer, rules).map_err(ConvertError::from_movement_wire)
}

/// Like [`unit_move_from_openapi`] but allows empty path + default layer (graded search seeds).
pub fn unit_move_from_openapi_for_search(rules: &Rules, mv: &openapi_gen::UnitMove) -> Result<UnitMove, ConvertError> {
    let stack = UnitStack::from_wire(&rules, mv.stack.as_ref()).map_err(ConvertError::from_validate)?;
    let origin = TerritoryId::new(mv.origin);
    rules.try_territory(origin).map_err(ConvertError::from_validate)?;
    let mut path = Vec::with_capacity(mv.path.len());
    for step in &mv.path {
        path.push(move_action_from_openapi(rules, step)?);
    }
    let destination_layer = mv.destination_layer.as_ref().map(|layer| layer.into()).unwrap_or_default();
    UnitMove::for_search(origin, path, stack, destination_layer, rules).map_err(ConvertError::from_movement_wire)
}

fn bombard_selection_from_openapi(rules: &Rules, selection: &openapi_gen::BombardSelection) -> Result<BombardSelection, ConvertError> {
    let sea = TerritoryId::new(selection.sea);
    let land = TerritoryId::new(selection.land);
    rules.try_territory(sea).map_err(ConvertError::from_validate)?;
    rules.try_territory(land).map_err(ConvertError::from_validate)?;
    Ok(BombardSelection {
        sea,
        land,
        stack: UnitStack::from_wire(&rules, selection.stack.as_ref()).map_err(ConvertError::from_validate)?,
    })
}

fn move_action_from_openapi(rules: &Rules, step: &openapi_gen::MoveAction) -> Result<MoveAction, ConvertError> {
    Ok(match step {
        openapi_gen::MoveAction::MoveActionTravel(travel) => {
            let territory = TerritoryId::new(travel.territory);
            rules.try_territory(territory).map_err(ConvertError::from_validate)?;
            MoveAction::Travel(territory)
        }
        openapi_gen::MoveAction::MoveActionLoad(load) => {
            let territory = TerritoryId::new(load.territory);
            rules.try_territory(territory).map_err(ConvertError::from_validate)?;
            MoveAction::Load {
                territory,
                cargo: UnitStack::from_wire(&rules, load.cargo.as_ref()).map_err(ConvertError::from_validate)?,
            }
        }
        openapi_gen::MoveAction::MoveActionUnload(unload) => {
            let territory = TerritoryId::new(unload.territory);
            rules.try_territory(territory).map_err(ConvertError::from_validate)?;
            MoveAction::Unload(territory)
        }
    })
}

pub(crate) fn move_action_to_openapi(rules: &Rules, step: &MoveAction) -> openapi_gen::MoveAction {
    match step {
        MoveAction::Travel(territory) => openapi_gen::MoveAction::MoveActionTravel(openapi_gen::MoveActionTravel { territory: territory.get() }),
        MoveAction::Unload(territory) => openapi_gen::MoveAction::MoveActionUnload(openapi_gen::MoveActionUnload { territory: territory.get() }),
        MoveAction::Load { territory, cargo } => openapi_gen::MoveAction::MoveActionLoad(openapi_gen::MoveActionLoad {
            territory: territory.get(),
            cargo: Box::new(UnitStack::to_wire(rules, cargo)),
        }),
    }
}

pub(crate) fn unit_move_to_openapi(rules: &Rules, mv: &UnitMove) -> openapi_gen::UnitMove {
    openapi_gen::UnitMove {
        origin: mv.origin.get(),
        path: mv.path().iter().map(|step| move_action_to_openapi(rules, step)).collect(),
        stack: Box::new(UnitStack::to_wire(rules, &mv.stack)),
        destination_layer: Some(mv.destination_layer.into()),
    }
}

pub(crate) fn unit_moves_to_openapi(rules: &Rules, moves: &UnitMoves) -> openapi_gen::UnitMoves {
    openapi_gen::UnitMoves {
        moves: moves.moves.iter().map(|mv| unit_move_to_openapi(rules, mv)).collect(),
    }
}

/// Resolve wire unit moves into catalog borrows from `rules`.
pub fn unit_moves_from_openapi(rules: &Rules, moves: &[openapi_gen::UnitMove]) -> Result<UnitMoves, ConvertError> {
    let mut out = Vec::with_capacity(moves.len());
    for unit_move in moves {
        out.push(unit_move_from_openapi(&rules, unit_move)?);
    }
    Ok(UnitMoves::new(out))
}

/// Like [`unit_moves_from_openapi`] but allows empty path + default layer (graded search seeds).
pub fn unit_moves_from_openapi_for_search(rules: &Rules, moves: &[openapi_gen::UnitMove]) -> Result<UnitMoves, ConvertError> {
    let mut out = Vec::with_capacity(moves.len());
    for unit_move in moves {
        out.push(unit_move_from_openapi_for_search(&rules, unit_move)?);
    }
    Ok(UnitMoves::new(out))
}

pub fn combat_move_orders_from_openapi(rules: &Rules, action: &openapi_gen::PhaseActionCombatMove) -> Result<CombatMoveOrders, ConvertError> {
    let mut disengaged = BTreeSet::new();
    for &id in &action.disengaged_territories {
        let territory_id = TerritoryId::new(id);
        rules.try_territory(territory_id).map_err(ConvertError::from_validate)?;
        disengaged.insert(territory_id);
    }
    Ok(CombatMoveOrders::new(unit_moves_from_openapi(rules, &action.moves)?, disengaged))
}

/// Resolve wire purchase orders into catalog borrows from `rules`.
pub fn purchase_action_from_openapi(rules: &Rules, orders: &openapi_gen::Purchases) -> Result<PurchaseAction, ConvertError> {
    Ok(PurchaseAction::new(Purchases::from_wire(&rules, orders).map_err(ConvertError::from_validate)?))
}

/// Resolve wire mobilization placements into catalog borrows from `rules`.
pub fn mobilization_action_from_openapi(
    rules: &Rules,
    placements: &WireMobilizationPlacements,
    structure_placements: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
) -> Result<MobilizationAction, ConvertError> {
    let mut unit_placements = BTreeMap::new();
    for (&factory_id, destinations) in placements {
        rules.try_territory(factory_id).map_err(ConvertError::from_validate)?;
        let placed = PlacedUnitStacks::from_wire(&rules, destinations).map_err(ConvertError::from_validate)?;
        unit_placements.insert(factory_id, placed);
    }
    let mut resolved_structures = BTreeMap::new();
    for (&territory_id, placement) in structure_placements {
        rules.try_territory(territory_id).map_err(ConvertError::from_validate)?;
        let resolved = StructureStack::from_wire(&rules, placement).map_err(ConvertError::from_validate)?;
        resolved_structures.insert(territory_id, resolved);
    }
    Ok(MobilizationAction::new(unit_placements, resolved_structures))
}

/// Resolve a wire attack order into catalog borrows from `rules`.
pub fn attack_order_from_openapi(rules: &Rules, order: &openapi_gen::AttackOrder) -> Result<AttackOrder, ConvertError> {
    match attack_order_wire_from_openapi(order) {
        AttackOrderWire::Press => Ok(AttackOrder::Press),
        AttackOrderWire::Retreat(None) => Ok(AttackOrder::Retreat(None)),
        AttackOrderWire::Retreat(Some(territory)) => {
            rules.try_territory(territory).map_err(ConvertError::from_validate)?;
            Ok(AttackOrder::Retreat(Some(territory)))
        }
    }
}

/// Resolve an OpenAPI wire action into catalog borrows from `rules`.
///
/// This is the trust boundary for action payloads: unknown ids become
/// [`ConvertError::UnknownPower`] / [`UnknownUnit`](ConvertError::UnknownUnit) /
/// [`UnknownTerritory`](ConvertError::UnknownTerritory). After a successful resolve,
/// engine code may treat the returned refs as belonging to `rules`.
pub fn phase_action_from_openapi(rules: &Rules, action: &openapi_gen::PhaseAction) -> Result<PhaseAction, ConvertError> {
    Ok(match action {
        openapi_gen::PhaseAction::PhaseActionPurchase(action) => PhaseAction::Purchase(purchase_action_from_openapi(rules, &action.orders)?),
        openapi_gen::PhaseAction::PhaseActionCombatMove(action) => {
            validate_wire_moves(&action.moves)?;
            PhaseAction::CombatMove(combat_move_orders_from_openapi(rules, action)?)
        }
        openapi_gen::PhaseAction::PhaseActionResolveCombat(action) => {
            let territory = TerritoryId::new(action.resolve_combat.territory);
            rules.try_territory(territory).map_err(ConvertError::from_validate)?;
            PhaseAction::ResolveCombat {
                territory,
                kind: action.resolve_combat.kind.clone().into(),
            }
        }
        openapi_gen::PhaseAction::PhaseActionSelectRocketTarget(action) => {
            let target = match action.select_rocket_target.target {
                None => None,
                Some(territory) => {
                    let territory = TerritoryId::new(territory);
                    rules.try_territory(territory).map_err(ConvertError::from_validate)?;
                    Some(territory)
                }
            };
            PhaseAction::SelectRocketTarget { target }
        }
        openapi_gen::PhaseAction::PhaseActionSelectBombardment(action) => {
            let mut selections = Vec::with_capacity(action.select_bombardment.len());
            for selection in &action.select_bombardment {
                selections.push(bombard_selection_from_openapi(rules, selection)?);
            }
            PhaseAction::SelectBombardment(selections)
        }
        openapi_gen::PhaseAction::PhaseActionSelectStacks(action) => PhaseAction::SelectStacks(layered_unit_stacks_from_openapi(rules, &action.select_stacks)?),
        openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(action) => PhaseAction::AttackerCombatDecision {
            order: attack_order_from_openapi(rules, &action.order)?,
        },
        openapi_gen::PhaseAction::PhaseActionMove(action) => {
            validate_wire_moves(&action.moves)?;
            PhaseAction::Move(unit_moves_from_openapi(rules, &action.moves)?)
        }
        openapi_gen::PhaseAction::PhaseActionMobilization(action) => {
            let placements = parse_mobilization_placements(&action.placements)?;
            let structure_placements = parse_mobilization_structure_placements(&action.structure_placements)?;
            PhaseAction::Mobilization(mobilization_action_from_openapi(rules, &placements, &structure_placements)?)
        }
        openapi_gen::PhaseAction::PhaseActionResearchBuy(action) => PhaseAction::ResearchBuy { dice_count: action.dice_count },
        openapi_gen::PhaseAction::PhaseActionResearchSelectChart(action) => PhaseAction::ResearchSelectChart { chart: action.chart },
        openapi_gen::PhaseAction::PhaseActionResign(_) => PhaseAction::Resign,
    })
}

pub fn ruleset_to_openapi(game_config: &GameConfig) -> openapi_gen::GameConfig {
    game_config.clone()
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

pub fn layered_unit_stacks_to_openapi(rules: &Rules, layered: &LayeredUnitStacks) -> openapi_gen::LayeredUnitStacks {
    let mut additional_properties = BTreeMap::new();
    for (layer, stacks) in layered.iter() {
        if !stacks.is_empty() {
            additional_properties.insert(layer.as_str().to_string(), Box::new(borrowed_unit_stacks_to_openapi(rules, stacks)));
        }
    }
    openapi_gen::LayeredUnitStacks { additional_properties }
}

pub fn layered_unit_stacks_from_openapi(rules: &Rules, wire: &openapi_gen::LayeredUnitStacks) -> Result<LayeredUnitStacks, ConvertError> {
    let mut out = LayeredUnitStacks::new();
    for (key, stacks) in &wire.additional_properties {
        let layer = BoardLayer::parse(key).ok_or_else(|| ConvertError::InvalidWire(format!("invalid board layer `{key}`")))?;
        let resolved = UnitStacks::from_wire(&rules, stacks.as_ref()).map_err(ConvertError::from_validate)?;
        if !resolved.is_empty() {
            out.insert(layer, resolved);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::test::{unit_stacks_from_wire, unit_stacks_single, wire_stack_aircraft, wire_stack_carrier, wire_stack_new, wire_travel};
    use super::*;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::phase::TurnPhase;
    use crate::domain::purchases::Purchases;
    use crate::domain::stack::StackError;

    #[test]
    fn game_state_converts_control_and_stacks_explicitly() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.control = BTreeMap::new();
        state.control.insert(TerritoryId::new(0), PowerId::from_index(0));
        state.control.insert(TerritoryId::new(2), PowerId::from_index(1));
        state.phase = TurnPhase::CombatMove;

        let openapi = game_state_to_openapi(&rules, &state).unwrap();
        assert_eq!(openapi.control.additional_properties.get("0"), Some(&0));
        assert!(!openapi.control.additional_properties.contains_key("1"));
        assert_eq!(openapi.control.additional_properties.get("2"), Some(&1));
        assert_eq!(openapi.current_power, 0);
        assert!(matches!(openapi.phase, openapi_gen::TurnPhase::TurnPhaseCombatMove(_)));
        assert!(openapi.active_battle.is_none());
        assert!(!openapi.board.default.additional_properties.is_empty());
    }

    #[test]
    fn mobilization_zone_encode() {
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.mobilization_zone = Purchases {
            units: UnitStacks::from_wire(&rules, &unit_stacks_single(wire_stack_new(0u16, 0u16, 2))).unwrap(),
            ..Purchases::new()
        };
        let openapi = game_state_to_openapi(&rules, &state).unwrap();
        assert_eq!(openapi.mobilization_zone.units.len(), 1);
    }

    #[test]
    fn game_state_techs_wire_round_trip() {
        use crate::domain::catalog::TechId;
        use crate::domain::rules::test::GameConfigBuilder;
        use crate::domain::tech::ids;
        use std::collections::{BTreeMap, BTreeSet};

        let mut game_config = GameConfigBuilder::new("techs-wire")
            .alliance()
            .power(0u16, 40)
            .unit(crate::domain::catalog::test::UNIT_INFANTRY.clone())
            .land(2, 0u16)
            .expect_build("techs wire");
        game_config.rules.techs = openapi_gen::RulesOverlayTechs {
            additional_properties: BTreeMap::from([
                (ids::JET_FIGHTERS.get().to_string(), openapi_gen::Tech {}),
                (ids::HEAVY_BOMBERS.get().to_string(), openapi_gen::Tech {}),
            ]),
        };
        if let Some(en) = game_config.strings.as_mut().and_then(|s| s.additional_properties.get_mut("en")) {
            en.insert_tech(ids::JET_FIGHTERS.get(), "Jet Fighters");
            en.insert_tech(ids::HEAVY_BOMBERS.get(), "Heavy Bombers");
        }
        game_config.validate().expect("techs wire validates");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.techs.insert(
            PowerId::new(0),
            BTreeSet::from([TechId::new(ids::JET_FIGHTERS.get()), TechId::new(ids::HEAVY_BOMBERS.get())]),
        );

        let wire = game_state_to_openapi(&rules, &state).unwrap();
        assert_eq!(
            wire.techs.additional_properties.get("0").map(|v| {
                let mut sorted = v.clone();
                sorted.sort_unstable();
                sorted
            }),
            Some(vec![ids::JET_FIGHTERS.get(), ids::HEAVY_BOMBERS.get()])
        );
        let back = game_state_from_openapi(&rules, &wire).unwrap();
        assert_eq!(back.techs, state.techs);
    }

    #[test]
    fn validate_wire_move_rejects_overlong_path() {
        let path = (0..=MAX_UNIT_MOVE_PATH_LEN).map(|id| wire_travel(TerritoryId::new(id as u16))).collect();
        let mv = openapi_gen::UnitMove {
            origin: 0,
            path,
            stack: Box::new(wire_stack_new(0u16, 0u16, 1)),
            destination_layer: None,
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

#[cfg(any(test, feature = "test-support"))]
pub mod test;

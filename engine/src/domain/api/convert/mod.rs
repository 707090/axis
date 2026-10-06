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
use crate::domain::catalog::{AllianceId, CatalogResolved, Catalogs, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitId};
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatHits;
use crate::domain::phase::TurnPhase;
use crate::domain::purchases::Purchases;
use crate::domain::ruleset::Ruleset;
use crate::domain::stack::{
    BattleSide, BoardLayer, BoardPlacements, LayeredUnitStacks, MAX_UNIT_MOVE_PATH_LEN, MoveAction, PlacedUnitStacks, StackError, UnitMove, UnitMoves,
    UnitStack, UnitStacks, empty_board_placements,
};
use crate::domain::state::GameState;
use crate::domain::structure::{PlacedStructures, StructureStack};
use crate::domain::turn_history::TurnHistory;
use crate::random::RollSeed;

mod error;
mod play_error;

pub(crate) use play_error::movement_error_to_openapi;
pub use play_error::{next_phase_error_from_openapi, next_phase_error_to_openapi};

pub use error::{ConvertError, TerritoryKeyContext};

fn turn_phase_to_openapi(phase: TurnPhase) -> openapi_gen::TurnPhase {
    match phase {
        TurnPhase::Research { step } => openapi_gen::TurnPhase::TurnPhaseResearch(openapi_gen::TurnPhaseResearch {
            step: research_step_to_openapi(step),
        }),
        TurnPhase::Purchase => openapi_gen::TurnPhase::TurnPhasePurchase(openapi_gen::TurnPhasePurchase::default()),
        TurnPhase::CombatMove => openapi_gen::TurnPhase::TurnPhaseCombatMove(openapi_gen::TurnPhaseCombatMove::default()),
        TurnPhase::CommitInterceptors { power } => {
            openapi_gen::TurnPhase::TurnPhaseCommitInterceptors(openapi_gen::TurnPhaseCommitInterceptors { power: power.get() })
        }
        TurnPhase::CombatSelectBattle => openapi_gen::TurnPhase::TurnPhaseCombatSelectBattle(openapi_gen::TurnPhaseCombatSelectBattle::default()),
        TurnPhase::Combat { step } => openapi_gen::TurnPhase::TurnPhaseCombat(openapi_gen::TurnPhaseCombat {
            step: combat_step_to_openapi(step),
        }),
        TurnPhase::StrategicBombing { step } => openapi_gen::TurnPhase::TurnPhaseStrategicBombing(openapi_gen::TurnPhaseStrategicBombing {
            step: sbr_raid_step_to_openapi(step),
        }),
        TurnPhase::StrandedAircraftLanding { power } => {
            openapi_gen::TurnPhase::TurnPhaseStrandedAircraftLanding(openapi_gen::TurnPhaseStrandedAircraftLanding { power: power.get() })
        }
        TurnPhase::NoncombatMove => openapi_gen::TurnPhase::TurnPhaseNoncombatMove(openapi_gen::TurnPhaseNoncombatMove::default()),
        TurnPhase::Mobilization => openapi_gen::TurnPhase::TurnPhaseMobilization(openapi_gen::TurnPhaseMobilization::default()),
        TurnPhase::GameOver { victor } => openapi_gen::TurnPhase::TurnPhaseGameOver(openapi_gen::TurnPhaseGameOver { victor: victor.get() }),
    }
}

pub(crate) fn turn_phase_from_openapi(phase: openapi_gen::TurnPhase) -> TurnPhase {
    match phase {
        openapi_gen::TurnPhase::TurnPhaseResearch(research) => TurnPhase::Research {
            step: research_step_from_openapi(research.step),
        },
        openapi_gen::TurnPhase::TurnPhasePurchase(_) => TurnPhase::Purchase,
        openapi_gen::TurnPhase::TurnPhaseCombatMove(_) => TurnPhase::CombatMove,
        openapi_gen::TurnPhase::TurnPhaseCommitInterceptors(commit) => TurnPhase::CommitInterceptors {
            power: PowerId::new(commit.power),
        },
        openapi_gen::TurnPhase::TurnPhaseCombatSelectBattle(_) => TurnPhase::CombatSelectBattle,
        openapi_gen::TurnPhase::TurnPhaseCombat(combat) => TurnPhase::Combat {
            step: combat_step_from_openapi(combat.step),
        },
        openapi_gen::TurnPhase::TurnPhaseStrategicBombing(sbr) => TurnPhase::StrategicBombing {
            step: sbr_raid_step_from_openapi(sbr.step),
        },
        openapi_gen::TurnPhase::TurnPhaseStrandedAircraftLanding(landing) => TurnPhase::StrandedAircraftLanding {
            power: PowerId::new(landing.power),
        },
        openapi_gen::TurnPhase::TurnPhaseNoncombatMove(_) => TurnPhase::NoncombatMove,
        openapi_gen::TurnPhase::TurnPhaseMobilization(_) => TurnPhase::Mobilization,
        openapi_gen::TurnPhase::TurnPhaseGameOver(over) => TurnPhase::GameOver {
            victor: AllianceId::new(over.victor),
        },
    }
}

fn research_step_to_openapi(step: crate::domain::phase::ResearchStep) -> openapi_gen::ResearchStep {
    match step {
        crate::domain::phase::ResearchStep::BuyDice => openapi_gen::ResearchStep::BuyDice,
        crate::domain::phase::ResearchStep::SelectChart => openapi_gen::ResearchStep::SelectChart,
    }
}

fn research_step_from_openapi(step: openapi_gen::ResearchStep) -> crate::domain::phase::ResearchStep {
    match step {
        openapi_gen::ResearchStep::BuyDice => crate::domain::phase::ResearchStep::BuyDice,
        openapi_gen::ResearchStep::SelectChart => crate::domain::phase::ResearchStep::SelectChart,
    }
}

fn sbr_raid_step_to_openapi(step: crate::domain::phase::SbrRaidStep) -> openapi_gen::SbrRaidStep {
    match step {
        crate::domain::phase::SbrRaidStep::DefenderCasualties => openapi_gen::SbrRaidStep::DefenderCasualties,
        crate::domain::phase::SbrRaidStep::AttackerCasualties => openapi_gen::SbrRaidStep::AttackerCasualties,
        crate::domain::phase::SbrRaidStep::FacilityAaaCasualties => openapi_gen::SbrRaidStep::FacilityAaaCasualties,
    }
}

fn sbr_raid_step_from_openapi(step: openapi_gen::SbrRaidStep) -> crate::domain::phase::SbrRaidStep {
    match step {
        openapi_gen::SbrRaidStep::DefenderCasualties => crate::domain::phase::SbrRaidStep::DefenderCasualties,
        openapi_gen::SbrRaidStep::AttackerCasualties => crate::domain::phase::SbrRaidStep::AttackerCasualties,
        openapi_gen::SbrRaidStep::FacilityAaaCasualties => crate::domain::phase::SbrRaidStep::FacilityAaaCasualties,
    }
}

fn combat_step_to_openapi(step: crate::domain::phase::CombatStep) -> openapi_gen::CombatStep {
    match step {
        crate::domain::phase::CombatStep::SelectBombardment => openapi_gen::CombatStep::CombatStepLive(openapi_gen::CombatStepLive::SelectBombardment),
        crate::domain::phase::CombatStep::BombardCasualties => openapi_gen::CombatStep::CombatStepLive(openapi_gen::CombatStepLive::BombardCasualties),
        crate::domain::phase::CombatStep::AaaCasualties => openapi_gen::CombatStep::CombatStepLive(openapi_gen::CombatStepLive::AaaCasualties),
        crate::domain::phase::CombatStep::AttackerDecision => openapi_gen::CombatStep::CombatStepLive(openapi_gen::CombatStepLive::AttackerDecision),
        crate::domain::phase::CombatStep::Submerge { battleside } => openapi_gen::CombatStep::CombatStepSubmerge(openapi_gen::CombatStepSubmerge {
            kind: openapi_gen::CombatStepSubmergeKind::Submerge,
            battleside: battle_side_to_openapi(battleside),
        }),
        crate::domain::phase::CombatStep::Casualties { battleside, firststrike } => {
            openapi_gen::CombatStep::CombatStepCasualties(openapi_gen::CombatStepCasualties {
                kind: openapi_gen::CombatStepCasualtiesKind::Casualties,
                battleside: battle_side_to_openapi(battleside),
                firststrike,
            })
        }
    }
}

fn combat_step_from_openapi(step: openapi_gen::CombatStep) -> crate::domain::phase::CombatStep {
    match step {
        openapi_gen::CombatStep::CombatStepLive(live) => match live {
            openapi_gen::CombatStepLive::SelectBombardment => crate::domain::phase::CombatStep::SelectBombardment,
            openapi_gen::CombatStepLive::BombardCasualties => crate::domain::phase::CombatStep::BombardCasualties,
            openapi_gen::CombatStepLive::AaaCasualties => crate::domain::phase::CombatStep::AaaCasualties,
            openapi_gen::CombatStepLive::AttackerDecision => crate::domain::phase::CombatStep::AttackerDecision,
        },
        openapi_gen::CombatStep::CombatStepSubmerge(submerge) => crate::domain::phase::CombatStep::Submerge {
            battleside: battle_side_from_openapi(submerge.battleside),
        },
        openapi_gen::CombatStep::CombatStepCasualties(casualties) => crate::domain::phase::CombatStep::Casualties {
            battleside: battle_side_from_openapi(casualties.battleside),
            firststrike: casualties.firststrike,
        },
    }
}

fn battle_side_to_openapi(side: BattleSide) -> openapi_gen::BattleSide {
    match side {
        BattleSide::Attacker => openapi_gen::BattleSide::Attacker,
        BattleSide::Defender => openapi_gen::BattleSide::Defender,
    }
}

fn battle_side_from_openapi(side: openapi_gen::BattleSide) -> BattleSide {
    match side {
        openapi_gen::BattleSide::Attacker => BattleSide::Attacker,
        openapi_gen::BattleSide::Defender => BattleSide::Defender,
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

fn board_layer_from_openapi(layer: &openapi_gen::BoardLayer) -> BoardLayer {
    match layer {
        openapi_gen::BoardLayer::Default => BoardLayer::Default,
        openapi_gen::BoardLayer::StructureAirspace => BoardLayer::StructureAirspace,
        openapi_gen::BoardLayer::Beaches => BoardLayer::Beaches,
        openapi_gen::BoardLayer::Retreated => BoardLayer::Retreated,
    }
}

fn board_layer_to_openapi(layer: BoardLayer) -> openapi_gen::BoardLayer {
    match layer {
        BoardLayer::Default => openapi_gen::BoardLayer::Default,
        BoardLayer::StructureAirspace => openapi_gen::BoardLayer::StructureAirspace,
        BoardLayer::Beaches => openapi_gen::BoardLayer::Beaches,
        BoardLayer::Retreated => openapi_gen::BoardLayer::Retreated,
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

fn borrowed_unit_stacks_to_openapi(catalogs: &Catalogs<'_>, stacks: &UnitStacks<'_>) -> openapi_gen::UnitStacks {
    UnitStacks::to_wire(&catalogs, stacks)
}

fn control_to_openapi(control: &BTreeMap<TerritoryDef<'_>, PowerDef<'_>>) -> openapi_gen::GameStateControl {
    let mut additional_properties = BTreeMap::new();
    for (territory, power) in control {
        additional_properties.insert(territory.id.get().to_string(), power.id.get());
    }
    openapi_gen::GameStateControl { additional_properties }
}

fn placed_stacks_to_territory_unit_stacks(catalogs: &Catalogs<'_>, stacks: &PlacedUnitStacks<'_>) -> openapi_gen::TerritoryUnitStacks {
    let mut additional_properties = BTreeMap::new();
    for (territory, unit_stacks) in stacks.iter() {
        additional_properties.insert(territory.id.get().to_string(), Box::new(borrowed_unit_stacks_to_openapi(catalogs, unit_stacks)));
    }
    openapi_gen::TerritoryUnitStacks { additional_properties }
}

fn board_to_openapi(catalogs: &Catalogs<'_>, board: &BoardPlacements<'_>) -> openapi_gen::GameStateBoard {
    openapi_gen::GameStateBoard {
        default: placed_stacks_to_territory_unit_stacks(catalogs, &board[BoardLayer::Default]),
        structure_airspace: placed_stacks_to_territory_unit_stacks(catalogs, &board[BoardLayer::StructureAirspace]),
        beaches: placed_stacks_to_territory_unit_stacks(catalogs, &board[BoardLayer::Beaches]),
        retreated: placed_stacks_to_territory_unit_stacks(catalogs, &board[BoardLayer::Retreated]),
    }
}

fn active_battle_to_openapi(catalogs: &Catalogs<'_>, battle: &ActiveBattle<'_>) -> openapi_gen::ActiveBattle {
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
    for (battle, sources) in &history.combat_attack_sources {
        let mut ids: Vec<u16> = sources.iter().map(|id| id.get()).collect();
        ids.sort_unstable();
        combat_attack_sources.insert(battle.get().to_string(), ids);
    }
    let mut sea_friendly_at_turn_start: Vec<u16> = history.sea_friendly_at_turn_start.iter().map(|id| id.get()).collect();
    sea_friendly_at_turn_start.sort_unstable();
    let mut disengaged_territories: Vec<u16> = history.disengaged_territories.iter().map(|id| id.get()).collect();
    disengaged_territories.sort_unstable();
    openapi_gen::TurnHistory {
        control_at_turn_start: openapi_gen::TurnHistoryControlAtTurnStart {
            additional_properties: control_to_openapi(&history.control_at_turn_start).additional_properties,
        },
        sea_friendly_at_turn_start,
        combat_unloads: history.combat_unloads.iter().map(|&(sea, land, count)| vec![sea.get(), land.get(), count]).collect(),
        combat_attack_sources: openapi_gen::TurnHistoryCombatAttackSources {
            additional_properties: combat_attack_sources,
        },
        concluded_combats: history.concluded_combats.iter().map(|id| id.get()).collect(),
        disengaged_territories,
    }
}

/// Rebuild live [`TurnHistory`] from the OpenAPI wire snapshot.
pub fn turn_history_from_openapi<'a>(catalogs: &Catalogs<'a>, wire: &openapi_gen::TurnHistory) -> Result<TurnHistory<'a>, ConvertError> {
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

    Ok(TurnHistory {
        control_at_turn_start,
        sea_friendly_at_turn_start,
        combat_unloads,
        combat_attack_sources,
        concluded_combats,
        disengaged_territories,
    })
}

pub fn game_state_to_openapi(catalogs: &Catalogs<'_>, state: &GameState<'_>) -> Result<openapi_gen::GameState, ConvertError> {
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
        ipc: {
            // Convert internal map keyed by PowerId into a dense Vec<u16> ordered by power index.
            let mut v = vec![0u16; catalogs.power_index_span()];
            for (power_id, &wallet) in &state.ipc {
                v[power_id.as_usize()] = wallet;
            }
            v
        },
        current_power: state.current_power().id.get(),
        phase: turn_phase_to_openapi(state.phase),
        pending_purchases: Purchases::to_wire(&catalogs, &state.pending_purchases),
        techs: techs_to_openapi(&state.techs),
        active_battle: state.active_battle.as_ref().map(|battle| active_battle_to_openapi(catalogs, battle)),
        turn_history: turn_history_to_openapi(&state.turn_history),
    })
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

fn techs_from_openapi(
    catalogs: &Catalogs<'_>,
    wire: &openapi_gen::GameStateTechs,
) -> Result<BTreeMap<PowerId, BTreeSet<crate::domain::catalog::TechId>>, ConvertError> {
    use crate::domain::catalog::TechId;
    let mut out = BTreeMap::new();
    for (key, tech_ids) in &wire.additional_properties {
        let power_id = key.parse::<u16>().map(PowerId::new).map_err(|_| ConvertError::InvalidWire(format!("invalid game state techs power id `{key}`")))?;
        PowerDef::from_wire(catalogs, &power_id).map_err(ConvertError::from_validate)?;
        let mut owned = BTreeSet::new();
        for &raw in tech_ids {
            let tech_id = TechId::new(raw);
            crate::domain::catalog::TechDef::from_wire(catalogs, &tech_id).map_err(ConvertError::from_validate)?;
            owned.insert(tech_id);
        }
        if !owned.is_empty() {
            out.insert(power_id, owned);
        }
    }
    Ok(out)
}

fn control_from_openapi<'a>(
    catalogs: &Catalogs<'a>,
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
    catalogs: &Catalogs<'a>,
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

fn board_from_openapi<'a>(catalogs: &Catalogs<'a>, board: &openapi_gen::GameStateBoard) -> Result<BoardPlacements<'a>, ConvertError> {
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

fn structures_from_openapi<'a>(catalogs: &Catalogs<'a>, structures: &openapi_gen::GameStateStructures) -> Result<PlacedStructures<'a>, ConvertError> {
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

fn active_battle_from_openapi<'a>(catalogs: &Catalogs<'a>, battle: &openapi_gen::ActiveBattle) -> Result<ActiveBattle<'a>, ConvertError> {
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
pub fn game_state_from_openapi<'a>(catalogs: &Catalogs<'a>, wire: &openapi_gen::GameState) -> Result<GameState<'a>, ConvertError> {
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
    let techs = techs_from_openapi(catalogs, &wire.techs)?;
    let active_battle = wire.active_battle.as_ref().map(|battle| active_battle_from_openapi(catalogs, battle)).transpose()?;
    let turn_history = turn_history_from_openapi(&catalogs, &wire.turn_history)?;

    let ipc_map: BTreeMap<PowerId, u16> = wire.ipc.iter().enumerate().map(|(i, &v)| (PowerId::new(i as u16), v)).collect();

    let state = GameState::from_parts(
        control,
        board,
        structures,
        ipc_map,
        current_power,
        turn_phase_from_openapi(wire.phase.clone()),
        pending_purchases,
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
pub fn unit_move_from_openapi<'a>(catalogs: &Catalogs<'a>, mv: &openapi_gen::UnitMove) -> Result<UnitMove<'a>, ConvertError> {
    let stack = UnitStack::from_wire(&catalogs, mv.stack.as_ref()).map_err(ConvertError::from_validate)?;
    let origin = TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(mv.origin))).map_err(ConvertError::from_validate)?;
    let mut path = Vec::with_capacity(mv.path.len());
    for step in &mv.path {
        path.push(move_action_from_openapi(catalogs, step)?);
    }
    let destination_layer = mv.destination_layer.as_ref().map(board_layer_from_openapi).unwrap_or_default();
    UnitMove::new(origin, path, stack, destination_layer).map_err(ConvertError::from_movement_wire)
}

/// Like [`unit_move_from_openapi`] but allows empty path + default layer (graded search seeds).
pub fn unit_move_from_openapi_for_search<'a>(catalogs: &Catalogs<'a>, mv: &openapi_gen::UnitMove) -> Result<UnitMove<'a>, ConvertError> {
    let stack = UnitStack::from_wire(&catalogs, mv.stack.as_ref()).map_err(ConvertError::from_validate)?;
    let origin = TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(mv.origin))).map_err(ConvertError::from_validate)?;
    let mut path = Vec::with_capacity(mv.path.len());
    for step in &mv.path {
        path.push(move_action_from_openapi(catalogs, step)?);
    }
    let destination_layer = mv.destination_layer.as_ref().map(board_layer_from_openapi).unwrap_or_default();
    UnitMove::for_search(origin, path, stack, destination_layer).map_err(ConvertError::from_movement_wire)
}

fn bombard_selection_from_openapi<'a>(catalogs: &Catalogs<'a>, selection: &openapi_gen::BombardSelection) -> Result<BombardSelection<'a>, ConvertError> {
    Ok(BombardSelection {
        sea: TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(selection.sea))).map_err(ConvertError::from_validate)?,
        land: TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(selection.land))).map_err(ConvertError::from_validate)?,
        stack: UnitStack::from_wire(&catalogs, selection.stack.as_ref()).map_err(ConvertError::from_validate)?,
    })
}

fn move_action_from_openapi<'a>(catalogs: &Catalogs<'a>, step: &openapi_gen::MoveAction) -> Result<MoveAction<'a>, ConvertError> {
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

pub(crate) fn move_action_to_openapi(catalogs: &Catalogs<'_>, step: &MoveAction<'_>) -> openapi_gen::MoveAction {
    match step {
        MoveAction::Travel(territory) => openapi_gen::MoveAction::MoveActionTravel(openapi_gen::MoveActionTravel { territory: territory.id.get() }),
        MoveAction::Unload(territory) => openapi_gen::MoveAction::MoveActionUnload(openapi_gen::MoveActionUnload { territory: territory.id.get() }),
        MoveAction::Load { territory, cargo } => openapi_gen::MoveAction::MoveActionLoad(openapi_gen::MoveActionLoad {
            territory: territory.id.get(),
            cargo: Box::new(UnitStack::to_wire(catalogs, cargo)),
        }),
    }
}

/// Resolve wire unit moves into catalog borrows from `catalogs`.
pub fn unit_moves_from_openapi<'a>(catalogs: &Catalogs<'a>, moves: &[openapi_gen::UnitMove]) -> Result<UnitMoves<'a>, ConvertError> {
    let mut out = Vec::with_capacity(moves.len());
    for unit_move in moves {
        out.push(unit_move_from_openapi(&catalogs, unit_move)?);
    }
    Ok(UnitMoves::new(out))
}

/// Like [`unit_moves_from_openapi`] but allows empty path + default layer (graded search seeds).
pub fn unit_moves_from_openapi_for_search<'a>(catalogs: &Catalogs<'a>, moves: &[openapi_gen::UnitMove]) -> Result<UnitMoves<'a>, ConvertError> {
    let mut out = Vec::with_capacity(moves.len());
    for unit_move in moves {
        out.push(unit_move_from_openapi_for_search(&catalogs, unit_move)?);
    }
    Ok(UnitMoves::new(out))
}

pub fn combat_move_orders_from_openapi<'a>(catalogs: &Catalogs<'a>, action: &openapi_gen::PhaseActionCombatMove) -> Result<CombatMoveOrders<'a>, ConvertError> {
    let mut disengaged = BTreeSet::new();
    for &id in &action.disengaged_territories {
        disengaged.insert(TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(id))).map_err(ConvertError::from_validate)?);
    }
    Ok(CombatMoveOrders::new(unit_moves_from_openapi(catalogs, &action.moves)?, disengaged))
}

/// Resolve wire purchase orders into catalog borrows from `catalogs`.
pub fn purchase_action_from_openapi<'a>(catalogs: &Catalogs<'a>, orders: &openapi_gen::Purchases) -> Result<PurchaseAction<'a>, ConvertError> {
    Ok(PurchaseAction::new(
        Purchases::from_wire(&catalogs, orders).map_err(ConvertError::from_validate)?,
    ))
}

/// Resolve wire mobilization placements into catalog borrows from `catalogs`.
pub fn mobilization_action_from_openapi<'a>(
    catalogs: &Catalogs<'a>,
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
        let resolved = StructureStack::from_wire(&catalogs, placement).map_err(ConvertError::from_validate)?;
        resolved_structures.insert(territory, resolved);
    }
    Ok(MobilizationAction::new(unit_placements, resolved_structures))
}

/// Resolve a wire attack order into catalog borrows from `catalogs`.
pub fn attack_order_from_openapi<'a>(catalogs: &Catalogs<'a>, order: &openapi_gen::AttackOrder) -> Result<AttackOrder<'a>, ConvertError> {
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
    catalogs: &Catalogs<'a>,
    _ruleset: &Ruleset<'a>,
    action: &openapi_gen::PhaseAction,
) -> Result<PhaseAction<'a>, ConvertError> {
    let _ = _ruleset;
    Ok(match action {
        openapi_gen::PhaseAction::PhaseActionPurchase(action) => PhaseAction::Purchase(purchase_action_from_openapi(catalogs, &action.orders)?),
        openapi_gen::PhaseAction::PhaseActionCombatMove(action) => {
            validate_wire_moves(&action.moves)?;
            PhaseAction::CombatMove(combat_move_orders_from_openapi(catalogs, action)?)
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
        openapi_gen::PhaseAction::PhaseActionSelectStacks(action) => {
            PhaseAction::SelectStacks(layered_unit_stacks_from_openapi(catalogs, &action.select_stacks)?)
        }
        openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(action) => PhaseAction::AttackerCombatDecision {
            order: attack_order_from_openapi(catalogs, &action.order)?,
        },
        openapi_gen::PhaseAction::PhaseActionMove(action) => {
            validate_wire_moves(&action.moves)?;
            PhaseAction::Move(unit_moves_from_openapi(catalogs, &action.moves)?)
        }
        openapi_gen::PhaseAction::PhaseActionMobilization(action) => {
            let placements = parse_mobilization_placements(&action.placements)?;
            let structure_placements = parse_mobilization_structure_placements(&action.structure_placements)?;
            PhaseAction::Mobilization(mobilization_action_from_openapi(catalogs, &placements, &structure_placements)?)
        }
        openapi_gen::PhaseAction::PhaseActionResearchBuy(action) => PhaseAction::ResearchBuy { dice_count: action.dice_count },
        openapi_gen::PhaseAction::PhaseActionResearchSelectChart(action) => PhaseAction::ResearchSelectChart { chart: action.chart },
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

pub fn layered_unit_stacks_to_openapi(catalogs: &Catalogs<'_>, layered: &LayeredUnitStacks<'_>) -> openapi_gen::LayeredUnitStacks {
    let mut additional_properties = BTreeMap::new();
    for (layer, stacks) in layered.iter() {
        if !stacks.is_empty() {
            additional_properties.insert(layer.as_str().to_string(), Box::new(borrowed_unit_stacks_to_openapi(catalogs, stacks)));
        }
    }
    openapi_gen::LayeredUnitStacks { additional_properties }
}

pub fn layered_unit_stacks_from_openapi<'a>(catalogs: &Catalogs<'a>, wire: &openapi_gen::LayeredUnitStacks) -> Result<LayeredUnitStacks<'a>, ConvertError> {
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

#[cfg(test)]
mod tests {
    use super::test::{unit_stacks_from_wire, unit_stacks_single, wire_stack_aircraft, wire_stack_carrier, wire_stack_new, wire_travel};
    use super::*;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::purchases::Purchases;
    use crate::domain::stack::StackError;

    #[test]
    fn game_state_converts_control_and_stacks_explicitly() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mut state = GameState::from_game_config(&catalogs, &game_config.ruleset());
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

        let openapi = game_state_to_openapi(&catalogs, &state).unwrap();
        assert_eq!(openapi.control.additional_properties.get("0"), Some(&0));
        assert!(!openapi.control.additional_properties.contains_key("1"));
        assert_eq!(openapi.control.additional_properties.get("2"), Some(&1));
        assert_eq!(openapi.current_power, 0);
        assert!(matches!(openapi.phase, openapi_gen::TurnPhase::TurnPhaseCombatMove(_)));
        assert!(openapi.active_battle.is_none());
        assert!(!openapi.board.default.additional_properties.is_empty());
    }

    #[test]
    fn pending_purchases_encode() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mut state = GameState::from_game_config(&catalogs, &game_config.ruleset());
        state.pending_purchases = Purchases {
            units: UnitStacks::from_wire(&catalogs, &unit_stacks_single(wire_stack_new(0u16, 0u16, 2))).unwrap(),
            ..Purchases::new()
        };
        let openapi = game_state_to_openapi(&catalogs, &state).unwrap();
        assert_eq!(openapi.pending_purchases.units.len(), 1);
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

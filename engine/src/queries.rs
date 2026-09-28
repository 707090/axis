//! Client-facing query helpers over OpenAPI JSON (used by the WASM ABI).

use crate::action::movement::load::{carrier_can_accept_cargoes, legal_load_cargo, legal_load_destinations, legal_unload_destinations};
use crate::action::movement::{legal_strategic_bombing_destinations, legal_travel_destinations, shortest_strategic_bombing_path, shortest_travel_path};
use crate::domain::api::convert::{ConvertError, game_state_from_openapi, turn_phase_from_openapi};
use crate::domain::api::game_config::{EngineGameConfig, GameConfigLoadError};
use crate::domain::api::openapi_gen;
use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId};
use crate::domain::combat::BattleKind;
use crate::domain::phase::TurnPhase;
use crate::domain::ruleset::ValidateError;
use crate::domain::stack::{ActiveAbilityPred, BattleSide, UnitPred, UnitStack, enemy_has_suppressor};

#[derive(Debug)]
pub enum QueryError {
    Ruleset(GameConfigLoadError),
    Json(serde_json::Error),
    Convert(ConvertError),
    Validate(ValidateError),
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QueryError::Ruleset(err) => write!(f, "{err}"),
            QueryError::Json(err) => write!(f, "{err}"),
            QueryError::Convert(err) => write!(f, "{err}"),
            QueryError::Validate(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for QueryError {}

impl From<GameConfigLoadError> for QueryError {
    fn from(err: GameConfigLoadError) -> Self {
        Self::Ruleset(err)
    }
}

impl From<serde_json::Error> for QueryError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

impl From<ConvertError> for QueryError {
    fn from(err: ConvertError) -> Self {
        Self::Convert(err)
    }
}

impl From<ValidateError> for QueryError {
    fn from(err: ValidateError) -> Self {
        Self::Validate(err)
    }
}

fn battle_kind_to_openapi(kind: BattleKind) -> openapi_gen::BattleKind {
    match kind {
        BattleKind::Amphibious => openapi_gen::BattleKind::Amphibious,
        BattleKind::StrategicBombing => openapi_gen::BattleKind::StrategicBombing,
        BattleKind::Regular => openapi_gen::BattleKind::Regular,
    }
}

/// Load catalogs + board from a GameConfig JSON document and companion strings pack.
pub fn load_game_config_json(ruleset_json: &str, strings_json: &str) -> Result<EngineGameConfig, QueryError> {
    Ok(EngineGameConfig::from_json_with_strings(ruleset_json, strings_json)?)
}

#[cfg(test)]
mod load_game_config_json_tests {
    use super::*;

    #[test]
    fn aa_1942_loads_with_strings() {
        load_game_config_json(
            include_str!("../config/components/1942/base.json"),
            include_str!("../config/strings/aa_1942.en.json"),
        )
        .expect("1942 base + strings");
    }

    #[test]
    fn aa_1942_rejected_without_display_names() {
        let err = EngineGameConfig::from_json(include_str!("../config/components/1942/base.json")).expect_err("empty strings must fail");
        let msg = err.to_string();
        assert!(msg.contains("missing"), "{msg}");
        assert!(msg.contains("display name"), "{msg}");
    }
}

fn decode_live_state<'a>(game_config: &'a EngineGameConfig, state_json: &str) -> Result<crate::domain::state::GameState<'a>, QueryError> {
    let wire: openapi_gen::GameState = serde_json::from_str(state_json)?;
    Ok(game_state_from_openapi(&game_config.catalogs, &wire)?)
}

fn pending_battle_to_openapi(battle: crate::domain::PendingBattle) -> openapi_gen::PendingBattle {
    openapi_gen::PendingBattle {
        territory: battle.territory.get(),
        kind: battle_kind_to_openapi(battle.kind),
        trivial: battle.trivial,
    }
}

/// Reconstruct live state from wire JSON and return OpenAPI `PendingBattle` values.
pub fn pending_battles_json(game_config: &EngineGameConfig, state_json: &str) -> Result<Vec<openapi_gen::PendingBattle>, QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    Ok(live.pending_battles(&game_config.ruleset().board).into_iter().map(pending_battle_to_openapi).collect())
}

/// Pending battles that may be resolved now (battle-order filtered).
pub fn resolvable_battles_json(game_config: &EngineGameConfig, state_json: &str) -> Result<Vec<openapi_gen::PendingBattle>, QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    Ok(live.resolvable_battles(&game_config.ruleset().board).into_iter().map(pending_battle_to_openapi).collect())
}

/// Reconstruct live state from wire JSON and return OpenAPI `MobilizationSite` values.
pub fn mobilization_sites_json(game_config: &EngineGameConfig, state_json: &str) -> Result<Vec<openapi_gen::MobilizationSite>, QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    let ruleset = game_config.ruleset();
    Ok(crate::domain::structure::mobilization_sites(&live, &ruleset.board)
        .into_iter()
        .map(|site| openapi_gen::MobilizationSite {
            territory: site.territory.id.get(),
            capacity: site.capacity,
            damage: site.placement.damage,
            can_mobilize_sea: site.can_mobilize_sea,
        })
        .collect())
}

fn territory_relation(
    game_config: &EngineGameConfig,
    state_json: &str,
    territory: u16,
    power: u16,
    predicate: impl FnOnce(&crate::domain::state::GameState<'_>, crate::domain::catalog::TerritoryDef<'_>, crate::domain::catalog::PowerDef<'_>) -> bool,
) -> Result<bool, QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    let territory = TerritoryDef::from_wire(&game_config.catalogs, &(TerritoryId::new(territory)))?;
    let power = PowerDef::from_wire(&game_config.catalogs, &(PowerId::new(power)))?;
    Ok(predicate(&live, territory, power))
}

/// Whether `territory` is hostile to `power` in the reconstructed wire state.
pub fn is_territory_hostile_json(game_config: &EngineGameConfig, state_json: &str, territory: u16, power: u16) -> Result<bool, QueryError> {
    territory_relation(game_config, state_json, territory, power, |state, territory, power| {
        state.is_territory_hostile(territory, power)
    })
}

/// Whether `territory` is friendly to `power` in the reconstructed wire state.
pub fn is_territory_friendly_json(game_config: &EngineGameConfig, state_json: &str, territory: u16, power: u16) -> Result<bool, QueryError> {
    territory_relation(game_config, state_json, territory, power, |state, territory, power| {
        state.is_territory_friendly(territory, power)
    })
}

/// Whether `territory` is attackable by `power` in the reconstructed wire state.
pub fn is_territory_attackable_json(game_config: &EngineGameConfig, state_json: &str, territory: u16, power: u16) -> Result<bool, QueryError> {
    territory_relation(game_config, state_json, territory, power, |state, territory, power| {
        state.is_territory_attackable(territory, power)
    })
}

fn battle_side_from_openapi(side: openapi_gen::BattleSide) -> BattleSide {
    match side {
        openapi_gen::BattleSide::Attacker => BattleSide::Attacker,
        openapi_gen::BattleSide::Defender => BattleSide::Defender,
    }
}

#[derive(serde::Serialize)]
pub(crate) struct CombatRollSegmentWire {
    count: u16,
    bonus: u16,
    threshold: u16,
}

#[derive(serde::Serialize)]
pub(crate) struct CombatRollGroupWire {
    stack: openapi_gen::UnitStack,
    side: openapi_gen::BattleSide,
    segments: Vec<CombatRollSegmentWire>,
    active_abilities: Vec<openapi_gen::UnitAbilityTag>,
}

#[derive(serde::Serialize)]
pub(crate) struct CombatDiceSlotWire {
    side: openapi_gen::BattleSide,
    power: u16,
    unit: Option<u16>,
    threshold: u16,
}

#[derive(serde::Serialize)]
pub(crate) struct CombatRollPreviewWire {
    groups: Vec<CombatRollGroupWire>,
    bombard: Vec<CombatRollGroupWire>,
    dice_slots: Vec<CombatDiceSlotWire>,
    facility_aa: bool,
}

fn roll_group_to_wire(catalogs: &crate::domain::catalog::Catalogs, group: crate::domain::combat::CombatRollGroup<'_>) -> CombatRollGroupWire {
    CombatRollGroupWire {
        stack: UnitStack::to_wire(catalogs, &group.stack),
        side: battle_side_to_openapi(group.side),
        segments: group
            .segments
            .iter()
            .map(|segment| CombatRollSegmentWire {
                count: segment.count,
                bonus: segment.bonus,
                threshold: segment.threshold,
            })
            .collect(),
        active_abilities: group.active_abilities,
    }
}

/// Support-expanded combat roll groups, selected bombard firers, and current-batch dice slots.
pub(crate) fn combat_roll_preview_json(game_config: &EngineGameConfig, state_json: &str) -> Result<CombatRollPreviewWire, QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    let preview = crate::domain::combat::combat_roll_preview(&live, &game_config.ruleset().board);
    Ok(CombatRollPreviewWire {
        groups: preview.groups.into_iter().map(|group| roll_group_to_wire(&game_config.catalogs, group)).collect(),
        bombard: preview.bombard.into_iter().map(|group| roll_group_to_wire(&game_config.catalogs, group)).collect(),
        dice_slots: preview
            .dice_slots
            .into_iter()
            .map(|slot| CombatDiceSlotWire {
                side: battle_side_to_openapi(slot.side),
                power: slot.power.get(),
                unit: slot.unit.map(|unit| unit.get()),
                threshold: slot.threshold,
            })
            .collect(),
        facility_aa: preview.facility_aa,
    })
}

/// Whether `ability` is present and unsuppressed on `stack` given the active battle's stacks.
pub fn ability_is_active_json(game_config: &EngineGameConfig, state_json: &str, stack_json: &str, ability_json: &str) -> Result<bool, QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    let stacks = live.active_battle_stacks_owned().unwrap_or_default();
    let wire: openapi_gen::UnitStack = serde_json::from_str(stack_json)?;
    let stack = UnitStack::from_wire(&game_config.catalogs, &wire)?;
    let ability: openapi_gen::UnitAbilityTag = serde_json::from_str(ability_json)?;
    Ok(ActiveAbilityPred::new(&stacks, live.current_power(), ability).matches(&stack))
}

/// Whether the enemy of `holder_side` has `ability` among the active battle's stacks.
pub fn enemy_has_ability_json(game_config: &EngineGameConfig, state_json: &str, holder_side_json: &str, ability_json: &str) -> Result<bool, QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    let stacks = live.active_battle_stacks_owned().unwrap_or_default();
    let side = battle_side_from_openapi(serde_json::from_str(holder_side_json)?);
    let ability: openapi_gen::UnitAbilityTag = serde_json::from_str(ability_json)?;
    Ok(enemy_has_suppressor(&stacks, live.current_power(), side)(ability))
}

fn battle_side_to_openapi(side: crate::domain::BattleSide) -> openapi_gen::BattleSide {
    match side {
        crate::domain::BattleSide::Attacker => openapi_gen::BattleSide::Attacker,
        crate::domain::BattleSide::Defender => openapi_gen::BattleSide::Defender,
    }
}

/// Required casualty side/hits plus eligible stacks for the current phase.
pub fn casualty_selection_json(game_config: &EngineGameConfig, state_json: &str) -> Result<openapi_gen::CasualtySelection, QueryError> {
    use crate::action::combat::casualties::{eligible_casualty_stacks, required_casualty_selection};
    use crate::domain::api::convert::{combat_hits_to_openapi, layered_unit_stacks_to_openapi};

    let live = decode_live_state(game_config, state_json)?;
    let required = live.active_battle.as_ref().and_then(|battle| required_casualty_selection(live.phase, battle)).map(|selection| {
        openapi_gen::RequiredCasualtySelection {
            side: battle_side_to_openapi(selection.side),
            hits: combat_hits_to_openapi(&selection.hits),
            total: selection.hits.total(),
        }
    });
    let eligible = layered_unit_stacks_to_openapi(&game_config.catalogs, &eligible_casualty_stacks(&live));
    Ok(openapi_gen::CasualtySelection { required, eligible })
}

/// Legal retreat options for the current attacker combat decision (`null` = air-only in place).
pub fn legal_retreat_destinations_json(game_config: &EngineGameConfig, state_json: &str) -> Result<Vec<Option<u16>>, QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    Ok(crate::action::legal_retreat_destinations(&live, &game_config.ruleset().board).into_iter().map(|id| id.map(|t| t.get())).collect())
}

/// Eligible submersible stacks for the current attacker/defender submerge phase.
pub fn submerge_selection_json(game_config: &EngineGameConfig, state_json: &str) -> Result<openapi_gen::LayeredUnitStacks, QueryError> {
    use crate::domain::api::convert::layered_unit_stacks_to_openapi;
    use crate::domain::eligible_submerge_stacks;

    let live = decode_live_state(game_config, state_json)?;
    Ok(layered_unit_stacks_to_openapi(&game_config.catalogs, &eligible_submerge_stacks(&live)))
}

#[derive(serde::Serialize)]
pub(crate) struct BombardSeaOptionWire {
    sea: u16,
    unload_cap: u16,
    min_arrived: u16,
    eligible: Vec<openapi_gen::UnitStack>,
}

#[derive(serde::Serialize)]
pub(crate) struct BombardSelectionQueryWire {
    land: u16,
    seas: Vec<BombardSeaOptionWire>,
}

/// Per-sea eligible shore-bombardment firers, unload caps, and min-arrived for the active land battle.
///
/// Empty `seas` outside `CombatSelectBombardment` (or when no amphibious land battle is open).
pub(crate) fn bombard_selection_json(game_config: &EngineGameConfig, state_json: &str) -> Result<BombardSelectionQueryWire, QueryError> {
    use crate::action::combat::bombard::bombard_selection_options;

    let live = decode_live_state(game_config, state_json)?;
    let Some((land, seas)) = bombard_selection_options(&live, &game_config.ruleset().board) else {
        return Ok(BombardSelectionQueryWire { land: 0, seas: Vec::new() });
    };
    Ok(BombardSelectionQueryWire {
        land: land.id.get(),
        seas: seas
            .into_iter()
            .map(|option| BombardSeaOptionWire {
                sea: option.sea.get(),
                unload_cap: option.unload_cap,
                min_arrived: option.min_arrived,
                eligible: option.eligible.into_iter().map(|stack| UnitStack::to_wire(&game_config.catalogs, stack)).collect(),
            })
            .collect(),
    })
}

/// PowerId of the seat entitled to submit the next action.
pub fn acting_power_json(game_config: &EngineGameConfig, state_json: &str) -> Result<u16, QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    Ok(live.acting_power().id.get())
}

/// Canonical bytes to Ed25519-sign for `playAction`.
pub fn action_signing_message_json(game_id: &str, history_len: u64, action_json: &str) -> Result<Vec<u8>, QueryError> {
    let action: openapi_gen::PhaseAction = serde_json::from_str(action_json)?;
    Ok(crate::domain::api::action_signing::action_signing_message(game_id, history_len, &action)?)
}

fn decode_move_phase(phase_json: &str) -> Result<TurnPhase, QueryError> {
    let wire: openapi_gen::TurnPhase = serde_json::from_str(phase_json)?;
    Ok(turn_phase_from_openapi(wire))
}

fn decode_travel_search_inputs<'a>(
    game_config: &'a EngineGameConfig,
    state_json: &str,
    origin: u16,
    stack_json: &str,
    phase_json: &str,
) -> Result<(crate::domain::state::GameState<'a>, TerritoryId, crate::domain::stack::UnitStack<'a>, TurnPhase), QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    let _ = TerritoryDef::from_wire(&game_config.catalogs, &(TerritoryId::new(origin)))?;
    let wire_stack: openapi_gen::UnitStack = serde_json::from_str(stack_json)?;
    let stack = UnitStack::from_wire(&game_config.catalogs, &wire_stack)?;
    let phase = decode_move_phase(phase_json)?;
    Ok((live, TerritoryId::new(origin), stack, phase))
}

/// Travel-only legal destinations for `origin` + wire `UnitStack` in `phase`.
///
/// `phase_json` is an OpenAPI `TurnPhase` JSON string (e.g. `"CombatMove"`).
/// Returns territory ids (excluding origin). Air landing across a batch is not checked.
pub fn legal_travel_destinations_json(
    game_config: &EngineGameConfig,
    state_json: &str,
    origin: u16,
    stack_json: &str,
    phase_json: &str,
) -> Result<Vec<u16>, QueryError> {
    let (live, origin, stack, phase) = decode_travel_search_inputs(game_config, state_json, origin, stack_json, phase_json)?;
    Ok(legal_travel_destinations(&live, &game_config.ruleset().board, origin, &stack, phase).into_iter().map(|id| id.get()).collect())
}

/// Shortest Travel-only path including `origin`, or `None` if unreachable / invalid dest.
///
/// `phase_json` is an OpenAPI `TurnPhase` JSON string. Client Travel hops are `path[1..]`.
pub fn shortest_travel_path_json(
    game_config: &EngineGameConfig,
    state_json: &str,
    origin: u16,
    destination: u16,
    stack_json: &str,
    phase_json: &str,
) -> Result<Option<Vec<u16>>, QueryError> {
    let (live, origin, stack, phase) = decode_travel_search_inputs(game_config, state_json, origin, stack_json, phase_json)?;
    let _ = TerritoryDef::from_wire(&game_config.catalogs, &(TerritoryId::new(destination)))?;
    Ok(
        shortest_travel_path(&live, &game_config.ruleset().board, origin, TerritoryId::new(destination), &stack, phase)
            .map(|path| path.into_iter().map(|id| id.get()).collect()),
    )
}

fn decode_sbr_search_inputs<'a>(
    game_config: &'a EngineGameConfig,
    state_json: &str,
    origin: u16,
    stack_json: &str,
) -> Result<(crate::domain::state::GameState<'a>, TerritoryId, UnitStack<'a>), QueryError> {
    let live = decode_live_state(game_config, state_json)?;
    let _ = TerritoryDef::from_wire(&game_config.catalogs, &(TerritoryId::new(origin)))?;
    let wire_stack: openapi_gen::UnitStack = serde_json::from_str(stack_json)?;
    let stack = UnitStack::from_wire(&game_config.catalogs, &wire_stack)?;
    Ok((live, TerritoryId::new(origin), stack))
}

/// Legal strategic bombing destinations for `origin` + wire `UnitStack` (Combat Move).
///
/// Returns territory ids (excluding origin). Empty for non-bombers. Air landing is not checked.
pub fn legal_strategic_bombing_destinations_json(
    game_config: &EngineGameConfig,
    state_json: &str,
    origin: u16,
    stack_json: &str,
) -> Result<Vec<u16>, QueryError> {
    let (live, origin, stack) = decode_sbr_search_inputs(game_config, state_json, origin, stack_json)?;
    Ok(legal_strategic_bombing_destinations(&live, &game_config.ruleset().board, origin, &stack).into_iter().map(|id| id.get()).collect())
}

/// Shortest SBR Travel path including `origin`, or `None` if unreachable / invalid dest.
pub fn shortest_strategic_bombing_path_json(
    game_config: &EngineGameConfig,
    state_json: &str,
    origin: u16,
    destination: u16,
    stack_json: &str,
) -> Result<Option<Vec<u16>>, QueryError> {
    let (live, origin, stack) = decode_sbr_search_inputs(game_config, state_json, origin, stack_json)?;
    let _ = TerritoryDef::from_wire(&game_config.catalogs, &(TerritoryId::new(destination)))?;
    Ok(
        shortest_strategic_bombing_path(&live, &game_config.ruleset().board, origin, TerritoryId::new(destination), &stack)
            .map(|path| path.into_iter().map(|id| id.get()).collect()),
    )
}

fn decode_load_search_inputs<'a>(
    game_config: &'a EngineGameConfig,
    state_json: &str,
    at: u16,
    stack_json: &str,
    phase_json: &str,
) -> Result<(crate::domain::state::GameState<'a>, TerritoryId, UnitStack<'a>, TurnPhase), QueryError> {
    decode_travel_search_inputs(game_config, state_json, at, stack_json, phase_json)
}

/// Legal load lands adjacent to `at` for a carrier `stack` in `phase`.
pub fn legal_load_destinations_json(
    game_config: &EngineGameConfig,
    state_json: &str,
    at: u16,
    stack_json: &str,
    phase_json: &str,
) -> Result<Vec<u16>, QueryError> {
    let (live, at, stack, phase) = decode_load_search_inputs(game_config, state_json, at, stack_json, phase_json)?;
    Ok(legal_load_destinations(&live, &game_config.ruleset().board, at, &stack, phase).into_iter().map(|id| id.get()).collect())
}

/// Legal unload lands adjacent to `at` for a carrier `stack` in `phase`.
pub fn legal_unload_destinations_json(
    game_config: &EngineGameConfig,
    state_json: &str,
    at: u16,
    stack_json: &str,
    phase_json: &str,
) -> Result<Vec<u16>, QueryError> {
    let (live, at, stack, phase) = decode_load_search_inputs(game_config, state_json, at, stack_json, phase_json)?;
    Ok(legal_unload_destinations(&live, &game_config.ruleset().board, at, &stack, phase).into_iter().map(|id| id.get()).collect())
}

/// Max loadable land stacks from `land` onto carrier at `at` (counts are solo maxima).
pub fn legal_load_cargo_json(
    game_config: &EngineGameConfig,
    state_json: &str,
    at: u16,
    land: u16,
    stack_json: &str,
    phase_json: &str,
) -> Result<Vec<openapi_gen::UnitStack>, QueryError> {
    let (live, at, stack, phase) = decode_load_search_inputs(game_config, state_json, at, stack_json, phase_json)?;
    let _ = TerritoryDef::from_wire(&game_config.catalogs, &(TerritoryId::new(land)))?;
    let cargo = legal_load_cargo(&live, &game_config.ruleset().board, at, TerritoryId::new(land), &stack, phase);
    Ok(cargo.iter().map(|s| UnitStack::to_wire(&game_config.catalogs, s)).collect())
}

/// Whether `carrier` plus wire `additions` still match the cargo profile.
pub fn carrier_can_accept_cargoes_json(game_config: &EngineGameConfig, carrier_json: &str, additions_json: &str) -> Result<bool, QueryError> {
    let wire_carrier: openapi_gen::UnitStack = serde_json::from_str(carrier_json)?;
    let carrier = UnitStack::from_wire(&game_config.catalogs, &wire_carrier)?;
    let wire_additions: Vec<openapi_gen::UnitStack> = serde_json::from_str(additions_json)?;
    let mut additions = Vec::with_capacity(wire_additions.len());
    for wire in &wire_additions {
        additions.push(UnitStack::from_wire(&game_config.catalogs, wire)?);
    }
    Ok(carrier_can_accept_cargoes(&carrier, &additions))
}

#[cfg(test)]
mod load_query_tests {
    use super::*;
    use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_carrier, wire_stack_new};
    use crate::domain::catalog::ids::test::RED;
    use crate::domain::ruleset::test::transport_config;
    use crate::domain::state::GameState;

    #[test]
    fn load_destinations_and_cargo_for_empty_transport() {
        let game_config = transport_config();
        let mut state = GameState::from_game_config(&game_config.catalogs, &game_config.ruleset());
        state.phase = TurnPhase::NoncombatMove;
        let state_json = serde_json::to_string(&crate::domain::api::convert::game_state_to_openapi(&game_config.catalogs, &state).unwrap()).unwrap();
        let carrier = wire_stack_carrier(RED, 1u16, Vec::new());
        let carrier_json = serde_json::to_string(&carrier).unwrap();
        let phase = serde_json::to_string(&openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::NoncombatMove)).unwrap();

        let loads = legal_load_destinations_json(&game_config, &state_json, 1, &carrier_json, &phase).unwrap();
        assert_eq!(loads, vec![0]);

        let unloads = legal_unload_destinations_json(&game_config, &state_json, 1, &carrier_json, &phase).unwrap();
        assert!(unloads.is_empty());

        let cargo = legal_load_cargo_json(&game_config, &state_json, 1, 0, &carrier_json, &phase).unwrap();
        assert_eq!(cargo.len(), 1);
        assert_eq!(cargo[0].unit, 0);
        assert_eq!(cargo[0].count, 1);
    }

    #[test]
    fn unload_destinations_when_cargo_aboard() {
        let game_config = transport_config();
        let mut state = GameState::from_game_config(&game_config.catalogs, &game_config.ruleset());
        state.phase = TurnPhase::NoncombatMove;
        let carrier = wire_stack_carrier(RED, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1)));
        let state_json = serde_json::to_string(&crate::domain::api::convert::game_state_to_openapi(&game_config.catalogs, &state).unwrap()).unwrap();
        let carrier_json = serde_json::to_string(&carrier).unwrap();
        let phase = serde_json::to_string(&openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::NoncombatMove)).unwrap();

        let unloads = legal_unload_destinations_json(&game_config, &state_json, 1, &carrier_json, &phase).unwrap();
        assert_eq!(unloads, vec![0, 2]);

        assert!(carrier_can_accept_cargoes_json(&game_config, &carrier_json, "[]").unwrap());
        let extra = serde_json::to_string(&unit_stacks_single(wire_stack_new(RED, 0u16, 2))).unwrap();
        assert!(!carrier_can_accept_cargoes_json(&game_config, &carrier_json, &extra).unwrap());
    }
}

#[cfg(test)]
mod combat_roll_query_tests {
    use super::*;
    use crate::domain::active_battle::ActiveBattle;
    use crate::domain::api::convert::game_state_to_openapi;
    use crate::domain::api::game_config::EngineGameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::catalogs::test::{UNIT_ARTILLERY, UNIT_DESTROYER, UNIT_INFANTRY, UNIT_SUBMARINE, alliances_axis_allies, powers_red_blue};
    use crate::domain::catalog::ids::test::{BLUE, HOME_A, RED};
    use crate::domain::catalog::{PowerId, TerritoryDef, UnitDef, UnitId};
    use crate::domain::combat::BattleKind;
    use crate::domain::state::GameState;

    fn support_config() -> EngineGameConfig {
        EngineGameConfig::from_parts(
            "query-support",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_INFANTRY.unit.clone(), UNIT_ARTILLERY.unit.clone()],
            vec![Territory::land(2, BLUE)],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("query-support")
    }

    fn asw_config() -> EngineGameConfig {
        EngineGameConfig::from_parts(
            "query-asw",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_DESTROYER.unit.clone(), UNIT_SUBMARINE.unit.clone()],
            vec![Territory::sea()],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("query-asw")
    }

    #[test]
    fn combat_roll_preview_json_includes_support_segments() {
        let game_config = support_config();
        let catalogs = &game_config.catalogs;
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(catalogs, &ruleset);
        let land = TerritoryDef::expect_from_wire(catalogs, &(TerritoryId::new(HOME_A)));
        let red = PowerDef::expect_from_wire(catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(catalogs, &(UnitId::new(0)));
        let artillery = UnitDef::expect_from_wire(catalogs, &(UnitId::new(1)));
        state.board.add_stack(land, UnitStack::new(red, infantry, 3)).unwrap();
        state.board.add_stack(land, UnitStack::new(red, artillery, 1)).unwrap();
        state.board.add_stack(land, UnitStack::new(blue, infantry, 1)).unwrap();
        state.phase = TurnPhase::CombatDefenderCasualties;
        state.active_battle = Some(ActiveBattle::new(land, BattleKind::Regular, blue, None));
        let state_json = serde_json::to_string(&game_state_to_openapi(catalogs, &state).unwrap()).unwrap();

        let preview = combat_roll_preview_json(&game_config, &state_json).unwrap();
        let inf = preview.groups.iter().find(|group| group.stack.unit == 0 && group.side == openapi_gen::BattleSide::Attacker).unwrap();
        assert_eq!(inf.segments[0].count, 1);
        assert_eq!(inf.segments[0].bonus, 1);
        assert_eq!(inf.segments[0].threshold, 2);
        assert_eq!(inf.segments[1].count, 2);
        assert_eq!(inf.segments[1].threshold, 1);
        assert!(!preview.dice_slots.is_empty());
    }

    #[test]
    fn ability_queries_use_active_battle_stacks() {
        let game_config = asw_config();
        let catalogs = &game_config.catalogs;
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(catalogs, &ruleset);
        let sea = TerritoryDef::expect_from_wire(catalogs, &(TerritoryId::new(0)));
        let red = PowerDef::expect_from_wire(catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(catalogs, &(UnitId::new(0)));
        let sub = UnitDef::expect_from_wire(catalogs, &(UnitId::new(1)));
        state.board.add_stack(sea, UnitStack::new(red, destroyer, 1)).unwrap();
        state.board.add_stack(sea, UnitStack::new(blue, sub, 1)).unwrap();
        state.phase = TurnPhase::CombatDefenderCasualties;
        state.active_battle = Some(ActiveBattle::new(sea, BattleKind::Regular, blue, None));
        let state_json = serde_json::to_string(&game_state_to_openapi(catalogs, &state).unwrap()).unwrap();
        let sub_json = serde_json::to_string(&UnitStack::to_wire(catalogs, &UnitStack::new(blue, sub, 1))).unwrap();

        assert!(!ability_is_active_json(&game_config, &state_json, &sub_json, "\"FirstStrike\"").unwrap());
        assert!(enemy_has_ability_json(&game_config, &state_json, "\"Defender\"", "\"AntiSubmarine\"").unwrap());
    }
}

#[cfg(test)]
mod bombard_selection_query_tests {
    use super::*;
    use crate::domain::active_battle::ActiveBattle;
    use crate::domain::api::convert::game_state_to_openapi;
    use crate::domain::api::game_config::EngineGameConfig;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitAbility, UnitDomain};
    use crate::domain::catalog::catalogs::test::{UNIT_INFANTRY, alliances_axis_allies, powers_red_blue};
    use crate::domain::catalog::ids::test::{BLUE, RED};
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, UnitDef, UnitId};
    use crate::domain::combat::BattleKind;
    use crate::domain::stack::BoardLayer;
    use crate::domain::state::GameState;
    use crate::domain::turn_history::TurnHistory;

    const CHANNEL: u16 = 0;
    const BEACH: u16 = 1;
    const BATTLESHIP: u16 = 1;
    const CRUISER: u16 = 2;

    fn bombard_query_config() -> EngineGameConfig {
        EngineGameConfig::from_parts(
            "bombard-query",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![
                UNIT_INFANTRY.unit.clone(),
                Unit::new(UnitDomain::Sea, CombatStats::new(4, 4, 2, 20), HitConstraint::Any, [UnitAbility::bombard(4)]),
                Unit::new(UnitDomain::Sea, CombatStats::new(3, 3, 2, 12), HitConstraint::Any, [UnitAbility::bombard(3)]),
            ],
            vec![Territory::sea(), Territory::land(1, BLUE)],
            vec![],
            vec![(CHANNEL, BEACH)],
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("bombard-query ruleset")
    }

    #[test]
    fn bombard_selection_json_empty_outside_phase() {
        let game_config = bombard_query_config();
        let catalogs = &game_config.catalogs;
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(catalogs, &ruleset);
        let state_json = serde_json::to_string(&game_state_to_openapi(catalogs, &state).unwrap()).unwrap();
        let query = bombard_selection_json(&game_config, &state_json).unwrap();
        assert!(query.seas.is_empty());
    }

    #[test]
    fn bombard_selection_json_lists_cap_min_and_eligible() {
        let game_config = bombard_query_config();
        let catalogs = &game_config.catalogs;
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(catalogs, &ruleset);
        let channel = TerritoryDef::expect_from_wire(catalogs, &(TerritoryId::new(CHANNEL)));
        let beach = TerritoryDef::expect_from_wire(catalogs, &(TerritoryId::new(BEACH)));
        let red = PowerDef::expect_from_wire(catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(catalogs, &(UnitId::new(0)));
        let bb = UnitDef::expect_from_wire(catalogs, &(UnitId::new(BATTLESHIP)));
        let ca = UnitDef::expect_from_wire(catalogs, &(UnitId::new(CRUISER)));
        state.board.layer_mut(BoardLayer::Default).merge(beach, UnitStack::new(red, infantry, 2).with_moved(false)).unwrap();
        state.board.layer_mut(BoardLayer::Default).merge(beach, UnitStack::new(blue, infantry, 1).with_moved(false)).unwrap();
        state.board.layer_mut(BoardLayer::Default).merge(channel, UnitStack::new(red, bb, 1).with_moved(true)).unwrap();
        state.board.layer_mut(BoardLayer::Default).merge(channel, UnitStack::new(red, ca, 1).with_moved(false)).unwrap();
        state.turn_history = TurnHistory::from_parts(
            state.control.clone(),
            state.turn_history.sea_friendly_at_turn_start().clone(),
            vec![(TerritoryId::new(CHANNEL), TerritoryId::new(BEACH), 2)],
            Default::default(),
            Default::default(),
            Default::default(),
        );
        state.phase = TurnPhase::CombatSelectBombardment;
        state.active_battle = Some(ActiveBattle::new(beach, BattleKind::Amphibious, blue, None));
        let state_json = serde_json::to_string(&game_state_to_openapi(catalogs, &state).unwrap()).unwrap();

        let query = bombard_selection_json(&game_config, &state_json).unwrap();
        assert_eq!(query.land, BEACH);
        assert_eq!(query.seas.len(), 1);
        let sea = &query.seas[0];
        assert_eq!(sea.sea, CHANNEL);
        assert_eq!(sea.unload_cap, 2);
        assert_eq!(sea.min_arrived, 1);
        assert_eq!(sea.eligible.len(), 2);
        assert!(sea.eligible.iter().any(|stack| stack.unit == BATTLESHIP && stack.moved == Some(true) && stack.count == 1));
        assert!(sea.eligible.iter().any(|stack| stack.unit == CRUISER && stack.moved != Some(true) && stack.count == 1));
    }
}

#[cfg(test)]
mod aa_1942_mobilization_query_tests {
    use super::*;
    use crate::domain::api::convert::game_state_to_openapi;
    use crate::domain::api::game_config::EngineGameConfig;
    use crate::domain::purchases::StructureRepairs;
    use crate::domain::state::GameState;
    use crate::domain::structure::{purchase_deploy_caps, site_can_mobilize_sea};

    #[test]
    fn japan_factory_has_sea_deploy_capacity() {
        let game_config = EngineGameConfig::from_json_with_strings(
            include_str!("../../config/components/1942/base.json"),
            include_str!("../../config/strings/aa_1942.en.json"),
        )
        .expect("load aa_1942");
        let ruleset = game_config.ruleset();
        let japan = game_config.catalogs.iter_territories().find(|t| game_config.strings.territory_name(t.id) == "Japan").expect("Japan");
        let seas: Vec<_> = ruleset
            .board
            .neighbors(japan.id)
            .iter()
            .filter(|n| n.kind == crate::domain::api::openapi_gen::TerritoryKind::Sea)
            .map(|n| game_config.strings.territory_name(n.id))
            .collect();
        assert!(!seas.is_empty(), "Japan should border sea zones, neighbors={seas:?}");
        assert!(site_can_mobilize_sea(&ruleset.board, japan), "Japan IC must be coastal");

        let mut state = GameState::from_game_config(&game_config.catalogs, &ruleset);
        for (territory, _) in state.structures.iter() {
            let coastal = site_can_mobilize_sea(&ruleset.board, *territory);
            if game_config.strings.territory_name(territory.id) == "Russia" {
                assert!(!coastal, "Russia IC is landlocked");
            } else {
                assert!(coastal, "{} IC must be coastal", game_config.strings.territory_name(territory.id));
            }
        }

        state.current_power = game_config.catalogs.iter_powers().find(|p| game_config.strings.power_name(p.id) == "Japan").expect("Japan power");
        let (total, sea) = purchase_deploy_caps(&state, &ruleset.board, &StructureRepairs::new());
        assert!(total > 0, "Japan total deploy cap");
        assert!(sea > 0, "Japan sea deploy cap should be Japan's IPC ({sea} sea / {total} total)");

        let state_json = serde_json::to_string(&game_state_to_openapi(&game_config.catalogs, &state).unwrap()).unwrap();
        let sites = mobilization_sites_json(&game_config, &state_json).unwrap();
        let japan_site = sites.iter().find(|s| s.territory == japan.id.get()).expect("Japan mobilization site");
        let encoded = serde_json::to_string(japan_site).unwrap();
        assert!(japan_site.can_mobilize_sea, "engine MobilizationSite.can_mobilize_sea; json={encoded}");
        assert!(
            encoded.contains("can_mobilize_sea"),
            "wire JSON must keep snake_case can_mobilize_sea, got {encoded}"
        );
    }
}

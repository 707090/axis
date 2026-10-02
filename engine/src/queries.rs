//! Client-facing query helpers over OpenAPI JSON (used by the WASM ABI).

use crate::action::movement::load::{carrier_can_accept_cargoes, legal_load_cargo, legal_load_destinations, legal_unload_destinations};
use crate::action::movement::{
    GradedDestinationError, GradedDestinations, grade_unit_move, graded_load_destinations, graded_travel_destinations, graded_unload_destinations,
    legal_strategic_bombing_destinations, legal_travel_destinations, shortest_travel_path,
};
use crate::domain::api::convert::{
    ConvertError, game_state_from_openapi, movement_error_to_openapi, next_phase_error_from_openapi, turn_phase_from_openapi,
    unit_move_from_openapi_for_search, unit_moves_from_openapi,
};
use crate::domain::api::game_config::GameConfigLoadError;
use crate::domain::api::openapi_gen;
use crate::domain::api::openapi_gen::GameConfig;
use crate::domain::catalog::{CatalogResolved, Catalogs, PowerDef, PowerId, TerritoryDef, TerritoryId};
use crate::domain::combat::BattleKind;
use crate::domain::phase::TurnPhase;
use crate::domain::ruleset::ValidateError;
use crate::domain::stack::{ActiveAbilityPred, BattleSide, UnitMove, UnitMoves, UnitPred, UnitStack, enemy_has_suppressor};
use std::collections::BTreeSet;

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

impl From<Vec<ValidateError>> for QueryError {
    fn from(errors: Vec<ValidateError>) -> Self {
        Self::Ruleset(GameConfigLoadError::Invalid(errors))
    }
}

fn battle_kind_to_openapi(kind: BattleKind) -> openapi_gen::BattleKind {
    match kind {
        BattleKind::Amphibious => openapi_gen::BattleKind::Amphibious,
        BattleKind::StrategicBombing => openapi_gen::BattleKind::StrategicBombing,
        BattleKind::Regular => openapi_gen::BattleKind::Regular,
    }
}

/// Load catalogs + board from a GameConfig JSON document.
pub fn load_game_config_json(ruleset_json: &str) -> Result<GameConfig, QueryError> {
    Ok(GameConfig::from_json(ruleset_json)?)
}

/// Format a wire `NextPhaseError` JSON value using the loaded game config's strings pack.
pub fn format_next_phase_error_json(game_config: &GameConfig, error_json: &str, locale: &str) -> Result<String, QueryError> {
    let wire: openapi_gen::NextPhaseError = serde_json::from_str(error_json)?;
    let err = next_phase_error_from_openapi(wire);
    let Some(strings) = game_config.strings.as_ref() else {
        return Ok(err.to_string());
    };
    Ok(err.format_with_strings(strings, locale))
}

fn decode_live_state<'a>(catalogs: &Catalogs<'a>, state_json: &str) -> Result<crate::domain::state::GameState<'a>, QueryError> {
    let wire: openapi_gen::GameState = serde_json::from_str(state_json)?;
    Ok(game_state_from_openapi(&catalogs, &wire)?)
}

fn pending_battle_to_openapi(battle: crate::domain::PendingBattle) -> openapi_gen::PendingBattle {
    openapi_gen::PendingBattle {
        territory: battle.territory.get(),
        kind: battle_kind_to_openapi(battle.kind),
        trivial: battle.trivial,
    }
}

/// Reconstruct live state from wire JSON and return OpenAPI `PendingBattle` values.
pub fn pending_battles_json(game_config: &openapi_gen::GameConfig, state_json: &str) -> Result<Vec<openapi_gen::PendingBattle>, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    Ok(live.pending_battles(&game_config.ruleset().board).into_iter().map(pending_battle_to_openapi).collect())
}

/// Pending battles that may be resolved now (battle-order filtered).
pub fn resolvable_battles_json(game_config: &openapi_gen::GameConfig, state_json: &str) -> Result<Vec<openapi_gen::PendingBattle>, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    Ok(live.resolvable_battles(&game_config.ruleset().board).into_iter().map(pending_battle_to_openapi).collect())
}

/// Reconstruct live state from wire JSON and return OpenAPI `MobilizationSite` values.
pub fn mobilization_sites_json(game_config: &openapi_gen::GameConfig, state_json: &str) -> Result<Vec<openapi_gen::MobilizationSite>, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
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
    game_config: &openapi_gen::GameConfig,
    state_json: &str,
    territory: u16,
    power: u16,
    predicate: impl FnOnce(&crate::domain::state::GameState<'_>, crate::domain::catalog::TerritoryDef<'_>, crate::domain::catalog::PowerDef<'_>) -> bool,
) -> Result<bool, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    let territory = TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(territory)))?;
    let power = PowerDef::from_wire(&catalogs, &(PowerId::new(power)))?;
    Ok(predicate(&live, territory, power))
}

/// Whether `territory` is hostile to `power` in the reconstructed wire state.
pub fn is_territory_hostile_json(game_config: &openapi_gen::GameConfig, state_json: &str, territory: u16, power: u16) -> Result<bool, QueryError> {
    territory_relation(game_config, state_json, territory, power, |state, territory, power| {
        state.is_territory_hostile(territory, power)
    })
}

/// Whether `territory` is friendly to `power` in the reconstructed wire state.
pub fn is_territory_friendly_json(game_config: &openapi_gen::GameConfig, state_json: &str, territory: u16, power: u16) -> Result<bool, QueryError> {
    territory_relation(game_config, state_json, territory, power, |state, territory, power| {
        state.is_territory_friendly(territory, power)
    })
}

/// Whether `territory` is attackable by `power` in the reconstructed wire state.
pub fn is_territory_attackable_json(game_config: &openapi_gen::GameConfig, state_json: &str, territory: u16, power: u16) -> Result<bool, QueryError> {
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

#[cfg(any(feature = "wasm", test))]
#[derive(serde::Serialize)]
pub(crate) struct CombatRollSegmentWire {
    count: u16,
    bonus: u16,
    threshold: u16,
}

#[cfg(any(feature = "wasm", test))]
#[derive(serde::Serialize)]
pub(crate) struct CombatRollGroupWire {
    stack: openapi_gen::UnitStack,
    side: openapi_gen::BattleSide,
    segments: Vec<CombatRollSegmentWire>,
    active_abilities: Vec<openapi_gen::UnitAbilityTag>,
}

#[cfg(any(feature = "wasm", test))]
#[derive(serde::Serialize)]
pub(crate) struct CombatDiceSlotWire {
    side: openapi_gen::BattleSide,
    power: u16,
    unit: Option<u16>,
    threshold: u16,
}

#[cfg(any(feature = "wasm", test))]
#[derive(serde::Serialize)]
pub(crate) struct CombatRollPreviewWire {
    groups: Vec<CombatRollGroupWire>,
    bombard: Vec<CombatRollGroupWire>,
    dice_slots: Vec<CombatDiceSlotWire>,
    facility_aa: bool,
}

#[cfg(any(feature = "wasm", test))]
fn roll_group_to_wire(catalogs: &crate::domain::catalog::Catalogs, group: crate::domain::combat::CombatRollGroup<'_>) -> CombatRollGroupWire {
    CombatRollGroupWire {
        stack: UnitStack::to_wire(&catalogs, &group.stack),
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
#[cfg(any(feature = "wasm", test))]
pub(crate) fn combat_roll_preview_json(game_config: &openapi_gen::GameConfig, state_json: &str) -> Result<CombatRollPreviewWire, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    let preview = crate::domain::combat::combat_roll_preview(&live, &game_config.ruleset().board);
    Ok(CombatRollPreviewWire {
        groups: preview.groups.into_iter().map(|group| roll_group_to_wire(&catalogs, group)).collect(),
        bombard: preview.bombard.into_iter().map(|group| roll_group_to_wire(&catalogs, group)).collect(),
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
pub fn ability_is_active_json(game_config: &openapi_gen::GameConfig, state_json: &str, stack_json: &str, ability_json: &str) -> Result<bool, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let _ = game_config;
    let live = decode_live_state(&catalogs, state_json)?;
    let stacks = live.active_battle_stacks_owned().unwrap_or_default();
    let wire: openapi_gen::UnitStack = serde_json::from_str(stack_json)?;
    let stack = UnitStack::from_wire(&catalogs, &wire)?;
    let ability: openapi_gen::UnitAbilityTag = serde_json::from_str(ability_json)?;
    Ok(ActiveAbilityPred::new(&stacks, live.current_power(), ability).matches(&stack))
}

/// Whether the enemy of `holder_side` has `ability` among the active battle's stacks.
pub fn enemy_has_ability_json(game_config: &openapi_gen::GameConfig, state_json: &str, holder_side_json: &str, ability_json: &str) -> Result<bool, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let _ = game_config;
    let live = decode_live_state(&catalogs, state_json)?;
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
pub fn casualty_selection_json(game_config: &openapi_gen::GameConfig, state_json: &str) -> Result<openapi_gen::CasualtySelection, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let _ = game_config;
    use crate::action::combat::casualties::{eligible_casualty_stacks, required_casualty_selection};
    use crate::domain::api::convert::{combat_hits_to_openapi, layered_unit_stacks_to_openapi};

    let live = decode_live_state(&catalogs, state_json)?;
    let required = live.active_battle.as_ref().and_then(|battle| required_casualty_selection(live.phase, battle)).map(|selection| {
        openapi_gen::RequiredCasualtySelection {
            side: battle_side_to_openapi(selection.side),
            hits: combat_hits_to_openapi(&selection.hits),
            total: selection.hits.total(),
        }
    });
    let eligible = layered_unit_stacks_to_openapi(&catalogs, &eligible_casualty_stacks(&live));
    Ok(openapi_gen::CasualtySelection { required, eligible })
}

/// Legal retreat options for the current attacker combat decision (`null` = air-only in place).
pub fn legal_retreat_destinations_json(game_config: &openapi_gen::GameConfig, state_json: &str) -> Result<Vec<Option<u16>>, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    Ok(crate::action::legal_retreat_destinations(&live, &game_config.ruleset().board).into_iter().map(|id| id.map(|t| t.get())).collect())
}

/// Eligible submersible stacks for the current attacker/defender submerge phase.
pub fn submerge_selection_json(game_config: &openapi_gen::GameConfig, state_json: &str) -> Result<openapi_gen::LayeredUnitStacks, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let _ = game_config;
    use crate::domain::api::convert::layered_unit_stacks_to_openapi;
    use crate::domain::eligible_submerge_stacks;

    let live = decode_live_state(&catalogs, state_json)?;
    Ok(layered_unit_stacks_to_openapi(&catalogs, &eligible_submerge_stacks(&live)))
}

#[cfg(any(feature = "wasm", test))]
#[derive(serde::Serialize)]
pub(crate) struct BombardSeaOptionWire {
    sea: u16,
    unload_cap: u16,
    min_arrived: u16,
    eligible: Vec<openapi_gen::UnitStack>,
}

#[cfg(any(feature = "wasm", test))]
#[derive(serde::Serialize)]
pub(crate) struct BombardSelectionQueryWire {
    land: u16,
    seas: Vec<BombardSeaOptionWire>,
}

/// Per-sea eligible shore-bombardment firers, unload caps, and min-arrived for the active land battle.
///
/// Empty `seas` outside `CombatSelectBombardment` (or when no amphibious land battle is open).
#[cfg(any(feature = "wasm", test))]
pub(crate) fn bombard_selection_json(game_config: &openapi_gen::GameConfig, state_json: &str) -> Result<BombardSelectionQueryWire, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    use crate::action::combat::bombard::bombard_selection_options;

    let live = decode_live_state(&catalogs, state_json)?;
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
                eligible: option.eligible.into_iter().map(|stack| UnitStack::to_wire(&catalogs, stack)).collect(),
            })
            .collect(),
    })
}

fn escorts_allowed(game_config: &openapi_gen::GameConfig) -> bool {
    game_config.optional_rules.as_ref().and_then(|r| r.sbr_escorts_interceptors).unwrap_or(false)
}

/// PowerId of the seat entitled to submit the next action.
pub fn acting_power_json(game_config: &openapi_gen::GameConfig, state_json: &str) -> Result<u16, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    Ok(live.acting_power(escorts_allowed(game_config)).id.get())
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
    game_config: &'a openapi_gen::GameConfig,
    state_json: &str,
    origin: u16,
    stack_json: &str,
    phase_json: &str,
) -> Result<(crate::domain::state::GameState<'a>, TerritoryId, crate::domain::stack::UnitStack<'a>, TurnPhase), QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    let _ = TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(origin)))?;
    let wire_stack: openapi_gen::UnitStack = serde_json::from_str(stack_json)?;
    let stack = UnitStack::from_wire(&catalogs, &wire_stack)?;
    let phase = decode_move_phase(phase_json)?;
    Ok((live, TerritoryId::new(origin), stack, phase))
}

fn decode_other_moves<'a>(game_config: &'a openapi_gen::GameConfig, other_moves_json: &str) -> Result<crate::domain::stack::UnitMoves<'a>, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let wire: Vec<openapi_gen::UnitMove> = serde_json::from_str(other_moves_json)?;
    Ok(unit_moves_from_openapi(&catalogs, &wire)?)
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct GradedDestinationErrorWire {
    pub path: Vec<openapi_gen::MoveAction>,
    pub error: openapi_gen::MovementError,
    pub message: String,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct GradedDestinationsWire {
    pub legal: Vec<Vec<openapi_gen::MoveAction>>,
    pub needs_continuation: Vec<GradedDestinationErrorWire>,
    pub needs_companion: Vec<GradedDestinationErrorWire>,
}

fn format_movement_error(game_config: &openapi_gen::GameConfig, err: &crate::action::MovementError) -> String {
    // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
    match game_config.strings.as_ref().and_then(|packs| packs.locale("en")) {
        Some(strings) => err.format_with_strings(strings),
        None => err.to_string(),
    }
}

fn move_action_to_wire(step: &crate::domain::stack::MoveAction<'_>) -> openapi_gen::MoveAction {
    match step {
        crate::domain::stack::MoveAction::Travel(territory) => {
            openapi_gen::MoveAction::MoveActionTravel(openapi_gen::MoveActionTravel { territory: territory.id.get() })
        }
        crate::domain::stack::MoveAction::Unload(territory) => {
            openapi_gen::MoveAction::MoveActionUnload(openapi_gen::MoveActionUnload { territory: territory.id.get() })
        }
        crate::domain::stack::MoveAction::Load { territory, .. } => {
            // Graded load currently returns empty suffixes; Load wire is unused.
            openapi_gen::MoveAction::MoveActionLoad(openapi_gen::MoveActionLoad {
                territory: territory.id.get(),
                cargo: Box::new(openapi_gen::UnitStack {
                    power: 0,
                    unit: 0,
                    count: 0,
                    moved: None,
                    abilities: Box::new(openapi_gen::AbilityState {
                        cargo: None,
                        fuel: None,
                        sustain_damage: None,
                        bombarded: None,
                    }),
                }),
            })
        }
    }
}

fn graded_to_wire(game_config: &openapi_gen::GameConfig, graded: GradedDestinations<'_>) -> GradedDestinationsWire {
    let map_path = |path: Vec<crate::domain::stack::MoveAction<'_>>| path.iter().map(move_action_to_wire).collect::<Vec<_>>();
    let map_err = |entry: GradedDestinationError<'_>| GradedDestinationErrorWire {
        path: map_path(entry.path),
        message: format_movement_error(game_config, &entry.error),
        error: movement_error_to_openapi(entry.error),
    };
    GradedDestinationsWire {
        legal: graded.legal.into_iter().map(map_path).collect(),
        needs_continuation: graded.needs_continuation.into_iter().map(map_err).collect(),
        needs_companion: graded.needs_companion.into_iter().map(map_err).collect(),
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
struct DraftOrdersWire {
    #[serde(default)]
    moves: Vec<openapi_gen::UnitMove>,
    #[serde(default)]
    disengaged_territories: Vec<u16>,
}

fn decode_draft_orders<'a>(
    game_config: &'a openapi_gen::GameConfig,
    draft_orders_json: &str,
) -> Result<(UnitMoves<'a>, BTreeSet<TerritoryDef<'a>>), QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let wire: DraftOrdersWire = serde_json::from_str(draft_orders_json)?;
    let moves = unit_moves_from_openapi(&catalogs, &wire.moves)?;
    let mut disengaged = BTreeSet::new();
    for id in wire.disengaged_territories {
        disengaged.insert(TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(id)))?);
    }
    Ok((moves, disengaged))
}

fn decode_search_seed<'a>(game_config: &'a openapi_gen::GameConfig, unit_move_json: &str) -> Result<UnitMove<'a>, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let wire: openapi_gen::UnitMove = serde_json::from_str(unit_move_json)?;
    Ok(unit_move_from_openapi_for_search(&catalogs, &wire)?)
}

/// Graded travel destinations extending `unit_move_json` (empty path allowed as tip-at-origin seed).
///
/// `draft_orders_json` is `{ "moves": UnitMove[], "disengaged_territories": number[] }` (siblings only).
pub fn graded_travel_destinations_json(
    game_config: &openapi_gen::GameConfig,
    state_json: &str,
    unit_move_json: &str,
    phase_json: &str,
    draft_orders_json: &str,
) -> Result<GradedDestinationsWire, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    let seed = decode_search_seed(game_config, unit_move_json)?;
    let phase = decode_move_phase(phase_json)?;
    let (siblings, disengaged) = decode_draft_orders(game_config, draft_orders_json)?;
    let graded = graded_travel_destinations(
        &live,
        &game_config.ruleset().board,
        &seed,
        phase,
        &siblings,
        &disengaged,
        escorts_allowed(game_config),
    );
    Ok(graded_to_wire(game_config, graded))
}

/// Graded unload destinations from the carrier tip of `unit_move_json`.
pub fn graded_unload_destinations_json(
    game_config: &openapi_gen::GameConfig,
    state_json: &str,
    unit_move_json: &str,
    phase_json: &str,
    draft_orders_json: &str,
) -> Result<GradedDestinationsWire, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    let seed = decode_search_seed(game_config, unit_move_json)?;
    let phase = decode_move_phase(phase_json)?;
    let (siblings, disengaged) = decode_draft_orders(game_config, draft_orders_json)?;
    let graded = graded_unload_destinations(
        &live,
        &game_config.ruleset().board,
        &seed,
        phase,
        &siblings,
        &disengaged,
        escorts_allowed(game_config),
    );
    Ok(graded_to_wire(game_config, graded))
}

/// Graded load destinations from the carrier tip of `unit_move_json`.
pub fn graded_load_destinations_json(
    game_config: &openapi_gen::GameConfig,
    state_json: &str,
    unit_move_json: &str,
    phase_json: &str,
    draft_orders_json: &str,
) -> Result<GradedDestinationsWire, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    let seed = decode_search_seed(game_config, unit_move_json)?;
    let phase = decode_move_phase(phase_json)?;
    let (siblings, disengaged) = decode_draft_orders(game_config, draft_orders_json)?;
    let graded = graded_load_destinations(
        &live,
        &game_config.ruleset().board,
        &seed,
        phase,
        &siblings,
        &disengaged,
        escorts_allowed(game_config),
    );
    Ok(graded_to_wire(game_config, graded))
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct GradeUnitMoveWire {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<openapi_gen::MovementError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grade: Option<&'static str>,
}

/// Re-grade one draft `UnitMove` against siblings (`ok: true` when submit-safe given the draft).
pub fn grade_unit_move_json(
    game_config: &openapi_gen::GameConfig,
    state_json: &str,
    unit_move_json: &str,
    phase_json: &str,
    draft_orders_json: &str,
) -> Result<GradeUnitMoveWire, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    let seed = decode_search_seed(game_config, unit_move_json)?;
    let phase = decode_move_phase(phase_json)?;
    let (siblings, disengaged) = decode_draft_orders(game_config, draft_orders_json)?;
    match grade_unit_move(
        &live,
        &game_config.ruleset().board,
        &seed,
        phase,
        &siblings,
        &disengaged,
        escorts_allowed(game_config),
    ) {
        Ok(()) => Ok(GradeUnitMoveWire {
            ok: true,
            error: None,
            message: None,
            grade: None,
        }),
        Err(error) => {
            let grade = match error.error_grade() {
                crate::action::ErrorGrade::NeedsContinuation => "needs_continuation",
                crate::action::ErrorGrade::NeedsCompanion => "needs_companion",
                crate::action::ErrorGrade::Invalid => "invalid",
            };
            Ok(GradeUnitMoveWire {
                ok: false,
                message: Some(format_movement_error(game_config, &error)),
                error: Some(movement_error_to_openapi(error)),
                grade: Some(grade),
            })
        }
    }
}

/// Travel-only legal destinations for `origin` + wire `UnitStack` in `phase`.
///
/// Prefer [`graded_travel_destinations_json`]. Kept for engine unit tests until callers migrate.
pub fn legal_travel_destinations_json(
    game_config: &openapi_gen::GameConfig,
    state_json: &str,
    origin: u16,
    stack_json: &str,
    phase_json: &str,
    other_moves_json: &str,
) -> Result<Vec<u16>, QueryError> {
    let (live, origin, stack, phase) = decode_travel_search_inputs(game_config, state_json, origin, stack_json, phase_json)?;
    let other_moves = decode_other_moves(game_config, other_moves_json)?;
    Ok(legal_travel_destinations(&live, &game_config.ruleset().board, origin, &stack, phase, &other_moves).into_iter().map(|id| id.get()).collect())
}

/// Shortest Travel-only path including `origin`, or `None` if unreachable / invalid dest.
///
/// Topology-generic (not assault/SBR destination gated). `phase_json` is an OpenAPI `TurnPhase`
/// JSON string. `other_moves_json` is an OpenAPI `UnitMove[]` for air landing. Client Travel hops
/// are `path[1..]`.
pub fn shortest_travel_path_json(
    game_config: &openapi_gen::GameConfig,
    state_json: &str,
    origin: u16,
    destination: u16,
    stack_json: &str,
    phase_json: &str,
    other_moves_json: &str,
) -> Result<Option<Vec<u16>>, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let (live, origin, stack, phase) = decode_travel_search_inputs(game_config, state_json, origin, stack_json, phase_json)?;
    let _ = TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(destination)))?;
    let other_moves = decode_other_moves(game_config, other_moves_json)?;
    Ok(shortest_travel_path(
        &live,
        &game_config.ruleset().board,
        origin,
        TerritoryId::new(destination),
        &stack,
        phase,
        &other_moves,
    )
    .map(|path| path.into_iter().map(|id| id.get()).collect()))
}

fn decode_sbr_search_inputs<'a>(
    game_config: &'a openapi_gen::GameConfig,
    state_json: &str,
    origin: u16,
    stack_json: &str,
) -> Result<(crate::domain::state::GameState<'a>, TerritoryId, UnitStack<'a>), QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let live = decode_live_state(&catalogs, state_json)?;
    let _ = TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(origin)))?;
    let wire_stack: openapi_gen::UnitStack = serde_json::from_str(stack_json)?;
    let stack = UnitStack::from_wire(&catalogs, &wire_stack)?;
    Ok((live, TerritoryId::new(origin), stack))
}

/// Legal strategic bombing destinations for `origin` + wire `UnitStack` (Combat Move).
///
/// Returns territory ids (excluding origin). Empty for non-bombers. Aircraft landing is checked
/// using `other_moves_json` (OpenAPI `UnitMove[]`; `"[]"` when none).
pub fn legal_strategic_bombing_destinations_json(
    game_config: &openapi_gen::GameConfig,
    state_json: &str,
    origin: u16,
    stack_json: &str,
    other_moves_json: &str,
) -> Result<Vec<u16>, QueryError> {
    let (live, origin, stack) = decode_sbr_search_inputs(game_config, state_json, origin, stack_json)?;
    let other_moves = decode_other_moves(game_config, other_moves_json)?;
    Ok(
        legal_strategic_bombing_destinations(&live, &game_config.ruleset().board, origin, &stack, &other_moves, escorts_allowed(game_config))
            .into_iter()
            .map(|id| id.get())
            .collect(),
    )
}

fn decode_load_search_inputs<'a>(
    game_config: &'a openapi_gen::GameConfig,
    state_json: &str,
    at: u16,
    stack_json: &str,
    phase_json: &str,
) -> Result<(crate::domain::state::GameState<'a>, TerritoryId, UnitStack<'a>, TurnPhase), QueryError> {
    decode_travel_search_inputs(game_config, state_json, at, stack_json, phase_json)
}

/// Legal load lands adjacent to `at` for a carrier `stack` in `phase`.
pub fn legal_load_destinations_json(
    game_config: &openapi_gen::GameConfig,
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
    game_config: &openapi_gen::GameConfig,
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
    game_config: &openapi_gen::GameConfig,
    state_json: &str,
    at: u16,
    land: u16,
    stack_json: &str,
    phase_json: &str,
) -> Result<Vec<openapi_gen::UnitStack>, QueryError> {
    let catalogs = game_config.try_catalogs()?;
    let (live, at, stack, phase) = decode_load_search_inputs(game_config, state_json, at, stack_json, phase_json)?;
    let _ = TerritoryDef::from_wire(&catalogs, &(TerritoryId::new(land)))?;
    let cargo = legal_load_cargo(&live, &game_config.ruleset().board, at, TerritoryId::new(land), &stack, phase);
    Ok(cargo.iter().map(|s| UnitStack::to_wire(&catalogs, s)).collect())
}

/// Whether `carrier` plus wire `additions` still match the cargo profile.
pub fn carrier_can_accept_cargoes_json(catalogs: &Catalogs<'_>, carrier_json: &str, additions_json: &str) -> Result<bool, QueryError> {
    let wire_carrier: openapi_gen::UnitStack = serde_json::from_str(carrier_json)?;
    let carrier = UnitStack::from_wire(&catalogs, &wire_carrier)?;
    let wire_additions: Vec<openapi_gen::UnitStack> = serde_json::from_str(additions_json)?;
    let mut additions = Vec::with_capacity(wire_additions.len());
    for wire in &wire_additions {
        additions.push(UnitStack::from_wire(&catalogs, wire)?);
    }
    Ok(carrier_can_accept_cargoes(&carrier, &additions))
}

#[cfg(test)]
mod load_query_tests {
    use super::*;
    use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_carrier, wire_stack_new};
    use crate::domain::catalog::test::RED;
    use crate::domain::ruleset::test::transport_config;
    use crate::domain::state::GameState;

    #[test]
    fn load_destinations_and_cargo_for_empty_transport() {
        let game_config = transport_config();
        let mut state = GameState::from_game_config(&game_config.try_catalogs().expect("validated"), &game_config.ruleset());
        state.phase = TurnPhase::NoncombatMove;
        let state_json =
            serde_json::to_string(&crate::domain::api::convert::game_state_to_openapi(&game_config.try_catalogs().expect("validated"), &state).unwrap())
                .unwrap();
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
        let mut state = GameState::from_game_config(&game_config.try_catalogs().expect("validated"), &game_config.ruleset());
        state.phase = TurnPhase::NoncombatMove;
        let carrier = wire_stack_carrier(RED, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1)));
        let state_json =
            serde_json::to_string(&crate::domain::api::convert::game_state_to_openapi(&game_config.try_catalogs().expect("validated"), &state).unwrap())
                .unwrap();
        let carrier_json = serde_json::to_string(&carrier).unwrap();
        let phase = serde_json::to_string(&openapi_gen::TurnPhase::TurnPhaseLive(openapi_gen::TurnPhaseLive::NoncombatMove)).unwrap();

        let unloads = legal_unload_destinations_json(&game_config, &state_json, 1, &carrier_json, &phase).unwrap();
        assert_eq!(unloads, vec![0, 2]);

        assert!(carrier_can_accept_cargoes_json(&game_config.try_catalogs().expect("validated"), &carrier_json, "[]").unwrap());
        let extra = serde_json::to_string(&unit_stacks_single(wire_stack_new(RED, 0u16, 2))).unwrap();
        assert!(!carrier_can_accept_cargoes_json(&game_config.try_catalogs().expect("validated"), &carrier_json, &extra).unwrap());
    }
}

#[cfg(test)]
mod combat_roll_query_tests {
    use super::*;
    use crate::domain::active_battle::ActiveBattle;
    use crate::domain::api::convert::game_state_to_openapi;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::test::{
        BLUE, HOME_A, RED, UNIT_ARTILLERY, UNIT_DESTROYER, UNIT_INFANTRY, UNIT_SUBMARINE, alliances_axis_allies, powers_red_blue,
    };
    use crate::domain::catalog::{PowerId, TerritoryDef, UnitDef, UnitId};
    use crate::domain::combat::BattleKind;
    use crate::domain::phase::CombatStep;
    use crate::domain::ruleset::test::GameConfigBuilder;
    use crate::domain::state::GameState;

    fn support_config() -> GameConfig {
        GameConfigBuilder::new("query-support")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY, &UNIT_ARTILLERY])
            .catalog_territories(vec![Territory::land(2, BLUE)])
            .expect_build("query-support")
    }

    fn asw_config() -> GameConfig {
        GameConfigBuilder::new("query-asw")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_DESTROYER, &UNIT_SUBMARINE])
            .catalog_territories(vec![Territory::sea()])
            .expect_build("query-asw")
    }

    #[test]
    fn combat_roll_preview_json_includes_support_segments() {
        let game_config = support_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let land = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(HOME_A)));
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let artillery = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(1)));
        state.board.add_stack(land, UnitStack::new(red, infantry, 3)).unwrap();
        state.board.add_stack(land, UnitStack::new(red, artillery, 1)).unwrap();
        state.board.add_stack(land, UnitStack::new(blue, infantry, 1)).unwrap();
        state.phase = TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false,
            },
        };
        state.active_battle = Some(ActiveBattle::new(land, BattleKind::Regular, blue, None));
        let state_json = serde_json::to_string(&game_state_to_openapi(&catalogs, &state).unwrap()).unwrap();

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
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let sea = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(0)));
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(1)));
        state.board.add_stack(sea, UnitStack::new(red, destroyer, 1)).unwrap();
        state.board.add_stack(sea, UnitStack::new(blue, sub, 1)).unwrap();
        state.phase = TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false,
            },
        };
        state.active_battle = Some(ActiveBattle::new(sea, BattleKind::Regular, blue, None));
        let state_json = serde_json::to_string(&game_state_to_openapi(&catalogs, &state).unwrap()).unwrap();
        let sub_json = serde_json::to_string(&UnitStack::to_wire(&catalogs, &UnitStack::new(blue, sub, 1))).unwrap();

        assert!(!ability_is_active_json(&game_config, &state_json, &sub_json, "\"FirstStrike\"").unwrap());
        assert!(enemy_has_ability_json(&game_config, &state_json, "\"Defender\"", "\"AntiSubmarine\"").unwrap());
    }
}

#[cfg(test)]
mod bombard_selection_query_tests {
    use super::*;
    use crate::domain::active_battle::ActiveBattle;
    use crate::domain::api::convert::game_state_to_openapi;
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory, Unit, UnitAbility, UnitDomain};
    use crate::domain::catalog::test::{BLUE, RED, UNIT_INFANTRY, alliances_axis_allies, powers_red_blue};
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, UnitDef, UnitId};
    use crate::domain::combat::BattleKind;
    use crate::domain::phase::CombatStep;
    use crate::domain::ruleset::test::GameConfigBuilder;
    use crate::domain::stack::BoardLayer;
    use crate::domain::state::GameState;

    const CHANNEL: u16 = 0;
    const BEACH: u16 = 1;
    const BATTLESHIP: u16 = 1;
    const CRUISER: u16 = 2;

    fn bombard_query_config() -> GameConfig {
        GameConfigBuilder::new("bombard-query")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![
                UNIT_INFANTRY.clone(),
                Unit::new(UnitDomain::Sea, CombatStats::new(4, 4, 2, 20), HitConstraint::Any, [UnitAbility::bombard(4)]),
                Unit::new(UnitDomain::Sea, CombatStats::new(3, 3, 2, 12), HitConstraint::Any, [UnitAbility::bombard(3)]),
            ])
            .catalog_territories(vec![Territory::sea(), Territory::land(1, BLUE)])
            .edges([(CHANNEL, BEACH)])
            .expect_build("bombard-query ruleset")
    }

    #[test]
    fn bombard_selection_json_empty_outside_phase() {
        let game_config = bombard_query_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);
        let state_json = serde_json::to_string(&game_state_to_openapi(&catalogs, &state).unwrap()).unwrap();
        let query = bombard_selection_json(&game_config, &state_json).unwrap();
        assert!(query.seas.is_empty());
    }

    #[test]
    fn bombard_selection_json_lists_cap_min_and_eligible() {
        let game_config = bombard_query_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let channel = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(CHANNEL)));
        let beach = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(BEACH)));
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let bb = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(BATTLESHIP)));
        let ca = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(CRUISER)));
        state.board.layer_mut(BoardLayer::Default).merge(beach, UnitStack::new(red, infantry, 2).with_moved(false)).unwrap();
        state.board.layer_mut(BoardLayer::Default).merge(beach, UnitStack::new(blue, infantry, 1).with_moved(false)).unwrap();
        state.board.layer_mut(BoardLayer::Default).merge(channel, UnitStack::new(red, bb, 1).with_moved(true)).unwrap();
        state.board.layer_mut(BoardLayer::Default).merge(channel, UnitStack::new(red, ca, 1).with_moved(false)).unwrap();
        state.turn_history.combat_unloads = vec![(TerritoryId::new(CHANNEL), TerritoryId::new(BEACH), 2)];
        state.phase = TurnPhase::Combat {
            step: CombatStep::SelectBombardment,
        };
        state.active_battle = Some(ActiveBattle::new(beach, BattleKind::Amphibious, blue, None));
        let state_json = serde_json::to_string(&game_state_to_openapi(&catalogs, &state).unwrap()).unwrap();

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

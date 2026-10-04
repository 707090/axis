//! wasm-bindgen surface for shared engine queries (JSON in / JSON out).

use wasm_bindgen::prelude::*;

use crate::domain::api::openapi_gen::GameConfig;
use crate::queries::{
    ability_is_active_json, acting_power_json, action_signing_message_json, bombard_selection_json, carrier_can_accept_cargoes_json, casualty_selection_json,
    combat_roll_preview_json, enemy_has_ability_json, format_next_phase_error_json, grade_unit_move_json, graded_load_destinations_json,
    graded_travel_destinations_json, graded_unload_destinations_json, is_territory_attackable_json, is_territory_friendly_json, is_territory_hostile_json,
    legal_load_cargo_json, legal_load_destinations_json, legal_retreat_destinations_json, legal_strategic_bombing_destinations_json,
    legal_travel_destinations_json, legal_unload_destinations_json, load_game_config_json, mobilization_sites_json, pending_battles_json,
    resolvable_battles_json, shortest_travel_path_json, submerge_selection_json,
};
use crate::random::{RollSeed, dice_from_seed};

fn to_js_err(err: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&err.to_string())
}

/// Holds an owned [`EngineGameConfig`] (catalogs + board) for client-side queries.
#[wasm_bindgen]
pub struct WasmQueries {
    game_config: GameConfig,
}

#[wasm_bindgen]
impl WasmQueries {
    /// Parse and validate a `GameConfig` JSON string (engine fields; geometry ignored).
    #[wasm_bindgen(constructor)]
    pub fn new(game_config_json: &str) -> Result<WasmQueries, JsValue> {
        let game_config = load_game_config_json(game_config_json).map_err(to_js_err)?;
        Ok(Self { game_config })
    }

    /// Compute `pending_battles` for an OpenAPI `GameState` JSON string.
    ///
    /// Returns a JSON array of OpenAPI `PendingBattle` objects.
    #[wasm_bindgen]
    pub fn pending_battles(&self, state_json: &str) -> Result<String, JsValue> {
        let battles = pending_battles_json(&self.game_config, state_json).map_err(to_js_err)?;
        serde_json::to_string(&battles).map_err(to_js_err)
    }

    /// Pending battles that may be resolved now (battle-order filtered).
    ///
    /// Returns a JSON array of OpenAPI `PendingBattle` objects.
    #[wasm_bindgen]
    pub fn resolvable_battles(&self, state_json: &str) -> Result<String, JsValue> {
        let battles = resolvable_battles_json(&self.game_config, state_json).map_err(to_js_err)?;
        serde_json::to_string(&battles).map_err(to_js_err)
    }

    /// Eligible mobilization sites for an OpenAPI `GameState` JSON string.
    ///
    /// Returns a JSON array of OpenAPI `MobilizationSite` objects.
    #[wasm_bindgen]
    pub fn mobilization_sites(&self, state_json: &str) -> Result<String, JsValue> {
        let sites = mobilization_sites_json(&self.game_config, state_json).map_err(to_js_err)?;
        serde_json::to_string(&sites).map_err(to_js_err)
    }

    /// Whether `territory` is hostile to `power` for the given wire `GameState` JSON.
    #[wasm_bindgen]
    pub fn is_territory_hostile(&self, state_json: &str, territory: u16, power: u16) -> Result<bool, JsValue> {
        is_territory_hostile_json(&self.game_config, state_json, territory, power).map_err(to_js_err)
    }

    /// Whether `territory` is friendly to `power` for the given wire `GameState` JSON.
    #[wasm_bindgen]
    pub fn is_territory_friendly(&self, state_json: &str, territory: u16, power: u16) -> Result<bool, JsValue> {
        is_territory_friendly_json(&self.game_config, state_json, territory, power).map_err(to_js_err)
    }

    /// Whether `territory` is attackable by `power` for the given wire `GameState` JSON.
    #[wasm_bindgen]
    pub fn is_territory_attackable(&self, state_json: &str, territory: u16, power: u16) -> Result<bool, JsValue> {
        is_territory_attackable_json(&self.game_config, state_json, territory, power).map_err(to_js_err)
    }

    /// Required casualty assignment plus eligible stacks for the current phase.
    ///
    /// Returns a JSON OpenAPI `CasualtySelection` object.
    #[wasm_bindgen]
    pub fn casualty_selection(&self, state_json: &str) -> Result<String, JsValue> {
        let selection = casualty_selection_json(&self.game_config, state_json).map_err(to_js_err)?;
        serde_json::to_string(&selection).map_err(to_js_err)
    }

    /// Legal retreat options for the attacker combat decision (`null` = air-only in place).
    ///
    /// Returns a JSON array of territory ids or null.
    #[wasm_bindgen]
    pub fn legal_retreat_destinations(&self, state_json: &str) -> Result<String, JsValue> {
        let destinations = legal_retreat_destinations_json(&self.game_config, state_json).map_err(to_js_err)?;
        serde_json::to_string(&destinations).map_err(to_js_err)
    }

    /// Eligible submersible stacks for the current submerge phase.
    ///
    /// Returns a JSON OpenAPI `LayeredUnitStacks` object (empty outside submerge phases).
    #[wasm_bindgen]
    pub fn submerge_selection(&self, state_json: &str) -> Result<String, JsValue> {
        let selection = submerge_selection_json(&self.game_config, state_json).map_err(to_js_err)?;
        serde_json::to_string(&selection).map_err(to_js_err)
    }

    /// Per-sea shore-bombardment firers, unload caps, and min-arrived for the active land battle.
    ///
    /// Returns JSON `{ land, seas: [{ sea, unload_cap, min_arrived, eligible }] }` (empty `seas`
    /// outside `CombatSelectBombardment`).
    #[wasm_bindgen]
    pub fn bombard_selection(&self, state_json: &str) -> Result<String, JsValue> {
        let selection = bombard_selection_json(&self.game_config, state_json).map_err(to_js_err)?;
        serde_json::to_string(&selection).map_err(to_js_err)
    }

    /// PowerId of the seat that must sign the next `playAction`.
    #[wasm_bindgen]
    pub fn acting_power(&self, state_json: &str) -> Result<u16, JsValue> {
        acting_power_json(&self.game_config, state_json).map_err(to_js_err)
    }

    /// Localize a `PlayActionErrorBody.error` JSON object (`NextPhaseError`) for display.
    #[wasm_bindgen]
    pub fn format_next_phase_error(&self, error_json: &str, locale: &str) -> Result<String, JsValue> {
        format_next_phase_error_json(&self.game_config, error_json, locale).map_err(to_js_err)
    }

    /// Canonical signing message bytes for a phase action (for Ed25519).
    ///
    /// Returns a `Uint8Array`-compatible `Vec<u8>` via wasm-bindgen.
    #[wasm_bindgen]
    pub fn action_signing_message(&self, game_id: &str, history_len: u64, action_json: &str) -> Result<Vec<u8>, JsValue> {
        let _ = self;
        action_signing_message_json(game_id, history_len, action_json).map_err(to_js_err)
    }

    /// Graded travel destinations for the selected draft move (empty path = tip at origin).
    ///
    /// `draft_combat_moves_json` is `{ "moves": UnitMove[], "disengaged_territories": number[] }`
    /// with the selected move included at `selected_index`.
    /// Returns `GradedDestinationWire[]` JSON (`[{ path, error }]` — `error` null when legal).
    /// Format wire `error` values with [`Self::format_next_phase_error`] (wrap as `Movement`).
    #[wasm_bindgen]
    pub fn graded_travel_destinations(
        &self,
        state_json: &str,
        draft_combat_moves_json: &str,
        selected_index: usize,
        phase_json: &str,
    ) -> Result<String, JsValue> {
        let dests = graded_travel_destinations_json(&self.game_config, state_json, draft_combat_moves_json, selected_index, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Re-grade the selected draft move against its batch (`{ error }` — `null` when submit-safe).
    ///
    /// Format non-null `error` with [`Self::format_next_phase_error`] (wrap as `Movement`).
    #[wasm_bindgen]
    pub fn grade_unit_move(&self, state_json: &str, draft_combat_moves_json: &str, selected_index: usize, phase_json: &str) -> Result<String, JsValue> {
        let grade = grade_unit_move_json(&self.game_config, state_json, draft_combat_moves_json, selected_index, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&grade).map_err(to_js_err)
    }

    /// Graded unload destinations for the selected carrier draft move.
    ///
    /// Same draft JSON as [`Self::graded_travel_destinations`]. Prefer over flat
    /// [`Self::legal_unload_destinations`] for tentative UI.
    #[wasm_bindgen]
    pub fn graded_unload_destinations(
        &self,
        state_json: &str,
        draft_combat_moves_json: &str,
        selected_index: usize,
        phase_json: &str,
    ) -> Result<String, JsValue> {
        let dests = graded_unload_destinations_json(&self.game_config, state_json, draft_combat_moves_json, selected_index, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Graded load destinations for the selected carrier draft move.
    ///
    /// Eligible lands carry `NeedsContinuation(Incomplete)` (empty path; land on the error). Prefer over flat
    /// [`Self::legal_load_destinations`] for tentative UI.
    #[wasm_bindgen]
    pub fn graded_load_destinations(
        &self,
        state_json: &str,
        draft_combat_moves_json: &str,
        selected_index: usize,
        phase_json: &str,
    ) -> Result<String, JsValue> {
        let dests = graded_load_destinations_json(&self.game_config, state_json, draft_combat_moves_json, selected_index, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Travel-only legal destinations for `origin` + OpenAPI `UnitStack` JSON.
    ///
    /// Prefer [`Self::graded_travel_destinations`]. Kept for current client callers until migration.
    /// `phase_json` is an OpenAPI `TurnPhase` JSON object (e.g. `{"kind":"CombatMove"}`).
    /// `other_moves_json` is an OpenAPI `UnitMove[]` for air landing ACC (`"[]"` when none).
    /// Returns a JSON array of territory ids (excluding origin).
    #[wasm_bindgen]
    pub fn legal_travel_destinations(
        &self,
        state_json: &str,
        origin: u16,
        stack_json: &str,
        phase_json: &str,
        other_moves_json: &str,
    ) -> Result<String, JsValue> {
        let dests = legal_travel_destinations_json(&self.game_config, state_json, origin, stack_json, phase_json, other_moves_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Shortest Travel-only path including `origin`, as JSON `null` or `number[]`.
    ///
    /// Topology-generic. `phase_json` is an OpenAPI `TurnPhase` JSON string.
    /// `other_moves_json` is an OpenAPI `UnitMove[]` for air landing. Client Travel hops are `path[1..]`.
    #[wasm_bindgen]
    pub fn shortest_travel_path(
        &self,
        state_json: &str,
        origin: u16,
        destination: u16,
        stack_json: &str,
        phase_json: &str,
        other_moves_json: &str,
    ) -> Result<String, JsValue> {
        let path =
            shortest_travel_path_json(&self.game_config, state_json, origin, destination, stack_json, phase_json, other_moves_json).map_err(to_js_err)?;
        serde_json::to_string(&path).map_err(to_js_err)
    }

    /// Legal strategic bombing destinations for `origin` + OpenAPI `UnitStack` JSON.
    ///
    /// `other_moves_json` is an OpenAPI `UnitMove[]` for air landing ACC (`"[]"` when none).
    /// Returns a JSON array of territory ids (excluding origin). Empty for non-bombers.
    #[wasm_bindgen]
    pub fn legal_strategic_bombing_destinations(&self, state_json: &str, origin: u16, stack_json: &str, other_moves_json: &str) -> Result<String, JsValue> {
        let dests = legal_strategic_bombing_destinations_json(&self.game_config, state_json, origin, stack_json, other_moves_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Legal load lands adjacent to `at` for a carrier stack in `phase`.
    ///
    /// Returns a JSON array of territory ids.
    #[wasm_bindgen]
    pub fn legal_load_destinations(&self, state_json: &str, at: u16, stack_json: &str, phase_json: &str) -> Result<String, JsValue> {
        let dests = legal_load_destinations_json(&self.game_config, state_json, at, stack_json, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Legal unload lands adjacent to `at` for a carrier stack in `phase`.
    ///
    /// Returns a JSON array of territory ids.
    #[wasm_bindgen]
    pub fn legal_unload_destinations(&self, state_json: &str, at: u16, stack_json: &str, phase_json: &str) -> Result<String, JsValue> {
        let dests = legal_unload_destinations_json(&self.game_config, state_json, at, stack_json, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Max loadable land stacks from `land` onto carrier at `at` (solo capacity maxima).
    ///
    /// Returns a JSON array of OpenAPI `UnitStack` objects.
    #[wasm_bindgen]
    pub fn legal_load_cargo(&self, state_json: &str, at: u16, land: u16, stack_json: &str, phase_json: &str) -> Result<String, JsValue> {
        let cargo = legal_load_cargo_json(&self.game_config, state_json, at, land, stack_json, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&cargo).map_err(to_js_err)
    }

    /// Whether `carrier` plus `additions` still match the cargo profile.
    #[wasm_bindgen]
    pub fn carrier_can_accept_cargoes(&self, carrier_json: &str, additions_json: &str) -> Result<bool, JsValue> {
        carrier_can_accept_cargoes_json(&self.game_config.try_catalogs().expect("validated"), carrier_json, additions_json).map_err(to_js_err)
    }

    /// Expand a published roll-batch seed into `count` d6 faces (presentation / audit only).
    ///
    /// Uses the same ChaCha20 + unbiased rejection stream as live combat. Does not consult the
    /// ruleset; `self` is unused beyond keeping the export on [`WasmQueries`].
    #[wasm_bindgen]
    pub fn combat_dice(&self, seed_hex: &str, count: u16) -> Result<Vec<u8>, JsValue> {
        let _ = &self.game_config;
        let seed = RollSeed::from_hex(seed_hex).ok_or_else(|| to_js_err("invalid roll seed"))?;
        Ok(dice_from_seed(seed, count))
    }

    /// Support-expanded roll groups, selected bombard firers, and current-batch dice slots.
    ///
    /// Returns JSON `{ groups, bombard, dice_slots, facility_aa }`. Empty when there is no active battle.
    #[wasm_bindgen]
    pub fn combat_roll_preview(&self, state_json: &str) -> Result<String, JsValue> {
        let preview = combat_roll_preview_json(&self.game_config, state_json).map_err(to_js_err)?;
        serde_json::to_string(&preview).map_err(to_js_err)
    }

    /// Whether `ability` is present and unsuppressed on `stack` in the active battle.
    ///
    /// `ability_json` is an OpenAPI `UnitAbilityTag` JSON string (e.g. `"FirstStrike"`).
    #[wasm_bindgen]
    pub fn ability_is_active(&self, state_json: &str, stack_json: &str, ability_json: &str) -> Result<bool, JsValue> {
        ability_is_active_json(&self.game_config, state_json, stack_json, ability_json).map_err(to_js_err)
    }

    /// Whether the enemy of `holder_side` has `ability` among the active battle's stacks.
    ///
    /// `holder_side_json` is `"Attacker"` or `"Defender"`; `ability_json` is a `UnitAbilityTag`.
    #[wasm_bindgen]
    pub fn enemy_has_ability(&self, state_json: &str, holder_side_json: &str, ability_json: &str) -> Result<bool, JsValue> {
        enemy_has_ability_json(&self.game_config, state_json, holder_side_json, ability_json).map_err(to_js_err)
    }
}

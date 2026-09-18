//! wasm-bindgen surface for shared engine queries (JSON in / JSON out).

use wasm_bindgen::prelude::*;

use crate::domain::api::loaded::LoadedRuleset;
use crate::queries::{
    acting_power_json, action_signing_message_json, carrier_can_accept_cargoes_json, casualty_selection_json, is_territory_attackable_json,
    is_territory_friendly_json, is_territory_hostile_json, legal_load_cargo_json, legal_load_destinations_json, legal_retreat_destinations_json,
    legal_strategic_bombing_destinations_json, legal_travel_destinations_json, legal_unload_destinations_json, load_ruleset_json, mobilization_sites_json,
    pending_battles_json, resolvable_battles_json, shortest_strategic_bombing_path_json, shortest_travel_path_json, submerge_selection_json,
};
use crate::random::{RollSeed, dice_from_seed};

fn to_js_err(err: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&err.to_string())
}

/// Holds an owned ruleset (catalogs + board) for client-side queries.
#[wasm_bindgen]
pub struct WasmQueries {
    loaded: LoadedRuleset,
}

#[wasm_bindgen]
impl WasmQueries {
    /// Parse and validate a `RulesetFile` JSON string.
    #[wasm_bindgen(constructor)]
    pub fn new(ruleset_json: &str) -> Result<WasmQueries, JsValue> {
        let loaded = load_ruleset_json(ruleset_json).map_err(to_js_err)?;
        Ok(Self { loaded })
    }

    /// Compute `pending_battles` for an OpenAPI `GameState` JSON string.
    ///
    /// Returns a JSON array of OpenAPI `PendingBattle` objects.
    #[wasm_bindgen]
    pub fn pending_battles(&self, state_json: &str) -> Result<String, JsValue> {
        let battles = pending_battles_json(&self.loaded, state_json).map_err(to_js_err)?;
        serde_json::to_string(&battles).map_err(to_js_err)
    }

    /// Pending battles that may be resolved now (battle-order filtered).
    ///
    /// Returns a JSON array of OpenAPI `PendingBattle` objects.
    #[wasm_bindgen]
    pub fn resolvable_battles(&self, state_json: &str) -> Result<String, JsValue> {
        let battles = resolvable_battles_json(&self.loaded, state_json).map_err(to_js_err)?;
        serde_json::to_string(&battles).map_err(to_js_err)
    }

    /// Eligible mobilization sites for an OpenAPI `GameState` JSON string.
    ///
    /// Returns a JSON array of OpenAPI `MobilizationSite` objects.
    #[wasm_bindgen]
    pub fn mobilization_sites(&self, state_json: &str) -> Result<String, JsValue> {
        let sites = mobilization_sites_json(&self.loaded, state_json).map_err(to_js_err)?;
        serde_json::to_string(&sites).map_err(to_js_err)
    }

    /// Whether `territory` is hostile to `power` for the given wire `GameState` JSON.
    #[wasm_bindgen]
    pub fn is_territory_hostile(&self, state_json: &str, territory: u16, power: u16) -> Result<bool, JsValue> {
        is_territory_hostile_json(&self.loaded, state_json, territory, power).map_err(to_js_err)
    }

    /// Whether `territory` is friendly to `power` for the given wire `GameState` JSON.
    #[wasm_bindgen]
    pub fn is_territory_friendly(&self, state_json: &str, territory: u16, power: u16) -> Result<bool, JsValue> {
        is_territory_friendly_json(&self.loaded, state_json, territory, power).map_err(to_js_err)
    }

    /// Whether `territory` is attackable by `power` for the given wire `GameState` JSON.
    #[wasm_bindgen]
    pub fn is_territory_attackable(&self, state_json: &str, territory: u16, power: u16) -> Result<bool, JsValue> {
        is_territory_attackable_json(&self.loaded, state_json, territory, power).map_err(to_js_err)
    }

    /// Required casualty assignment plus eligible stacks for the current phase.
    ///
    /// Returns a JSON OpenAPI `CasualtySelection` object.
    #[wasm_bindgen]
    pub fn casualty_selection(&self, state_json: &str) -> Result<String, JsValue> {
        let selection = casualty_selection_json(&self.loaded, state_json).map_err(to_js_err)?;
        serde_json::to_string(&selection).map_err(to_js_err)
    }

    /// Legal retreat destinations for the attacker combat decision.
    ///
    /// Returns a JSON array of territory ids.
    #[wasm_bindgen]
    pub fn legal_retreat_destinations(&self, state_json: &str) -> Result<String, JsValue> {
        let destinations = legal_retreat_destinations_json(&self.loaded, state_json).map_err(to_js_err)?;
        serde_json::to_string(&destinations).map_err(to_js_err)
    }

    /// Eligible submersible stacks for the current submerge phase.
    ///
    /// Returns a JSON OpenAPI `LayeredUnitStacks` object (empty outside submerge phases).
    #[wasm_bindgen]
    pub fn submerge_selection(&self, state_json: &str) -> Result<String, JsValue> {
        let selection = submerge_selection_json(&self.loaded, state_json).map_err(to_js_err)?;
        serde_json::to_string(&selection).map_err(to_js_err)
    }

    /// PowerId of the seat that must sign the next `playAction`.
    #[wasm_bindgen]
    pub fn acting_power(&self, state_json: &str) -> Result<u16, JsValue> {
        acting_power_json(&self.loaded, state_json).map_err(to_js_err)
    }

    /// Canonical signing message bytes for a phase action (for Ed25519).
    ///
    /// Returns a `Uint8Array`-compatible `Vec<u8>` via wasm-bindgen.
    #[wasm_bindgen]
    pub fn action_signing_message(&self, game_id: &str, history_len: u64, action_json: &str) -> Result<Vec<u8>, JsValue> {
        let _ = self;
        action_signing_message_json(game_id, history_len, action_json).map_err(to_js_err)
    }

    /// Travel-only legal destinations for `origin` + OpenAPI `UnitStack` JSON.
    ///
    /// `phase_json` is an OpenAPI `TurnPhase` JSON string (e.g. `"CombatMove"`).
    /// Returns a JSON array of territory ids (excluding origin).
    #[wasm_bindgen]
    pub fn legal_travel_destinations(&self, state_json: &str, origin: u16, stack_json: &str, phase_json: &str) -> Result<String, JsValue> {
        let dests = legal_travel_destinations_json(&self.loaded, state_json, origin, stack_json, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Shortest Travel-only path including `origin`, as JSON `null` or `number[]`.
    ///
    /// `phase_json` is an OpenAPI `TurnPhase` JSON string. Client Travel hops are `path[1..]`.
    #[wasm_bindgen]
    pub fn shortest_travel_path(&self, state_json: &str, origin: u16, destination: u16, stack_json: &str, phase_json: &str) -> Result<String, JsValue> {
        let path = shortest_travel_path_json(&self.loaded, state_json, origin, destination, stack_json, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&path).map_err(to_js_err)
    }

    /// Legal strategic bombing destinations for `origin` + OpenAPI `UnitStack` JSON.
    ///
    /// Returns a JSON array of territory ids (excluding origin). Empty for non-bombers.
    #[wasm_bindgen]
    pub fn legal_strategic_bombing_destinations(&self, state_json: &str, origin: u16, stack_json: &str) -> Result<String, JsValue> {
        let dests = legal_strategic_bombing_destinations_json(&self.loaded, state_json, origin, stack_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Shortest SBR Travel path including `origin`, as JSON `null` or `number[]`.
    ///
    /// Client Travel hops are `path[1..]`.
    #[wasm_bindgen]
    pub fn shortest_strategic_bombing_path(&self, state_json: &str, origin: u16, destination: u16, stack_json: &str) -> Result<String, JsValue> {
        let path = shortest_strategic_bombing_path_json(&self.loaded, state_json, origin, destination, stack_json).map_err(to_js_err)?;
        serde_json::to_string(&path).map_err(to_js_err)
    }

    /// Legal load lands adjacent to `at` for a carrier stack in `phase`.
    ///
    /// Returns a JSON array of territory ids.
    #[wasm_bindgen]
    pub fn legal_load_destinations(&self, state_json: &str, at: u16, stack_json: &str, phase_json: &str) -> Result<String, JsValue> {
        let dests = legal_load_destinations_json(&self.loaded, state_json, at, stack_json, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Legal unload lands adjacent to `at` for a carrier stack in `phase`.
    ///
    /// Returns a JSON array of territory ids.
    #[wasm_bindgen]
    pub fn legal_unload_destinations(&self, state_json: &str, at: u16, stack_json: &str, phase_json: &str) -> Result<String, JsValue> {
        let dests = legal_unload_destinations_json(&self.loaded, state_json, at, stack_json, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&dests).map_err(to_js_err)
    }

    /// Max loadable land stacks from `land` onto carrier at `at` (solo capacity maxima).
    ///
    /// Returns a JSON array of OpenAPI `UnitStack` objects.
    #[wasm_bindgen]
    pub fn legal_load_cargo(&self, state_json: &str, at: u16, land: u16, stack_json: &str, phase_json: &str) -> Result<String, JsValue> {
        let cargo = legal_load_cargo_json(&self.loaded, state_json, at, land, stack_json, phase_json).map_err(to_js_err)?;
        serde_json::to_string(&cargo).map_err(to_js_err)
    }

    /// Whether `carrier` plus `additions` still match the cargo profile.
    #[wasm_bindgen]
    pub fn carrier_can_accept_cargoes(&self, carrier_json: &str, additions_json: &str) -> Result<bool, JsValue> {
        carrier_can_accept_cargoes_json(&self.loaded, carrier_json, additions_json).map_err(to_js_err)
    }

    /// Expand a published roll-batch seed into `count` d6 faces (presentation / audit only).
    ///
    /// Uses the same ChaCha20 + unbiased rejection stream as live combat. Does not consult the
    /// ruleset; `self` is unused beyond keeping the export on [`WasmQueries`].
    #[wasm_bindgen]
    pub fn combat_dice(&self, seed_hex: &str, count: u16) -> Result<Vec<u8>, JsValue> {
        let _ = &self.loaded;
        let seed = RollSeed::from_hex(seed_hex).ok_or_else(|| to_js_err("invalid roll seed"))?;
        Ok(dice_from_seed(seed, count))
    }
}

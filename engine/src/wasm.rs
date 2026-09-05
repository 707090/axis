//! wasm-bindgen surface for shared engine queries (JSON in / JSON out).

use wasm_bindgen::prelude::*;

use crate::domain::loaded::LoadedRuleset;
use crate::queries::{load_ruleset_json, mobilization_sites_json, pending_battles_json};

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

    /// Compute eligible mobilize sites for an OpenAPI `GameState` JSON string.
    ///
    /// Returns a JSON array of OpenAPI `MobilizationSite` objects.
    #[wasm_bindgen]
    pub fn mobilization_sites(&self, state_json: &str) -> Result<String, JsValue> {
        let sites = mobilization_sites_json(&self.loaded, state_json).map_err(to_js_err)?;
        serde_json::to_string(&sites).map_err(to_js_err)
    }
}

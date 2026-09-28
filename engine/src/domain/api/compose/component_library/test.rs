use serde_json::Value;

use super::{ComponentLibrary, validate_component_id};
use crate::domain::api::compose::ComposeError;
use crate::domain::catalog::CatalogStrings;

impl ComponentLibrary {
    /// Register a component document for tests (id without `.json`, e.g. `tiny/base`).
    pub fn insert_component(&mut self, id: impl Into<String>, document: Value) -> Result<(), ComposeError> {
        let id = id.into();
        validate_component_id(&id)?;
        if document.get("overlays").is_some() || document.get("optional_rules").is_some() {
            return Err(ComposeError::Invalid(format!("component `{id}` must not contain overlays or optional_rules")));
        }
        if let Some(ruleset) = document.get("ruleset") {
            if ruleset.get("overlays").is_some() || ruleset.get("optional_rules").is_some() {
                return Err(ComposeError::Invalid(format!(
                    "component `{id}` ruleset must not contain overlays or optional_rules"
                )));
            }
        }
        self.components.insert(id, document);
        Ok(())
    }

    /// Register a strings pack for tests (id without `.json`, e.g. `tiny.en`).
    pub fn insert_strings(&mut self, id: impl Into<String>, strings: CatalogStrings) {
        self.strings.insert(id.into(), strings);
    }
}

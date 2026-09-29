use serde_json::Value;

use super::{ComponentLibrary, validate_component_id};
use crate::domain::api::compose::ComposeError;
use crate::domain::api::openapi_gen::GameConfigProfile;

impl ComponentLibrary {
    /// Register a component document for tests (id without `.json`, e.g. `tiny/base`).
    pub fn insert_component(&mut self, id: impl Into<String>, document: Value) -> Result<(), ComposeError> {
        let id = id.into();
        validate_component_id(&id)?;
        self.components.insert(id, document);
        Ok(())
    }

    /// Register a profile menu for tests.
    pub fn insert_profile(&mut self, profile: GameConfigProfile) -> Result<(), ComposeError> {
        let id = profile.id.clone();
        if id.is_empty() {
            return Err(ComposeError::Invalid("profile id must not be empty".into()));
        }
        if self.profiles.insert(id.clone(), profile).is_some() {
            return Err(ComposeError::Invalid(format!("duplicate profile id `{id}`")));
        }
        if self.config_dir.as_os_str().is_empty() {
            self.config_dir = std::path::PathBuf::from("<in-memory>");
        }
        Ok(())
    }
}

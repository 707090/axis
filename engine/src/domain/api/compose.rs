//! Compose a game-config document from a component library and a derivation.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::domain::api::loaded::{LoadedRuleset, RulesetLoadError};
use crate::domain::api::openapi_gen::{self, DiceMode, GameConfigDerivation, GameConfigLayerStep};
use crate::domain::api::overlay::merge_component_json;
use crate::domain::catalog::CatalogStrings;
use crate::domain::ruleset::ValidateError;

/// Loaded component documents, string packs, and profiles under a config directory.
#[derive(Clone, Debug, Default)]
pub struct ComponentLibrary {
    components: BTreeMap<String, Value>,
    strings: BTreeMap<String, CatalogStrings>,
    profiles: BTreeMap<String, ProfileFile>,
}

/// Result of composing a derivation: validated ruleset plus behavioral flags.
#[derive(Clone, Debug)]
pub struct ComposedConfig {
    pub loaded: LoadedRuleset,
    /// Composed catalogs + ruleset document (no layers, flags, overlays, or optional_rules).
    pub document: Value,
    pub dice_mode: DiceMode,
    pub sbr_escorts_interceptors: bool,
}

#[derive(Clone, Debug, Deserialize)]
struct ProfileFile {
    id: String,
    #[allow(dead_code)]
    name: String,
    strings: String,
    layers: Vec<ProfileLayer>,
    options: BTreeMap<String, ProfileOption>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum ProfileLayer {
    Component { component: String },
    Slot { slot: String },
}

#[derive(Clone, Debug, Deserialize)]
struct ProfileOption {
    default: String,
    choices: BTreeMap<String, Option<ProfileChoiceStep>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum ProfileChoiceStep {
    Component {
        component: String,
    },
    OptionalRules {
        optional_rules: openapi_gen::GameConfigOptionalRulesFlags,
    },
}

#[derive(Debug)]
pub enum ComposeError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Invalid(String),
    Load(RulesetLoadError),
}

impl std::fmt::Display for ComposeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ComposeError::Io(err) => write!(f, "{err}"),
            ComposeError::Json(err) => write!(f, "{err}"),
            ComposeError::Invalid(msg) => write!(f, "{msg}"),
            ComposeError::Load(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for ComposeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ComposeError::Io(err) => Some(err),
            ComposeError::Json(err) => Some(err),
            ComposeError::Load(err) => Some(err),
            ComposeError::Invalid(_) => None,
        }
    }
}

impl From<std::io::Error> for ComposeError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for ComposeError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

impl From<RulesetLoadError> for ComposeError {
    fn from(err: RulesetLoadError) -> Self {
        Self::Load(err)
    }
}

impl ComponentLibrary {
    /// Load `components/`, `strings/`, and `profiles/` under `config_dir`.
    pub fn load_library(config_dir: &Path) -> Result<Self, ComposeError> {
        let mut library = Self::default();
        library.load_components_dir(&config_dir.join("components"), Path::new(""))?;
        library.load_strings_dir(&config_dir.join("strings"))?;
        library.load_profiles_dir(&config_dir.join("profiles"))?;
        Ok(library)
    }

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

    pub fn component(&self, id: &str) -> Option<&Value> {
        self.components.get(id)
    }

    fn load_components_dir(&mut self, dir: &Path, prefix: &Path) -> Result<(), ComposeError> {
        if !dir.exists() {
            return Ok(());
        }
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                self.load_components_dir(&path, &prefix.join(file_name))?;
                continue;
            }
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let stem = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| ComposeError::Invalid(format!("invalid component path {}", path.display())))?;
            let id = prefix.join(stem).to_string_lossy().replace('\\', "/");
            validate_component_id(&id)?;
            let document: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
            self.insert_component(id, document)?;
        }
        Ok(())
    }

    fn load_strings_dir(&mut self, dir: &Path) -> Result<(), ComposeError> {
        if !dir.exists() {
            return Ok(());
        }
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let id =
                path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| ComposeError::Invalid(format!("invalid strings path {}", path.display())))?.to_string();
            let strings = CatalogStrings::from_json_path(&path).map_err(|err| ComposeError::Invalid(err.to_string()))?;
            self.strings.insert(id, strings);
        }
        Ok(())
    }

    fn load_profiles_dir(&mut self, dir: &Path) -> Result<(), ComposeError> {
        if !dir.exists() {
            return Ok(());
        }
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let profile: ProfileFile = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
            self.profiles.insert(profile.id.clone(), profile);
        }
        Ok(())
    }
}

/// Expand a profile and selections into a concrete derivation.
pub fn expand_profile(library: &ComponentLibrary, profile_id: &str, selections: &BTreeMap<String, String>) -> Result<GameConfigDerivation, ComposeError> {
    let profile = library.profiles.get(profile_id).ok_or_else(|| ComposeError::Invalid(format!("unknown profile `{profile_id}`")))?;
    let mut layers = Vec::new();
    for layer in &profile.layers {
        match layer {
            ProfileLayer::Component { component } => {
                layers.push(GameConfigLayerStep::GameConfigLayerComponent(openapi_gen::GameConfigLayerComponent {
                    component: component.clone(),
                }));
            }
            ProfileLayer::Slot { slot } => {
                let option = profile.options.get(slot).ok_or_else(|| ComposeError::Invalid(format!("profile `{profile_id}` has unknown slot `{slot}`")))?;
                let choice_id = selections.get(slot).cloned().unwrap_or_else(|| option.default.clone());
                let Some(choice) = option.choices.get(&choice_id) else {
                    return Err(ComposeError::Invalid(format!(
                        "profile `{profile_id}` slot `{slot}` has unknown choice `{choice_id}`"
                    )));
                };
                match choice {
                    None => {}
                    Some(ProfileChoiceStep::Component { component }) => {
                        layers.push(GameConfigLayerStep::GameConfigLayerComponent(openapi_gen::GameConfigLayerComponent {
                            component: component.clone(),
                        }));
                    }
                    Some(ProfileChoiceStep::OptionalRules { optional_rules }) => {
                        layers.push(GameConfigLayerStep::GameConfigLayerOptionalRules(openapi_gen::GameConfigLayerOptionalRules {
                            optional_rules: optional_rules.clone(),
                        }));
                    }
                }
            }
        }
    }
    Ok(GameConfigDerivation {
        strings: profile.strings.clone(),
        layers,
    })
}

/// Compose a derivation into a validated ruleset document plus behavioral flags.
pub fn compose_derivation(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<ComposedConfig, ComposeError> {
    let strings =
        library.strings.get(&derivation.strings).cloned().ok_or_else(|| ComposeError::Invalid(format!("unknown strings pack `{}`", derivation.strings)))?;

    let mut document = Value::Object(serde_json::Map::new());
    let mut dice_mode = DiceMode::Normal;
    let mut sbr_escorts_interceptors = false;

    for step in &derivation.layers {
        match step {
            GameConfigLayerStep::GameConfigLayerComponent(step) => {
                validate_component_id(&step.component)?;
                let component = library.component(&step.component).ok_or_else(|| ComposeError::Invalid(format!("unknown component `{}`", step.component)))?;
                merge_component_json(&mut document, component).map_err(|errors| ComposeError::Invalid(format_validate_errors(&errors)))?;
            }
            GameConfigLayerStep::GameConfigLayerOptionalRules(step) => {
                if let Some(mode) = step.optional_rules.dice_mode.clone() {
                    dice_mode = mode;
                }
                if let Some(flag) = step.optional_rules.sbr_escorts_interceptors {
                    sbr_escorts_interceptors = flag;
                }
            }
        }
    }

    if document.get("overlays").is_some() || document.pointer("/ruleset/overlays").is_some() {
        return Err(ComposeError::Invalid("composed document must not contain overlays".into()));
    }
    if document.get("optional_rules").is_some() || document.pointer("/ruleset/optional_rules").is_some() {
        return Err(ComposeError::Invalid("composed document must not contain optional_rules".into()));
    }

    let file: openapi_gen::RulesetFile = serde_json::from_value(document.clone())?;
    let loaded = LoadedRuleset::from_openapi(file, strings).map_err(|errors| ComposeError::Load(RulesetLoadError::Invalid(errors)))?;

    Ok(ComposedConfig {
        loaded,
        document,
        dice_mode,
        sbr_escorts_interceptors,
    })
}

/// Convenience: load the library from `config_dir`.
pub fn load_library(config_dir: &Path) -> Result<ComponentLibrary, ComposeError> {
    ComponentLibrary::load_library(config_dir)
}

fn validate_component_id(id: &str) -> Result<(), ComposeError> {
    if id.is_empty() {
        return Err(ComposeError::Invalid("component id must not be empty".into()));
    }
    if id.contains('\\') {
        return Err(ComposeError::Invalid(format!("component id `{id}` must use `/` separators")));
    }
    let path = PathBuf::from(id);
    if path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_))) {
        return Err(ComposeError::Invalid(format!("component id `{id}` must be a relative path without `..`")));
    }
    if id.ends_with(".json") {
        return Err(ComposeError::Invalid(format!("component id `{id}` must not include a `.json` suffix")));
    }
    Ok(())
}

fn format_validate_errors(errors: &[ValidateError]) -> String {
    errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn config_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")
    }

    #[test]
    fn default_1942_profile_matches_stripped_monolith() {
        let library = load_library(&config_dir()).expect("library");
        let derivation = expand_profile(&library, "1942", &BTreeMap::new()).expect("expand");
        let composed = compose_derivation(&library, &derivation).expect("compose");

        let expected: Value = serde_json::from_str(include_str!("../../../config/components/1942/base.json")).expect("base");
        assert_eq!(composed.document, expected);
        assert_eq!(composed.dice_mode, DiceMode::Normal);
        assert!(!composed.sbr_escorts_interceptors);
    }

    #[test]
    fn compose_larry_harris_and_turkish_straits() {
        let library = load_library(&config_dir()).expect("library");
        let selections = BTreeMap::from([
            ("initial_setup".to_string(), "larry_harris".to_string()),
            ("turkish_straits".to_string(), "on".to_string()),
        ]);
        let derivation = expand_profile(&library, "1942", &selections).expect("expand");
        let composed = compose_derivation(&library, &derivation).expect("compose");

        assert!(composed.document["ruleset"]["board"]["canals"].get("turkish_straits").is_some());
        assert!(composed.document["ruleset"]["unit_setup"].get("13").is_none());
        assert_ne!(
            composed.document["ruleset"]["unit_setup"]["4"],
            serde_json::from_str::<Value>(include_str!("../../../config/components/1942/base.json")).unwrap()["ruleset"]["unit_setup"]["4"]
        );
    }
}

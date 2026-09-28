//! Compose a [`GameConfigDerivation`] into a [`LoadedRuleset`] plus behavioral flags.
//!
//! Library layout under a config dir:
//! - `components/**/*.json` — partial game-config documents (optional `catalogs` / `ruleset`)
//! - `profiles/*.json` — named menus that expand into derivations
//! - `strings/*.json` — catalog string packs selected by derivation `strings` id

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::domain::api::loaded::{LoadedRuleset, RulesetLoadError};
use crate::domain::api::openapi_gen::{
    DiceMode, GameConfigDerivation, GameConfigLayer, GameConfigLayerComponent, GameConfigLayerOptionalRules, GameConfigOptionalRules,
};
use crate::domain::api::overlay::merge_component_json;
use crate::domain::catalog::CatalogStrings;
use crate::domain::ruleset::ValidateError;

/// Result of composing a [`GameConfigDerivation`].
#[derive(Clone, Debug)]
pub struct ComposedConfig {
    pub loaded: LoadedRuleset,
    pub dice_mode: DiceMode,
    pub sbr_escorts_interceptors: bool,
}

/// In-memory component / profile / strings library loaded from a config directory.
#[derive(Clone, Debug)]
pub struct ComponentLibrary {
    config_dir: PathBuf,
    components: BTreeMap<String, Value>,
    profiles: BTreeMap<String, ProfileFile>,
    strings: BTreeMap<String, CatalogStrings>,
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
    OptionalRules { optional_rules: GameConfigOptionalRules },
}

#[derive(Clone, Debug, Deserialize)]
struct ProfileOption {
    default: String,
    choices: BTreeMap<String, Option<ChoiceStep>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum ChoiceStep {
    Component { component: String },
    OptionalRules { optional_rules: GameConfigOptionalRules },
}

#[derive(Debug)]
pub enum ComposeError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Invalid(String),
    Load(RulesetLoadError),
    Validate(Vec<ValidateError>),
}

impl fmt::Display for ComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ComposeError::Io(err) => write!(f, "failed to read game config: {err}"),
            ComposeError::Json(err) => write!(f, "failed to parse game config JSON: {err}"),
            ComposeError::Invalid(msg) => write!(f, "{msg}"),
            ComposeError::Load(err) => write!(f, "{err}"),
            ComposeError::Validate(errors) => {
                write!(f, "composed game config failed validation ({} errors)", errors.len())?;
                for err in errors {
                    write!(f, "\n  - {err}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ComposeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ComposeError::Io(err) => Some(err),
            ComposeError::Json(err) => Some(err),
            ComposeError::Load(err) => Some(err),
            ComposeError::Invalid(_) | ComposeError::Validate(_) => None,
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

/// Load `components/`, `profiles/`, and `strings/` under `config_dir`.
pub fn load_library(config_dir: &Path) -> Result<ComponentLibrary, ComposeError> {
    let components_dir = config_dir.join("components");
    let profiles_dir = config_dir.join("profiles");
    let strings_dir = config_dir.join("strings");

    let mut components = BTreeMap::new();
    if components_dir.is_dir() {
        load_components_dir(&components_dir, &components_dir, &mut components)?;
    }

    let mut profiles = BTreeMap::new();
    if profiles_dir.is_dir() {
        for entry in fs::read_dir(&profiles_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let text = fs::read_to_string(&path)?;
            let profile: ProfileFile = serde_json::from_str(&text)?;
            if profiles.insert(profile.id.clone(), profile).is_some() {
                return Err(ComposeError::Invalid(format!("duplicate profile id in {}", path.display())));
            }
        }
    }

    let mut strings = BTreeMap::new();
    if strings_dir.is_dir() {
        for entry in fs::read_dir(&strings_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| ComposeError::Invalid(format!("invalid strings file name: {}", path.display())))?
                .to_string();
            let pack = CatalogStrings::from_json_path(&path).map_err(|err| ComposeError::Invalid(err.to_string()))?;
            if strings.insert(id, pack).is_some() {
                return Err(ComposeError::Invalid(format!("duplicate strings id in {}", path.display())));
            }
        }
    }

    Ok(ComponentLibrary {
        config_dir: config_dir.to_path_buf(),
        components,
        profiles,
        strings,
    })
}

fn load_components_dir(root: &Path, dir: &Path, out: &mut BTreeMap<String, Value>) -> Result<(), ComposeError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            load_components_dir(root, &path, out)?;
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let rel = path.strip_prefix(root).map_err(|_| ComposeError::Invalid(format!("component path escapes root: {}", path.display())))?;
        let id =
            rel.with_extension("").to_str().ok_or_else(|| ComposeError::Invalid(format!("non-utf8 component path: {}", path.display())))?.replace('\\', "/");
        validate_component_id(&id)?;
        let text = fs::read_to_string(&path)?;
        let value: Value = serde_json::from_str(&text)?;
        if out.insert(id.clone(), value).is_some() {
            return Err(ComposeError::Invalid(format!("duplicate component id `{id}`")));
        }
    }
    Ok(())
}

fn validate_component_id(id: &str) -> Result<(), ComposeError> {
    if id.is_empty() {
        return Err(ComposeError::Invalid("component id must not be empty".into()));
    }
    if id.contains("..") || id.starts_with('/') || id.contains('\\') || id.ends_with(".json") {
        return Err(ComposeError::Invalid(format!("invalid component id `{id}`")));
    }
    if id.split('/').any(|part| part.is_empty()) {
        return Err(ComposeError::Invalid(format!("invalid component id `{id}`")));
    }
    Ok(())
}

/// Expand a profile plus choice map into a [`GameConfigDerivation`].
///
/// Missing selections use each option's `default`. A null choice appends nothing.
pub fn expand_profile(library: &ComponentLibrary, profile_id: &str, selections: &BTreeMap<String, String>) -> Result<GameConfigDerivation, ComposeError> {
    let profile = library
        .profiles
        .get(profile_id)
        .ok_or_else(|| ComposeError::Invalid(format!("unknown profile `{profile_id}` (config dir {})", library.config_dir.display())))?;

    let mut layers = Vec::new();
    for layer in &profile.layers {
        match layer {
            ProfileLayer::Component { component } => {
                validate_component_id(component)?;
                layers.push(GameConfigLayer::GameConfigLayerComponent(GameConfigLayerComponent {
                    component: component.clone(),
                }));
            }
            ProfileLayer::OptionalRules { optional_rules } => {
                layers.push(GameConfigLayer::GameConfigLayerOptionalRules(GameConfigLayerOptionalRules {
                    optional_rules: optional_rules.clone(),
                }));
            }
            ProfileLayer::Slot { slot } => {
                let option =
                    profile.options.get(slot).ok_or_else(|| ComposeError::Invalid(format!("unknown profile slot `{slot}` in profile `{profile_id}`")))?;
                let choice_id = selections.get(slot).cloned().unwrap_or_else(|| option.default.clone());
                let Some(choice) = option.choices.get(&choice_id) else {
                    return Err(ComposeError::Invalid(format!(
                        "unknown choice `{choice_id}` for slot `{slot}` in profile `{profile_id}`"
                    )));
                };
                if let Some(step) = choice {
                    layers.push(choice_step_to_layer(step)?);
                }
            }
        }
    }

    Ok(GameConfigDerivation {
        strings: profile.strings.clone(),
        layers,
    })
}

fn choice_step_to_layer(step: &ChoiceStep) -> Result<GameConfigLayer, ComposeError> {
    match step {
        ChoiceStep::Component { component } => {
            validate_component_id(component)?;
            Ok(GameConfigLayer::GameConfigLayerComponent(GameConfigLayerComponent {
                component: component.clone(),
            }))
        }
        ChoiceStep::OptionalRules { optional_rules } => Ok(GameConfigLayer::GameConfigLayerOptionalRules(GameConfigLayerOptionalRules {
            optional_rules: optional_rules.clone(),
        })),
    }
}

/// Walk derivation layers left to right, then parse/validate via [`LoadedRuleset`].
pub fn compose_derivation(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<ComposedConfig, ComposeError> {
    let (doc, dice_mode, sbr_escorts_interceptors) = merge_derivation_document(library, derivation)?;
    let strings =
        library.strings.get(&derivation.strings).cloned().ok_or_else(|| ComposeError::Invalid(format!("unknown strings pack `{}`", derivation.strings)))?;
    let json = serde_json::to_vec(&doc)?;
    let loaded = LoadedRuleset::from_json_slice_with_strings_and_choices(&json, strings, &BTreeMap::new())?;
    Ok(ComposedConfig {
        loaded,
        dice_mode,
        sbr_escorts_interceptors,
    })
}

fn merge_derivation_document(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<(Value, DiceMode, bool), ComposeError> {
    let mut doc = Value::Object(serde_json::Map::new());
    let mut dice_mode = DiceMode::Normal;
    let mut sbr_escorts_interceptors = false;

    for layer in &derivation.layers {
        match layer {
            GameConfigLayer::GameConfigLayerComponent(step) => {
                validate_component_id(&step.component)?;
                let component =
                    library.components.get(&step.component).ok_or_else(|| ComposeError::Invalid(format!("unknown component `{}`", step.component)))?;
                merge_component_json(&mut doc, component).map_err(ComposeError::Validate)?;
            }
            GameConfigLayer::GameConfigLayerOptionalRules(step) => {
                if let Some(mode) = step.optional_rules.dice_mode.clone() {
                    dice_mode = mode;
                }
                if let Some(flag) = step.optional_rules.sbr_escorts_interceptors {
                    sbr_escorts_interceptors = flag;
                }
            }
        }
    }

    Ok((doc, dice_mode, sbr_escorts_interceptors))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::catalog::{AllianceId, TerritoryId};

    fn config_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")
    }

    #[test]
    fn default_1942_profile_matches_monolith_without_overlay_tables() {
        let library = load_library(&config_dir()).expect("load library");
        let derivation = expand_profile(&library, "1942", &BTreeMap::new()).expect("expand");
        assert_eq!(derivation.strings, "aa_1942.en");
        assert_eq!(derivation.layers.len(), 1);
        assert!(matches!(
            &derivation.layers[0],
            GameConfigLayer::GameConfigLayerComponent(c) if c.component == "1942/base"
        ));

        let (doc, dice_mode, sbr) = merge_derivation_document(&library, &derivation).expect("merge");
        assert_eq!(dice_mode, DiceMode::Normal);
        assert!(!sbr);

        let monolith_text = fs::read_to_string(config_dir().join("aa_1942.json")).expect("read monolith");
        let mut expected: Value = serde_json::from_str(&monolith_text).expect("parse monolith");
        expected["ruleset"].as_object_mut().expect("ruleset").remove("overlays");
        expected["ruleset"].as_object_mut().expect("ruleset").remove("optional_rules");
        assert_eq!(doc, expected);

        let composed = compose_derivation(&library, &derivation).expect("compose");
        let monolith = LoadedRuleset::from_json_path(config_dir().join("aa_1942.json")).expect("load monolith");
        let composed_json = serde_json::to_value(composed.loaded.to_file()).expect("serialize composed");
        let monolith_json = serde_json::to_value(monolith.to_file()).expect("serialize monolith");
        assert_eq!(composed_json, monolith_json);
        assert_eq!(composed.dice_mode, DiceMode::Normal);
        assert!(!composed.sbr_escorts_interceptors);
    }

    #[test]
    fn compose_larry_harris_and_turkish_straits() {
        let library = load_library(&config_dir()).expect("load library");
        let selections = BTreeMap::from([
            ("initial_setup".to_string(), "larry_harris".to_string()),
            ("turkish_straits".to_string(), "on".to_string()),
        ]);
        let derivation = expand_profile(&library, "1942", &selections).expect("expand");
        assert_eq!(derivation.layers.len(), 3);

        let composed = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(composed.loaded.name, "Axis & Allies 1942 Second Edition (Turkish Straits)");
        assert!(composed.loaded.canals().iter().any(|c| c.id == "turkish_straits"));

        // Larry Harris clears territory 13 in the overlay.
        assert!(!composed.loaded.unit_setup.contains_key(&TerritoryId::new(13)));

        // Spot-check a replaced sea-zone stack from larry_harris (territory 4).
        let stacks = composed.loaded.unit_setup.get(&TerritoryId::new(4)).expect("territory 4 setup");
        assert!(!stacks.is_empty());
    }

    #[test]
    fn expand_low_luck_and_sbr_flags() {
        let library = load_library(&config_dir()).expect("load library");
        let selections = BTreeMap::from([("dice_mode".to_string(), "LowLuck".to_string()), ("sbr_escorts".to_string(), "on".to_string())]);
        let derivation = expand_profile(&library, "1942", &selections).expect("expand");
        let composed = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(composed.dice_mode, DiceMode::LowLuck);
        assert!(composed.sbr_escorts_interceptors);
        assert_eq!(composed.loaded.victory_cities_to_win.get(&AllianceId::from_index(0)).copied(), Some(9));
    }

    #[test]
    fn rejects_unknown_profile_slot_and_choice() {
        let library = load_library(&config_dir()).expect("load library");
        let err = expand_profile(&library, "missing", &BTreeMap::new()).expect_err("unknown profile");
        assert!(err.to_string().contains("unknown profile"));

        let err = expand_profile(&library, "1942", &BTreeMap::from([("initial_setup".to_string(), "nope".to_string())])).expect_err("unknown choice");
        assert!(err.to_string().contains("unknown choice"));
    }

    #[test]
    fn rejects_component_id_escape() {
        assert!(validate_component_id("../secret").is_err());
        assert!(validate_component_id("1942/base.json").is_err());
        assert!(validate_component_id("1942/base").is_ok());
    }
}

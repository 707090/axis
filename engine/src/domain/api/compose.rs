//! Load component / profile libraries and expand profiles into derivations.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::domain::api::openapi_gen::{
    DiceMode, GameConfigDerivation, GameConfigDerivationLayer, GameConfigLayerComponent, GameConfigLayerOptionalRules, GameConfigLayerOptionalRulesFlags,
    RulesetFile,
};
use crate::domain::api::overlay::merge_overlay_json;
use crate::domain::api::{LoadedRuleset, RulesetLoadError};
use crate::domain::catalog::CatalogStrings;
use crate::domain::game_options::GameOptions;
use crate::domain::ruleset::ValidateError;

/// On-disk profile document under `engine/config/profiles/`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProfileDocument {
    pub id: String,
    pub name: String,
    pub strings: String,
    pub layers: Vec<ProfileLayer>,
    pub options: BTreeMap<String, ProfileOption>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ProfileLayer {
    Component { component: String },
    Slot { slot: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProfileOption {
    pub default: String,
    pub choices: BTreeMap<String, Option<ProfileChoiceStep>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ProfileChoiceStep {
    Component { component: String },
    OptionalRules { optional_rules: GameConfigLayerOptionalRulesFlags },
}

/// Loaded components, profiles, and string packs from a config directory.
#[derive(Clone, Debug, Default)]
pub struct ComponentLibrary {
    components: BTreeMap<String, Value>,
    profiles: BTreeMap<String, ProfileDocument>,
    strings: BTreeMap<String, CatalogStrings>,
}

/// Result of composing a [`GameConfigDerivation`].
#[derive(Clone, Debug)]
pub struct ComposedConfig {
    pub loaded: LoadedRuleset,
    pub dice_mode: DiceMode,
    pub sbr_escorts_interceptors: bool,
}

impl ComposedConfig {
    pub fn game_options(&self) -> GameOptions {
        GameOptions {
            optional_rule_choices: BTreeMap::new(),
            dice_mode: self.dice_mode.clone(),
            sbr_escorts_interceptors: self.sbr_escorts_interceptors,
        }
    }
}

#[derive(Debug)]
pub enum ComposeError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Invalid(String),
    Load(RulesetLoadError),
    Validate(Vec<ValidateError>),
}

impl std::fmt::Display for ComposeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ComposeError::Io(err) => write!(f, "{err}"),
            ComposeError::Json(err) => write!(f, "{err}"),
            ComposeError::Invalid(msg) => write!(f, "{msg}"),
            ComposeError::Load(err) => write!(f, "{err}"),
            ComposeError::Validate(errors) => {
                write!(f, "compose validation failed ({} errors)", errors.len())?;
                for err in errors {
                    write!(f, "\n  - {err}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ComposeError {}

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
    pub fn profiles(&self) -> impl Iterator<Item = &ProfileDocument> {
        self.profiles.values()
    }

    pub fn profile(&self, id: &str) -> Option<&ProfileDocument> {
        self.profiles.get(id)
    }

    pub fn insert_profile(&mut self, profile: ProfileDocument) {
        self.profiles.insert(profile.id.clone(), profile);
    }

    pub fn insert_component(&mut self, id: impl Into<String>, doc: Value) {
        self.components.insert(id.into(), doc);
    }

    pub fn insert_strings(&mut self, id: impl Into<String>, strings: CatalogStrings) {
        self.strings.insert(id.into(), strings);
    }
}

/// Load `components/**/*.json`, `profiles/*.json`, and `strings/*.json` from `config_dir`.
pub fn load_library(config_dir: &Path) -> Result<ComponentLibrary, ComposeError> {
    let mut library = ComponentLibrary::default();

    let components_dir = config_dir.join("components");
    if components_dir.is_dir() {
        for path in walk_json_files(&components_dir)? {
            let rel = path
                .strip_prefix(&components_dir)
                .map_err(|_| ComposeError::Invalid(format!("component path escapes {}: {}", components_dir.display(), path.display())))?;
            let id = rel.with_extension("").to_string_lossy().replace('\\', "/");
            if id.contains("..") {
                return Err(ComposeError::Invalid(format!("invalid component id {id}")));
            }
            let doc: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
            if let Some(obj) = doc.as_object() {
                if let Some(ruleset) = obj.get("ruleset").and_then(Value::as_object) {
                    if ruleset.contains_key("overlays") || ruleset.contains_key("optional_rules") {
                        return Err(ComposeError::Invalid(format!(
                            "component {id} must not contain ruleset.overlays or ruleset.optional_rules"
                        )));
                    }
                }
            }
            library.components.insert(id, doc);
        }
    }

    let profiles_dir = config_dir.join("profiles");
    if profiles_dir.is_dir() {
        for path in walk_json_files(&profiles_dir)? {
            let profile: ProfileDocument = serde_json::from_str(&fs::read_to_string(&path)?)?;
            library.profiles.insert(profile.id.clone(), profile);
        }
    }

    let strings_dir = config_dir.join("strings");
    if strings_dir.is_dir() {
        for path in walk_json_files(&strings_dir)? {
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| ComposeError::Invalid(format!("bad strings file name {}", path.display())))?
                .to_string();
            let strings = CatalogStrings::from_json(&fs::read_to_string(&path)?).map_err(|err| ComposeError::Invalid(err.to_string()))?;
            library.strings.insert(id, strings);
        }
    }

    Ok(library)
}

fn walk_json_files(dir: &Path) -> Result<Vec<PathBuf>, ComposeError> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in fs::read_dir(&current)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("json") {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Expand a profile plus selections into a [`GameConfigDerivation`].
pub fn expand_profile(library: &ComponentLibrary, profile_id: &str, selections: &BTreeMap<String, String>) -> Result<GameConfigDerivation, ComposeError> {
    let profile = library.profiles.get(profile_id).ok_or_else(|| ComposeError::Invalid(format!("unknown profile {profile_id:?}")))?;

    for (option_id, choice_id) in selections {
        let Some(option) = profile.options.get(option_id) else {
            return Err(ComposeError::Invalid(format!("unknown option {option_id:?} on profile {profile_id}")));
        };
        if !option.choices.contains_key(choice_id) {
            return Err(ComposeError::Invalid(format!(
                "unknown choice {choice_id:?} for option {option_id} on profile {profile_id}"
            )));
        }
    }

    let mut layers = Vec::new();
    for layer in &profile.layers {
        match layer {
            ProfileLayer::Component { component } => {
                layers.push(GameConfigDerivationLayer::GameConfigLayerComponent(GameConfigLayerComponent {
                    component: component.clone(),
                }));
            }
            ProfileLayer::Slot { slot } => {
                let option =
                    profile.options.get(slot).ok_or_else(|| ComposeError::Invalid(format!("profile {profile_id} layer references unknown slot {slot:?}")))?;
                let choice_id = selections.get(slot).cloned().unwrap_or_else(|| option.default.clone());
                let Some(choice) = option.choices.get(&choice_id) else {
                    return Err(ComposeError::Invalid(format!(
                        "unknown choice {choice_id:?} for option {slot} on profile {profile_id}"
                    )));
                };
                match choice {
                    None => {}
                    Some(ProfileChoiceStep::Component { component }) => {
                        layers.push(GameConfigDerivationLayer::GameConfigLayerComponent(GameConfigLayerComponent {
                            component: component.clone(),
                        }));
                    }
                    Some(ProfileChoiceStep::OptionalRules { optional_rules }) => {
                        layers.push(GameConfigDerivationLayer::GameConfigLayerOptionalRules(GameConfigLayerOptionalRules {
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

/// Compose a derivation into a loaded ruleset plus behavioral flags.
pub fn compose_derivation(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<ComposedConfig, ComposeError> {
    let strings =
        library.strings.get(&derivation.strings).cloned().ok_or_else(|| ComposeError::Invalid(format!("unknown strings pack {:?}", derivation.strings)))?;

    let mut doc = Value::Object(Map::new());
    let mut dice_mode = DiceMode::Normal;
    let mut sbr_escorts_interceptors = false;

    for layer in &derivation.layers {
        match layer {
            GameConfigDerivationLayer::GameConfigLayerComponent(step) => {
                let component =
                    library.components.get(&step.component).ok_or_else(|| ComposeError::Invalid(format!("unknown component {:?}", step.component)))?;
                merge_component_into_doc(&mut doc, component)?;
            }
            GameConfigDerivationLayer::GameConfigLayerOptionalRules(step) => {
                if let Some(mode) = step.optional_rules.dice_mode.clone() {
                    dice_mode = mode;
                }
                if let Some(flag) = step.optional_rules.sbr_escorts_interceptors {
                    sbr_escorts_interceptors = flag;
                }
            }
        }
    }

    let file: RulesetFile =
        serde_json::from_value(doc.clone()).map_err(|err| ComposeError::Invalid(format!("composed document is not a RulesetFile: {err}")))?;
    let mut strings = strings;
    retain_strings_for_catalogs(&mut strings, &file.catalogs);
    let loaded = LoadedRuleset::from_openapi(file, strings).map_err(ComposeError::Validate)?;
    Ok(ComposedConfig {
        loaded,
        dice_mode,
        sbr_escorts_interceptors,
    })
}

fn retain_strings_for_catalogs(strings: &mut CatalogStrings, catalogs: &crate::domain::api::openapi_gen::Catalogs) {
    let alliance_keys: std::collections::BTreeSet<_> = catalogs.alliances.additional_properties.keys().cloned().collect();
    let power_keys: std::collections::BTreeSet<_> = catalogs.powers.additional_properties.keys().cloned().collect();
    let unit_keys: std::collections::BTreeSet<_> = catalogs.units.additional_properties.keys().cloned().collect();
    let territory_keys: std::collections::BTreeSet<_> = catalogs.territories.additional_properties.keys().cloned().collect();
    let structure_keys: std::collections::BTreeSet<_> = catalogs.structures.additional_properties.keys().cloned().collect();
    strings.catalogs.alliances.additional_properties.retain(|k, _| alliance_keys.contains(k));
    strings.catalogs.powers.additional_properties.retain(|k, _| power_keys.contains(k));
    strings.catalogs.units.additional_properties.retain(|k, _| unit_keys.contains(k));
    strings.catalogs.territories.additional_properties.retain(|k, _| territory_keys.contains(k));
    strings.catalogs.structures.additional_properties.retain(|k, _| structure_keys.contains(k));
}

fn merge_component_into_doc(doc: &mut Value, component: &Value) -> Result<(), ComposeError> {
    let Some(component_obj) = component.as_object() else {
        return Err(ComposeError::Invalid("component must be an object".into()));
    };
    if component_obj.keys().any(|k| k != "catalogs" && k != "ruleset") {
        return Err(ComposeError::Invalid("component may only contain catalogs and/or ruleset".into()));
    }

    let root = doc.as_object_mut().expect("doc object");
    let mut catalogs = root.remove("catalogs");

    if let Some(component_catalogs) = component_obj.get("catalogs") {
        let target = catalogs.get_or_insert_with(|| Value::Object(Map::new()));
        deep_merge_objects_public(target, component_catalogs)?;
    }

    if let Some(component_ruleset) = component_obj.get("ruleset") {
        if let Some(ruleset_obj) = component_ruleset.as_object() {
            if ruleset_obj.contains_key("overlays") || ruleset_obj.contains_key("optional_rules") {
                return Err(ComposeError::Invalid(
                    "component must not contain ruleset.overlays or ruleset.optional_rules".into(),
                ));
            }
        }
        let ruleset = root.entry("ruleset".to_string()).or_insert_with(|| Value::Object(Map::new()));
        let ruleset_obj = ruleset.as_object_mut().expect("ruleset object");
        merge_overlay_json(ruleset_obj, component_ruleset, &mut catalogs).map_err(ComposeError::Validate)?;
    }

    if let Some(catalogs) = catalogs {
        root.insert("catalogs".to_string(), catalogs);
    }
    Ok(())
}

fn deep_merge_objects_public(target: &mut Value, overlay: &Value) -> Result<(), ComposeError> {
    let Some(overlay_obj) = overlay.as_object() else {
        return Err(ComposeError::Invalid("expected object for deep merge".into()));
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let target_obj = target.as_object_mut().expect("object");
    for (key, value) in overlay_obj {
        if value.is_object() {
            let entry = target_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
            deep_merge_objects_public(entry, value)?;
        } else {
            target_obj.insert(key.clone(), value.clone());
        }
    }
    Ok(())
}

/// Lobby-facing summary of a profile (choice ids only).
pub fn profile_summary(profile: &ProfileDocument) -> (String, String, Vec<(String, String, Vec<String>)>) {
    let mut options = Vec::new();
    // Preserve option order from the profile layers when possible, then remaining keys.
    let mut seen = std::collections::BTreeSet::new();
    for layer in &profile.layers {
        if let ProfileLayer::Slot { slot } = layer {
            if let Some(option) = profile.options.get(slot) {
                let choices: Vec<String> = option.choices.keys().cloned().collect();
                options.push((slot.clone(), option.default.clone(), choices));
                seen.insert(slot.clone());
            }
        }
    }
    for (id, option) in &profile.options {
        if seen.contains(id) {
            continue;
        }
        let choices: Vec<String> = option.choices.keys().cloned().collect();
        options.push((id.clone(), option.default.clone(), choices));
    }
    (profile.id.clone(), profile.name.clone(), options)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn config_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")
    }

    #[test]
    fn expand_1942_default_omits_optional_components() {
        let library = load_library(&config_dir()).expect("load");
        let derivation = expand_profile(&library, "1942", &BTreeMap::new()).expect("expand");
        assert_eq!(derivation.strings, "aa_1942.en");
        let components: Vec<&str> = derivation
            .layers
            .iter()
            .filter_map(|layer| match layer {
                GameConfigDerivationLayer::GameConfigLayerComponent(step) => Some(step.component.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(components, vec!["1942/base"]);
    }

    #[test]
    fn expand_1942_larry_harris_includes_component() {
        let library = load_library(&config_dir()).expect("load");
        let selections = BTreeMap::from([("initial_setup".to_string(), "larry_harris".to_string())]);
        let derivation = expand_profile(&library, "1942", &selections).expect("expand");
        let components: Vec<&str> = derivation
            .layers
            .iter()
            .filter_map(|layer| match layer {
                GameConfigDerivationLayer::GameConfigLayerComponent(step) => Some(step.component.as_str()),
                _ => None,
            })
            .collect();
        assert!(components.contains(&"1942/larry_harris"));
        assert!(components.contains(&"1942/base"));
    }

    #[test]
    fn compose_default_1942_matches_monolith_without_overlay_tables() {
        let library = load_library(&config_dir()).expect("load");
        let derivation = expand_profile(&library, "1942", &BTreeMap::new()).expect("expand");
        let composed = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(composed.dice_mode, DiceMode::Normal);
        assert!(!composed.sbr_escorts_interceptors);

        let monolith: Value = serde_json::from_str(&fs::read_to_string(config_dir().join("aa_1942.json")).unwrap()).unwrap();
        let mut expected = monolith.clone();
        if let Some(ruleset) = expected.get_mut("ruleset").and_then(Value::as_object_mut) {
            ruleset.remove("overlays");
            ruleset.remove("optional_rules");
        }
        let expected_file: RulesetFile = serde_json::from_value(expected).unwrap();
        let expected_strings = library.strings.get("aa_1942.en").unwrap().clone();
        let expected_loaded = LoadedRuleset::from_openapi(expected_file, expected_strings).unwrap();
        assert_eq!(composed.loaded.name, expected_loaded.name);
        assert_eq!(composed.loaded.catalogs.powers.len(), expected_loaded.catalogs.powers.len());
    }
}

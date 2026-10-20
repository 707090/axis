//! Load an on-disk game-config library (`components/` + `profiles/`) into a [`ComponentLibrary`].
//!
//! The engine compose path accepts any preloaded [`ComponentLibrary`]; this module is the filesystem
//! adapter so hosts (`axis-server`, `axis-cli`, …) can supply libraries built differently.

use std::fs;
use std::path::{Path, PathBuf};

use axis_engine::domain::api::compose::{ComponentLibrary, ComposeError};
use axis_engine::domain::api::openapi_gen::GameConfigProfile;
use serde_json::Value;

/// Load `components/` and `profiles/` under `config_dir` into an in-memory [`ComponentLibrary`].
pub fn load_library(config_dir: &Path) -> Result<ComponentLibrary, ComposeError> {
    let mut library = ComponentLibrary::default();
    let components_dir = config_dir.join("components");
    if components_dir.is_dir() {
        load_components_dir(&components_dir, &components_dir, &mut library)?;
    }
    load_profiles_into(&config_dir.join("profiles"), &mut library)?;
    Ok(library)
}

fn load_profiles_into(profiles_dir: &Path, library: &mut ComponentLibrary) -> Result<(), ComposeError> {
    if !profiles_dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(profiles_dir).map_err(|err| ComposeError::Invalid(format!("failed to read game config: {err}")))? {
        let entry = entry.map_err(|err| ComposeError::Invalid(format!("failed to read game config: {err}")))?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|err| ComposeError::Invalid(format!("failed to read {}: {err}", path.display())))?;
        let profile: GameConfigProfile = serde_json::from_str(&text)?;
        library.insert_profile(profile)?;
    }
    Ok(())
}

fn load_components_dir(root: &Path, dir: &Path, library: &mut ComponentLibrary) -> Result<(), ComposeError> {
    for entry in fs::read_dir(dir).map_err(|err| ComposeError::Invalid(format!("failed to read game config: {err}")))? {
        let entry = entry.map_err(|err| ComposeError::Invalid(format!("failed to read game config: {err}")))?;
        let path = entry.path();
        if path.is_dir() {
            load_components_dir(root, &path, library)?;
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let rel = path.strip_prefix(root).map_err(|_| ComposeError::Invalid(format!("component path escapes root: {}", path.display())))?;
        let id =
            rel.with_extension("").to_str().ok_or_else(|| ComposeError::Invalid(format!("non-utf8 component path: {}", path.display())))?.replace('\\', "/");
        let text = fs::read_to_string(&path).map_err(|err| ComposeError::Invalid(format!("failed to read {}: {err}", path.display())))?;
        let value: Value = serde_json::from_str(&text)?;
        library.insert_component(id, value)?;
    }
    Ok(())
}

/// Resolve `AXIS_CONFIG_DIR` or the workspace `config/` directory next to this crate.
///
/// Relative `AXIS_CONFIG_DIR` values are resolved against the process cwd, the workspace root
/// (parent of the `axis-store` crate), and the store package root — same search order as
/// `cli/build.rs`.
pub fn resolve_config_dir() -> PathBuf {
    if let Some(raw) = std::env::var_os("AXIS_CONFIG_DIR") {
        let raw = raw.to_string_lossy();
        return resolve_config_path(raw.as_ref()).unwrap_or_else(|err| panic!("AXIS_CONFIG_DIR={raw}: {err}"));
    }
    let default = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../config");
    default.canonicalize().unwrap_or(default)
}

fn resolve_config_path(raw: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        return if path.exists() {
            Ok(path)
        } else {
            Err(format!("path does not exist: {}", path.display()))
        };
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent().map(Path::to_path_buf).unwrap_or_else(|| manifest_dir.clone());
    let candidates = [PathBuf::from(raw), workspace_root.join(raw), manifest_dir.join(raw)];
    for candidate in &candidates {
        if candidate.exists() {
            return Ok(candidate.canonicalize().unwrap_or_else(|_| candidate.clone()));
        }
    }
    Err(format!("path not found (tried cwd, workspace root, package root): {raw}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use serde_json::json;

    #[test]
    fn load_library_reads_test_config_components_and_profiles() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../test_config");
        let library = load_library(&dir).expect("load test_config");
        assert!(library.profile("tiny").is_some(), "expected tiny profile");
        let derivation = axis_engine::domain::api::compose::expand_profile(&library, "tiny", &Default::default()).expect("expand tiny");
        let file = axis_engine::domain::api::compose::compose_derivation(&library, &derivation).expect("compose tiny");
        assert_eq!(file.name, "tiny");
        assert!(!file.rules.powers.additional_properties.is_empty());
    }

    #[test]
    fn insert_component_builds_library_without_filesystem() {
        let mut library = ComponentLibrary::default();
        let document: Value = serde_json::from_str(include_str!("../../test_config/components/tiny/base.json")).expect("tiny/base");
        library.insert_component("tiny/base", document).expect("insert");
        let derivation = axis_engine::domain::api::openapi_gen::GameConfigDerivation {
            layers: vec![axis_engine::domain::api::openapi_gen::GameConfigDerivationLayer::GameConfigLayerReference(
                axis_engine::domain::api::openapi_gen::GameConfigLayerReference { component: "tiny/base".into() },
            )],
        };
        let file = axis_engine::domain::api::compose::compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(file.name, "tiny");
        assert!(!file.rules.powers.additional_properties.is_empty());
    }

    #[test]
    fn compose_1942_minor_major_replaces_single_ic() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../config");
        let library = load_library(&dir).expect("load config");

        let standard = axis_engine::domain::api::compose::compose_derivation(
            &library,
            &axis_engine::domain::api::compose::expand_profile(&library, "1942", &Default::default()).expect("expand standard"),
        )
        .expect("compose standard");
        assert_eq!(standard.rules.structures.additional_properties.len(), 1);
        assert_eq!(standard.rules.structures.additional_properties["0"].cost, 15);
        assert!(standard.rules.techs.additional_properties.contains_key("7"));

        let derivation =
            axis_engine::domain::api::compose::expand_profile(&library, "1942", &BTreeMap::from([("industrial_complexes".into(), "minor_major".into())]))
                .expect("expand minor_major");
        let file = axis_engine::domain::api::compose::compose_derivation(&library, &derivation).expect("compose minor_major");
        assert_eq!(file.name, "Axis & Allies 1942 Second Edition (Minor/Major IC)");
        assert_eq!(
            serde_json::to_value(&file.rules.structures.additional_properties).expect("structures"),
            json!({
                "0": {
                    "cost": 12,
                    "abilities": [
                        {"ability": "Mobilize", "cap": {"constant": 3}},
                        {"ability": "BombingTarget", "max_damage": {"constant": 6}, "source": ["StrategicBombing"]}
                    ]
                },
                "1": {
                    "cost": 30,
                    "abilities": [
                        {"ability": "Mobilize", "cap": {"constant": 10}},
                        {"ability": "BombingTarget", "max_damage": {"constant": 20}, "source": ["StrategicBombing"]}
                    ]
                }
            })
        );
        assert_eq!(file.setup.structures.additional_properties["112"].structure, 0);
        assert_eq!(file.setup.structures.additional_properties["90"].structure, 1);
        let en = file.strings.as_ref().expect("strings").additional_properties.get("en").expect("en");
        assert_eq!(en.catalogs.structures.additional_properties["0"].name, "Minor Industrial Complex");
        assert_eq!(en.catalogs.structures.additional_properties["1"].name, "Major Industrial Complex");
        assert_eq!(en.catalogs.techs.additional_properties["7"].name, "Increased Factory Production");
        assert!(file.rules.techs.additional_properties.contains_key("7"));
        assert!(file.geometry.as_ref().expect("geometry").structures.additional_properties.contains_key("1"));
    }

    #[test]
    fn compose_1942_mechanized_infantry_adds_unit_and_tech() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../config");
        let library = load_library(&dir).expect("load config");

        let off = axis_engine::domain::api::compose::compose_derivation(
            &library,
            &axis_engine::domain::api::compose::expand_profile(&library, "1942", &Default::default()).expect("expand off"),
        )
        .expect("compose off");
        assert!(!off.rules.units.additional_properties.contains_key("12"));
        assert!(!off.rules.techs.additional_properties.contains_key("11"));

        let derivation = axis_engine::domain::api::compose::expand_profile(&library, "1942", &BTreeMap::from([("mechanized_infantry".into(), "on".into())]))
            .expect("expand on");
        let file = axis_engine::domain::api::compose::compose_derivation(&library, &derivation).expect("compose on");
        assert_eq!(file.name, "Axis & Allies 1942 Second Edition (Mechanized Infantry)");
        assert!(file.rules.units.additional_properties.contains_key("12"));
        assert!(file.rules.techs.additional_properties.contains_key("11"));
        assert!(file.rules.techs.additional_properties.contains_key("7"));
        let mech = &file.rules.units.additional_properties["12"];
        assert_eq!(mech.stats.attack, 1);
        assert_eq!(mech.stats.movement, 2);
        assert_eq!(mech.abilities.len(), 1);
        assert_eq!(mech.abilities[0].requires_tech, Some(11));
        let tank = &file.rules.units.additional_properties["2"];
        assert!(tank.abilities.iter().any(|a| a.requires_tech == Some(11)));
        let artillery = &file.rules.units.additional_properties["1"];
        let support = artillery.abilities.iter().find(|a| a.requires_tech.is_none()).expect("artillery support");
        match &support.ability {
            axis_engine::domain::api::openapi_gen::UnitAbilityBase::UnitAbilitySupport(s) => match &s.targets {
                axis_engine::domain::api::openapi_gen::UnitFilter::UnitFilterInclude(inc) => {
                    assert!(inc.include.contains(&0) && inc.include.contains(&12));
                }
                _ => panic!("expected Include filter"),
            },
            _ => panic!("expected Support"),
        }
        let en = file.strings.as_ref().expect("strings").additional_properties.get("en").expect("en");
        assert_eq!(en.catalogs.units.additional_properties["12"].name, "Mechanized Infantry");
        assert_eq!(en.catalogs.techs.additional_properties["11"].name, "Improved Mechanized Infantry");
        assert!(file.geometry.as_ref().expect("geometry").units.additional_properties.contains_key("12"));
        file.validate().expect("1942+mech validates");
    }
}

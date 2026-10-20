//! Patch generated catalog types with engine traits (Copy, Eq, Ord, Hash).
//!
//! openapi-to-rust omits these on wire models; the server uses catalog types as
//! runtime values in BTreeMaps, error payloads, and borrowed action enums.
//! Remove when the generator can emit catalog trait sets from OpenAPI extensions.

use std::fs;
use std::path::Path;

const COPY_ORD_HASH_ENUMS: &[&str] = &[
    "UnitDomain",
    "HitConstraint",
    "UnitAbilityTag",
    "UnitAbilityImmunityAbility",
    "UnitAbilityCargoAbility",
    "UnitAbilityBombardAbility",
    "UnitAbilitySupportAbility",
    "UnitAbilitySupportStat",
    "UnitAbilityStatAdjustmentAbility",
    "StructureAbilityMobilizeAbility",
    "StructureAbilityBombingTargetAbility",
    "StructureAbilityRocketLaunchAbility",
    "BombingTargetSource",
    "StructureCapIpc",
    "TerritoryTrait",
    "TerritoryKind",
    "ResearchStep",
    "MoveActionTravelKind",
    "MoveActionLoadKind",
    "MoveActionUnloadKind",
];

const EQ_UNTAGGED_ENUMS: &[&str] = &["Territory", "UnitAbilityBase", "UnitFilter", "StructureAbility", "StructureCap", "MoveAction"];

const EQ_STRUCTS: &[&str] = &[
    "Unit",
    "Structure",
    "Alliance",
    "Tech",
    "Power",
    "CombatStats",
    "LandTerritory",
    "SeaTerritory",
    "TerritoryLand",
    "TerritorySea",
    "UnitAbility",
    "UnitAbilityCargo",
    "UnitAbilityBombard",
    "UnitAbilityImmunity",
    "UnitAbilitySupport",
    "UnitAbilityStatAdjustment",
    "UnitAbilityStatAdjustmentStats",
    "UnitAbilityTagged",
    "StructureAbilityMobilize",
    "StructureAbilityBombingTarget",
    "StructureAbilityRocketLaunch",
    "StructureCapConstant",
    "StructurePlacement",
    "CargoSlot",
    "CargoLayout",
    "UnitFilterInclude",
    "UnitFilterExclude",
    "AbilityState",
    "UnitStack",
    "UnitMove",
    "MoveActionTravel",
    "MoveActionLoad",
    "MoveActionUnload",
];
const PARTIAL_EQ_ONLY_STRUCTS: &[&str] = &[];

const COPY_EQ_STRUCTS: &[&str] = &["CombatStats", "UnitAbilityStatAdjustmentStats", "StructureCapConstant"];

pub fn patch_catalog_traits(types_path: &Path) {
    let source = fs::read_to_string(types_path).unwrap_or_else(|err| panic!("read {}: {err}", types_path.display()));
    let patched = apply_patch(&source);
    if patched != source {
        fs::write(types_path, patched).unwrap_or_else(|err| panic!("write {}: {err}", types_path.display()));
    }
}

fn type_name<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(keyword)?;
    Some(rest.split_whitespace().next()?)
}

fn apply_patch(source: &str) -> String {
    let mut lines: Vec<String> = source.lines().map(str::to_string).collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].as_str();
        if let Some(name) = type_name(line, "pub enum ") {
            if COPY_ORD_HASH_ENUMS.contains(&name) {
                if let Some(derive_idx) = find_derive_index(&lines, i) {
                    lines[derive_idx] = augment_enum_derive(&lines[derive_idx]);
                }
            } else if EQ_UNTAGGED_ENUMS.contains(&name) {
                if let Some(derive_idx) = find_derive_index(&lines, i) {
                    lines[derive_idx] = augment_eq_enum_derive(&lines[derive_idx]);
                }
            }
        } else if let Some(name) = type_name(line, "pub struct ") {
            if EQ_STRUCTS.contains(&name) {
                if let Some(derive_idx) = find_derive_index(&lines, i) {
                    lines[derive_idx] = augment_struct_derive(&lines[derive_idx], COPY_EQ_STRUCTS.contains(&name));
                }
            } else if PARTIAL_EQ_ONLY_STRUCTS.contains(&name) {
                if let Some(derive_idx) = find_derive_index(&lines, i) {
                    lines[derive_idx] = augment_partial_eq_struct_derive(&lines[derive_idx]);
                }
            }
        }
        i += 1;
    }
    lines.join("\n") + "\n"
}

fn find_derive_index(lines: &[String], type_index: usize) -> Option<usize> {
    (0..type_index).rev().find(|&idx| lines[idx].starts_with("#[derive("))
}

fn augment_enum_derive(line: &str) -> String {
    if !line.starts_with("#[derive(") || line.contains(" Copy,") {
        return line.to_string();
    }
    line.replace(
        "#[derive(Debug, Clone, PartialEq, Eq,",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash,",
    )
}

fn augment_eq_enum_derive(line: &str) -> String {
    if !line.starts_with("#[derive(") || line.contains(" PartialEq,") {
        return line.to_string();
    }
    line.replace("#[derive(Debug, Clone,", "#[derive(Debug, Clone, PartialEq, Eq,")
}

fn augment_partial_eq_struct_derive(line: &str) -> String {
    if !line.starts_with("#[derive(") || line.contains(" PartialEq,") {
        return line.to_string();
    }
    line.replace("#[derive(Debug, Clone,", "#[derive(Debug, Clone, PartialEq,")
}

fn augment_struct_derive(line: &str, copy: bool) -> String {
    if !line.starts_with("#[derive(") || line.contains(" PartialEq,") {
        return line.to_string();
    }
    if copy {
        return line.replace("#[derive(Debug, Clone,", "#[derive(Debug, Clone, Copy, PartialEq, Eq,");
    }
    line.replace("#[derive(Debug, Clone,", "#[derive(Debug, Clone, PartialEq, Eq,")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_enum_name_with_brace() {
        let input = "#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Default)]\npub enum UnitDomain {\n";
        let out = apply_patch(input);
        assert!(out.contains("Copy, PartialEq, Eq, PartialOrd, Ord, Hash,"));
    }

    #[test]
    fn adds_eq_to_catalog_structs() {
        let input = "#[derive(Debug, Clone, Deserialize, Serialize)]\npub struct Unit {\n";
        let out = apply_patch(input);
        assert!(out.contains("#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]"));
    }

    #[test]
    fn adds_copy_eq_to_combat_stats() {
        let input = "#[derive(Debug, Clone, Deserialize, Serialize)]\npub struct CombatStats {\n";
        let out = apply_patch(input);
        assert!(out.contains("Copy, PartialEq, Eq,"));
    }
}

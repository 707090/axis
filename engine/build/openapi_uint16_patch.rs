//! Temporary patch: map OpenAPI `format: uint16` to Rust `u16`.
//!
//! openapi-to-rust 0.13 falls through unknown integer formats (including the
//! registered `uint16`) to `i64`. Once the crate emits `u16` natively, this
//! module becomes a no-op — delete the `patch_uint16_fallbacks` call from
//! `build.rs` and remove this file.

use std::fs;
use std::path::Path;

const UINT16_ALIASES: &[&str] = &["TerritoryId", "PowerId", "UnitId", "AllianceId", "StructureId", "TechId"];

/// Inline / container fields that are `format: uint16` in the OpenAPI spec.
const UINT16_FIELD_REPLACEMENTS: &[(&str, &str)] = &[
    ("pub count: i64,", "pub count: u16,"),
    ("pub fuel: i64,", "pub fuel: u16,"),
    ("pub starting_ipc: i64,", "pub starting_ipc: u16,"),
    ("pub ipc_value: i64,", "pub ipc_value: u16,"),
    ("pub attack: i64,", "pub attack: u16,"),
    ("pub defense: i64,", "pub defense: u16,"),
    ("pub movement: i64,", "pub movement: u16,"),
    ("pub cost: i64,", "pub cost: u16,"),
    ("pub aaa_fire: i64,", "pub aaa_fire: u16,"),
    ("pub sbr_attack: i64,", "pub sbr_attack: u16,"),
    ("pub sbr_defense: i64,", "pub sbr_defense: u16,"),
    ("pub damage: i64,", "pub damage: u16,"),
    ("pub capacity: i64,", "pub capacity: u16,"),
    ("pub capacity_per_supporter: i64,", "pub capacity_per_supporter: u16,"),
    ("pub bonus: i64,", "pub bonus: u16,"),
    ("pub total: i64,", "pub total: u16,"),
    ("pub min: i64,", "pub min: u16,"),
    ("pub max: i64,", "pub max: u16,"),
    ("pub hops: i64,", "pub hops: u16,"),
    ("pub movement_limit: i64,", "pub movement_limit: u16,"),
    ("pub need: i64,", "pub need: u16,"),
    ("pub have: i64,", "pub have: u16,"),
    ("pub remaining: i64,", "pub remaining: u16,"),
    ("pub arriving: i64,", "pub arriving: u16,"),
    ("pub selected: i64,", "pub selected: u16,"),
    ("pub cap: i64,", "pub cap: u16,"),
    ("pub constant: i64,", "pub constant: u16,"),
    ("pub dice_count: i64,", "pub dice_count: u16,"),
    ("pub dice_cost: i64,", "pub dice_cost: u16,"),
    ("pub success_threshold: i64,", "pub success_threshold: u16,"),
    ("pub chart: i64,", "pub chart: u16,"),
    ("pub n_charts: i64,", "pub n_charts: u16,"),
    ("std::collections::BTreeMap<String, i64>", "std::collections::BTreeMap<String, u16>"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchOutcome {
    /// Rewrote i64 fallthroughs to u16.
    Applied,
    /// Generator already emitted u16; printed a cargo warning to remove this patch.
    AlreadyNative,
}

pub fn patch_uint16_fallbacks(types_path: &Path) -> PatchOutcome {
    let source = fs::read_to_string(types_path).unwrap_or_else(|err| panic!("read {}: {err}", types_path.display()));

    if already_native_uint16(&source) {
        println!(
            "cargo:warning=openapi-to-rust already emits u16 for uint16; \
             remove build/openapi_uint16_patch.rs"
        );
        return PatchOutcome::AlreadyNative;
    }

    let patched = apply_patch(&source);
    if patched == source {
        panic!(
            "uint16 patch found no i64 aliases to rewrite in {}; \
             expected TerritoryId/PowerId/UnitId/AllianceId = i64 until openapi-to-rust supports uint16",
            types_path.display()
        );
    }

    fs::write(types_path, patched).unwrap_or_else(|err| panic!("write {}: {err}", types_path.display()));
    PatchOutcome::Applied
}

fn already_native_uint16(source: &str) -> bool {
    UINT16_ALIASES.iter().all(|name| source.contains(&format!("pub type {name} = u16;")))
        && UINT16_ALIASES.iter().all(|name| !source.contains(&format!("pub type {name} = i64;")))
}

fn apply_patch(source: &str) -> String {
    let mut out = source.to_string();

    for name in UINT16_ALIASES {
        out = out.replace(&format!("pub type {name} = i64;"), &format!("pub type {name} = u16;"));
    }

    for (from, to) in UINT16_FIELD_REPLACEMENTS {
        out = out.replace(from, to);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_types_path(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).expect("time").as_nanos();
        std::env::temp_dir().join(format!("axis-uint16-patch-{label}-{nanos}.rs"))
    }

    #[test]
    fn rewrites_aliases_and_uint16_fields() {
        let input = r#"pub type TerritoryId = i64;
pub type PowerId = i64;
pub type UnitId = i64;
pub type AllianceId = i64;
pub type StructureId = i64;
pub type TechId = i64;
    pub count: i64,
    pub fuel: i64,
    pub history_len: i64,
    pub starting_ipc: i64,
    pub ipc_value: i64,
    pub attack: i64,
    pub defense: i64,
    pub movement: i64,
    pub cost: i64,
    pub aaa_fire: i64,
    pub sbr_attack: i64,
    pub sbr_defense: i64,
    pub damage: i64,
    pub capacity: i64,
    pub capacity_per_supporter: i64,
    pub bonus: i64,
    pub total: i64,
    pub min: i64,
    pub max: i64,
    pub constant: i64,
    pub dice_count: i64,
    pub dice_cost: i64,
    pub success_threshold: i64,
    pub chart: i64,
    pub n_charts: i64,
    pub additional_properties: std::collections::BTreeMap<String, i64>,
"#;
        let out = apply_patch(input);
        assert!(out.contains("pub type TerritoryId = u16;"));
        assert!(out.contains("pub type AllianceId = u16;"));
        assert!(out.contains("pub type StructureId = u16;"));
        assert!(out.contains("pub type TechId = u16;"));
        assert!(out.contains("pub count: u16,"));
        assert!(out.contains("pub fuel: u16,"));
        assert!(out.contains("pub starting_ipc: u16,"));
        assert!(out.contains("pub ipc_value: u16,"));
        assert!(out.contains("pub attack: u16,"));
        assert!(out.contains("pub aaa_fire: u16,"));
        assert!(out.contains("pub sbr_attack: u16,"));
        assert!(out.contains("pub sbr_defense: u16,"));
        assert!(out.contains("pub damage: u16,"));
        assert!(out.contains("pub capacity: u16,"));
        assert!(out.contains("pub capacity_per_supporter: u16,"));
        assert!(out.contains("pub bonus: u16,"));
        assert!(out.contains("pub total: u16,"));
        assert!(out.contains("pub min: u16,"));
        assert!(out.contains("pub max: u16,"));
        assert!(out.contains("pub constant: u16,"));
        assert!(out.contains("pub dice_count: u16,"));
        assert!(out.contains("pub dice_cost: u16,"));
        assert!(out.contains("pub success_threshold: u16,"));
        assert!(out.contains("pub chart: u16,"));
        assert!(out.contains("pub n_charts: u16,"));
        assert!(out.contains("pub history_len: i64,"));
        assert!(out.contains("BTreeMap<String, u16>"));
        assert!(already_native_uint16(&out));
    }

    #[test]
    fn already_native_u16_is_noop_with_warning_outcome() {
        let native = r#"pub type TerritoryId = u16;
pub type PowerId = u16;
pub type UnitId = u16;
pub type AllianceId = u16;
pub type StructureId = u16;
pub type TechId = u16;
    pub count: u16,
"#;
        let path = temp_types_path("native");
        fs::write(&path, native).expect("write temp types");

        let outcome = patch_uint16_fallbacks(&path);
        assert_eq!(outcome, PatchOutcome::AlreadyNative);

        let after = fs::read_to_string(&path).expect("read temp types");
        assert_eq!(after, native, "native u16 types.rs must be left unchanged");

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn applied_outcome_rewrites_file() {
        let input = r#"pub type TerritoryId = i64;
pub type PowerId = i64;
pub type UnitId = i64;
pub type AllianceId = i64;
pub type StructureId = i64;
pub type TechId = i64;
    pub count: i64,
"#;
        let path = temp_types_path("applied");
        fs::write(&path, input).expect("write temp types");

        let outcome = patch_uint16_fallbacks(&path);
        assert_eq!(outcome, PatchOutcome::Applied);

        let after = fs::read_to_string(&path).expect("read temp types");
        assert!(after.contains("pub type TerritoryId = u16;"));
        assert!(after.contains("pub count: u16,"));
        assert!(!after.contains("= i64;"));

        let _ = fs::remove_file(&path);
    }
}

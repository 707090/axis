//! Patch empty OpenAPI objects that openapi-to-rust emits as `serde_json::Value`.
//!
//! Catalog entries with no fields yet (Alliance, SeaTerritory after names moved to
//! the strings pack) should be empty structs so constructors and equality stay typed.

use std::fs;
use std::path::Path;

const EMPTY_STRUCT_ALIASES: &[(&str, &str)] = &[
    (
        "///Alliance catalog entry (display name lives in the strings pack).\npub type Alliance = serde_json::Value;",
        "///Alliance catalog entry (display name lives in the strings pack).\n#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Default)]\npub struct Alliance {}",
    ),
    (
        "///Sea territory catalog entry (display name lives in the strings pack).\npub type SeaTerritory = serde_json::Value;",
        "///Sea territory catalog entry (display name lives in the strings pack).\n#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Default)]\npub struct SeaTerritory {}",
    ),
    (
        "///Technology catalog entry (display name lives in the strings pack).\npub type Tech = serde_json::Value;",
        "///Technology catalog entry (display name lives in the strings pack).\n#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Default)]\npub struct Tech {}",
    ),
];

pub fn patch_empty_catalog_structs(types_path: &Path) {
    let source = fs::read_to_string(types_path).unwrap_or_else(|err| panic!("read {}: {err}", types_path.display()));
    let mut patched = source.clone();
    for (from, to) in EMPTY_STRUCT_ALIASES {
        if !patched.contains(from) {
            if patched.contains(&format!("pub struct {} {{}}", struct_name(from))) {
                continue;
            }
            panic!(
                "empty-catalog-struct patch missing expected alias in {}: {}",
                types_path.display(),
                from.lines().last().unwrap_or(from)
            );
        }
        patched = patched.replace(from, to);
    }
    if patched != source {
        fs::write(types_path, patched).unwrap_or_else(|err| panic!("write {}: {err}", types_path.display()));
    }
}

fn struct_name(from: &str) -> &str {
    if from.contains("Alliance") {
        "Alliance"
    } else if from.contains("Tech") {
        "Tech"
    } else {
        "SeaTerritory"
    }
}

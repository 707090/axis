//! Patch: flatten `GameConfigOptionalRules.sbr_escorts_interceptors` to `bool`.
//!
//! OpenAPI marks the flag optional with `default: false`, but openapi-to-rust
//! 0.13 still emits `Option<bool>`. Rewrite to `bool` with `#[serde(default)]`
//! so omitted / null-absent JSON deserializes as `false`.

use std::fs;
use std::path::Path;

const FROM: &str = r#"    ///When true, fighter escorts and interceptors participate in SBR.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sbr_escorts_interceptors: Option<bool>,"#;

const TO: &str = r#"    ///When true, fighter escorts and interceptors participate in SBR.
    #[serde(default)]
    pub sbr_escorts_interceptors: bool,"#;

pub fn patch_optional_rules_bool(types_path: &Path) {
    let source = fs::read_to_string(types_path).unwrap_or_else(|err| panic!("read {}: {err}", types_path.display()));

    if source.contains("pub sbr_escorts_interceptors: bool,") {
        // Already patched or native.
        return;
    }

    if !source.contains(FROM) {
        panic!(
            "optional-rules bool patch found no Option<bool> sbr_escorts_interceptors in {}; \
             update engine/build/openapi_optional_rules_bool_patch.rs",
            types_path.display()
        );
    }

    let patched = source.replace(FROM, TO);
    fs::write(types_path, patched).unwrap_or_else(|err| panic!("write {}: {err}", types_path.display()));
}

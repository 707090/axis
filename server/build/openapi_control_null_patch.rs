//! Temporary patch: nullable `PowerId` array items → `Vec<Option<PowerId>>`.
//!
//! openapi-to-rust 0.13 applies `oneOf`/`anyOf` + `null` as `Option<T>` only at
//! **object property** level. Array *items* with the same pattern unwrap to `T`,
//! so `GameState.control` becomes `Vec<PowerId>` and cannot represent sea/null
//! control. REMOVE when the generator maps nullable array items to `Option`.

use std::fs;
use std::path::Path;

const CONTROL_FIELD: &str = "pub control: Vec<PowerId>,";
const CONTROL_FIELD_NULLABLE: &str = "pub control: Vec<Option<PowerId>>,";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchOutcome {
    Applied,
    /// Generator already emitted `Vec<Option<PowerId>>`; printed a cargo warning.
    AlreadyNative,
}

pub fn patch_control_nullable_items(types_path: &Path) -> PatchOutcome {
    let source = fs::read_to_string(types_path)
        .unwrap_or_else(|err| panic!("read {}: {err}", types_path.display()));

    if source.contains(CONTROL_FIELD_NULLABLE) {
        println!(
            "cargo:warning=openapi-to-rust already emits Option for nullable control items; \
             remove build/openapi_control_null_patch.rs"
        );
        return PatchOutcome::AlreadyNative;
    }

    if !source.contains(CONTROL_FIELD) {
        panic!(
            "control null patch expected `{CONTROL_FIELD}` in {}; \
             OpenAPI GameState.control items must be oneOf [null, PowerId]",
            types_path.display()
        );
    }

    let patched = source.replacen(CONTROL_FIELD, CONTROL_FIELD_NULLABLE, 1);
    fs::write(types_path, patched)
        .unwrap_or_else(|err| panic!("write {}: {err}", types_path.display()));
    PatchOutcome::Applied
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_types_path(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        std::env::temp_dir()
            .join(format!("axis-control-null-patch-{label}-{nanos}.rs"))
    }

    #[test]
    fn rewrites_control_vec_to_option() {
        let input = "pub struct GameState {\n    pub control: Vec<PowerId>,\n}\n";
        let path = temp_types_path("applied");
        fs::write(&path, input).expect("write");

        assert_eq!(
            patch_control_nullable_items(&path),
            PatchOutcome::Applied
        );
        let after = fs::read_to_string(&path).expect("read");
        assert!(after.contains(CONTROL_FIELD_NULLABLE));
        assert!(!after.contains(CONTROL_FIELD));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn already_native_is_noop() {
        let native = "pub control: Vec<Option<PowerId>>,\n";
        let path = temp_types_path("native");
        fs::write(&path, native).expect("write");

        assert_eq!(
            patch_control_nullable_items(&path),
            PatchOutcome::AlreadyNative
        );
        assert_eq!(fs::read_to_string(&path).expect("read"), native);
        let _ = fs::remove_file(&path);
    }
}

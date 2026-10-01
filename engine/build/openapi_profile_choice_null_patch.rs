//! Patch: nullable profile option choices in map values.
//!
//! OpenAPI documents `GameConfigProfileOptionChoice` as `null | layer reference |
//! inline layer`, but openapi-to-rust 0.13 drops the null branch when that
//! schema is used as `additionalProperties`, emitting
//! `BTreeMap<String, GameConfigProfileOptionChoice>`. Wrap values in `Option`
//! so JSON null deserializes as `None`.

use std::fs;
use std::path::Path;

const FROM: &str = "std::collections::BTreeMap<\n        String,\n        GameConfigProfileOptionChoice,\n    >";
const TO: &str = "std::collections::BTreeMap<\n        String,\n        Option<GameConfigProfileOptionChoice>,\n    >";

/// Compact form if the generator emits a single-line BTreeMap.
const FROM_ONE_LINE: &str = "std::collections::BTreeMap<String, GameConfigProfileOptionChoice>";
const TO_ONE_LINE: &str = "std::collections::BTreeMap<String, Option<GameConfigProfileOptionChoice>>";

pub fn patch_profile_choice_null(types_path: &Path) {
    let source = fs::read_to_string(types_path).unwrap_or_else(|err| panic!("read {}: {err}", types_path.display()));

    if source.contains("Option<GameConfigProfileOptionChoice>") {
        // Already patched or native.
        return;
    }

    let patched = if source.contains(FROM) {
        source.replace(FROM, TO)
    } else if source.contains(FROM_ONE_LINE) {
        source.replace(FROM_ONE_LINE, TO_ONE_LINE)
    } else {
        panic!(
            "profile choice null patch found no GameConfigProfileOptionChoice map in {}; \
             update engine/build/openapi_profile_choice_null_patch.rs",
            types_path.display()
        );
    };

    fs::write(types_path, patched).unwrap_or_else(|err| panic!("write {}: {err}", types_path.display()));
}

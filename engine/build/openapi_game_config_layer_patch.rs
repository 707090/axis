//! Patch: `deny_unknown_fields` on `GameConfigLayer`.
//!
//! OpenAPI marks the partial (`name` / `rules` / `setup` / `geometry` /
//! `strings`) with `additionalProperties: false`, but openapi-to-rust does not
//! emit `#[serde(deny_unknown_fields)]`. Without it, untagged oneOfs that
//! include `GameConfigLayer` accept `{slot}` / `{component}` as empty layers.
//! Deny unknown keys so reference/slot variants stay distinct and on-disk
//! components reject stray top-level fields.

use std::fs;
use std::path::Path;

const FROM: &str = "#[derive(Debug, Clone, Deserialize, Serialize, Default)]\npub struct GameConfigLayer {";
const TO: &str = "#[derive(Debug, Clone, Deserialize, Serialize, Default)]\n#[serde(deny_unknown_fields)]\npub struct GameConfigLayer {";

pub fn patch_game_config_layer_deny_unknown(types_path: &Path) {
    let source = fs::read_to_string(types_path).unwrap_or_else(|err| panic!("read {}: {err}", types_path.display()));

    if source.contains("#[serde(deny_unknown_fields)]\npub struct GameConfigLayer {") {
        return;
    }

    if !source.contains(FROM) {
        panic!(
            "GameConfigLayer deny_unknown_fields patch found no matching derive+struct in {}; \
             update engine/build/openapi_game_config_layer_patch.rs",
            types_path.display()
        );
    }

    let patched = source.replace(FROM, TO);
    fs::write(types_path, patched).unwrap_or_else(|err| panic!("write {}: {err}", types_path.display()));
}

//! Scratch scenario derivation: 1942 base + geometry (on-disk layers only).

#[path = "../../src/config_library.rs"]
mod config_library;

use axis_engine::domain::api::compose::ComponentLibrary;
use axis_engine::domain::api::openapi_gen::{GameConfigDerivation, GameConfigLayer};
use config_library::{load_library, resolve_config_dir};

pub fn get_derivation() -> (GameConfigDerivation, ComponentLibrary) {
    let config_dir = resolve_config_dir();
    let library = load_library(&config_dir).unwrap_or_else(|err| panic!("load_library({}): {err}", config_dir.display()));
    let derivation = GameConfigDerivation {
        layers: vec![
            GameConfigLayer { component: "1942/base".into() },
            GameConfigLayer {
                component: "1942/geometry".into(),
            },
        ],
    };
    (derivation, library)
}

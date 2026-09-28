//! Live vs wire-reconstructed `mobilization_sites` parity.

use axis_engine::domain::api::convert::{game_state_from_openapi, game_state_to_openapi};
use axis_engine::domain::api::loaded::EngineGameConfig;
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::mobilization_sites;

#[test]
fn mobilization_sites_survive_wire_round_trip() {
    let loaded = EngineGameConfig::example_tiny();
    let catalogs = &loaded.catalogs;
    let ruleset = loaded.ruleset();
    let state = GameState::from_loaded(catalogs, &ruleset);

    let live = mobilization_sites(&state, &ruleset.board);
    assert!(!live.is_empty(), "example_tiny should expose at least one mobilization site");

    let wire = game_state_to_openapi(catalogs, &state).expect("encode");
    let restored = game_state_from_openapi(catalogs, &wire).expect("decode");
    assert_eq!(
        mobilization_sites(&restored, &ruleset.board),
        live,
        "reconstructed state must recompute the same mobilization_sites"
    );
}

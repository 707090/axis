//! Live vs wire-reconstructed `mobilization_sites` parity.

use axis_engine::domain::api::convert::{game_state_from_openapi, game_state_to_openapi};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::MobilizationSite;

#[test]
fn mobilization_sites_survive_wire_round_trip() {
    let game_config = GameConfig::example_tiny();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let state = GameState::from_game_config(rules.clone(), &game_config.setup);

    let live = MobilizationSite::all_mobilization_sites(&state, &rules.board);
    assert!(!live.is_empty(), "example_tiny should expose at least one mobilization site");

    let wire = game_state_to_openapi(&rules, &state).expect("encode");
    let restored = game_state_from_openapi(&rules, &wire).expect("decode");
    assert_eq!(
        MobilizationSite::all_mobilization_sites(&restored, &rules.board),
        live,
        "reconstructed state must recompute the same mobilization_sites"
    );
}

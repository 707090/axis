//! Play-trace helpers for [`super::Game::play_wire`] action boundaries.

use crate::domain::api::openapi_gen;

pub(super) fn wire_action_kind(wire: &openapi_gen::PhaseAction) -> String {
    serde_json::to_value(wire).ok().and_then(|value| value.get("kind").and_then(|kind| kind.as_str()).map(str::to_owned)).unwrap_or_else(|| "?".to_owned())
}

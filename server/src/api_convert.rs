//! Convert between generated OpenAPI models and engine wire DTOs.
//!
//! Both sides share the same internally tagged JSON shape (OpenAPI is the contract);
//! conversion is a serde round-trip so we do not duplicate mapping logic.

use crate::openapi_gen;
use crate::{GameStateIds, PhaseActionIds, Session};

#[derive(Debug)]
pub struct ConvertError(String);

impl std::fmt::Display for ConvertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConvertError {}

fn round_trip<T, U>(value: &T, context: &str) -> Result<U, ConvertError>
where
    T: serde::Serialize,
    U: serde::de::DeserializeOwned,
{
    let json = serde_json::to_value(value).map_err(|err| {
        ConvertError(format!("serialize {context} for OpenAPI conversion: {err}"))
    })?;
    serde_json::from_value(json).map_err(|err| {
        ConvertError(format!("deserialize {context} for OpenAPI conversion: {err}"))
    })
}

pub fn phase_action_to_engine(
    action: &openapi_gen::PhaseAction,
) -> Result<PhaseActionIds, ConvertError> {
    round_trip(action, "PhaseAction")
}

pub fn game_state_to_openapi(
    state: &GameStateIds,
) -> Result<openapi_gen::GameState, ConvertError> {
    round_trip(state, "GameState")
}

pub fn game_response(
    id: uuid::Uuid,
    session: &Session<'_>,
) -> Result<openapi_gen::GameResponse, ConvertError> {
    let state = GameStateIds::from_state(session.ruleset, &session.state);
    Ok(openapi_gen::GameResponse {
        id,
        state: game_state_to_openapi(&state)?,
        history_len: i64::try_from(session.history.len()).map_err(|_| {
            ConvertError("history_len exceeds i64".into())
        })?,
    })
}

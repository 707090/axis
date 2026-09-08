//! Canonical signing message for seat-authorized phase actions (no crypto).

use crate::domain::api::openapi_gen::PhaseAction;

/// Domain-separated prefix for action signing messages.
pub const ACTION_SIGNING_PREFIX: &[u8] = b"axis-action-v1";

/// Build the exact byte string that must be Ed25519-signed for `playAction`.
///
/// Layout: `axis-action-v1` NUL `game_id` NUL `history_len` (decimal) NUL `serde_json(action)`.
pub fn action_signing_message(game_id: &str, history_len: u64, action: &PhaseAction) -> Result<Vec<u8>, serde_json::Error> {
    let action_json = serde_json::to_vec(action)?;
    let history = history_len.to_string();
    let mut msg = Vec::with_capacity(ACTION_SIGNING_PREFIX.len() + 1 + game_id.len() + 1 + history.len() + 1 + action_json.len());
    msg.extend_from_slice(ACTION_SIGNING_PREFIX);
    msg.push(0);
    msg.extend_from_slice(game_id.as_bytes());
    msg.push(0);
    msg.extend_from_slice(history.as_bytes());
    msg.push(0);
    msg.extend_from_slice(&action_json);
    Ok(msg)
}

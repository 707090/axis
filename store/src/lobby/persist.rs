//! Lobby blob keys and load/save helpers on top of [`GameStore`](crate::GameStore).

use uuid::Uuid;

use super::types::{PersistedPlayer, PersistedSession};
use crate::GameStore;

pub const PLAYER_PREFIX: &str = "lobby/players/";
pub const ROOM_PREFIX: &str = "lobby/rooms/";
pub const SESSION_PREFIX: &str = "lobby/sessions/";

pub fn player_blob_key(id: Uuid) -> String {
    format!("{PLAYER_PREFIX}{id}.json")
}

pub fn room_blob_key(id: Uuid) -> String {
    format!("{ROOM_PREFIX}{id}.json")
}

pub fn session_blob_key(id: Uuid) -> String {
    format!("{SESSION_PREFIX}{id}.json")
}

pub fn uuid_from_prefixed_json_key(key: &str, prefix: &str) -> Option<Uuid> {
    let stem = key.strip_prefix(prefix)?.strip_suffix(".json")?;
    Uuid::parse_str(stem).ok()
}

/// Write a player blob without going through a hot cache.
pub async fn persist_player(store: &dyn GameStore, player: &PersistedPlayer) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(player).map_err(|err| format!("failed to serialize player: {err}"))?;
    store.put_bytes(&player_blob_key(player.id), &json).await
}

/// Load a single player blob by id.
pub async fn load_player(store: &dyn GameStore, id: Uuid) -> Result<Option<PersistedPlayer>, String> {
    let Some(bytes) = store.get_bytes(&player_blob_key(id)).await? else {
        return Ok(None);
    };
    let player: PersistedPlayer = serde_json::from_slice(&bytes).map_err(|err| format!("failed to parse player {id}: {err}"))?;
    if player.id != id {
        return Err(format!("persisted player id {} does not match requested {id}", player.id));
    }
    Ok(Some(player))
}

/// Load a single player blob by display name (scans player keys). Used by axis-scenario and dev login.
pub async fn load_player_by_name(store: &dyn GameStore, name: &str) -> Result<Option<PersistedPlayer>, String> {
    for key in store.list_keys(PLAYER_PREFIX).await? {
        let Some(bytes) = store.get_bytes(&key).await? else {
            continue;
        };
        let player: PersistedPlayer = match serde_json::from_slice(&bytes) {
            Ok(player) => player,
            Err(err) => {
                tracing::warn!(error = %err, %key, "skipping unreadable player blob");
                continue;
            }
        };
        if player.name == name {
            return Ok(Some(player));
        }
    }
    Ok(None)
}

/// Drop expired session blobs so restarts do not leave stale cookies durable.
pub async fn sweep_expired_sessions(store: &dyn GameStore) -> Result<(), String> {
    for key in store.list_keys(SESSION_PREFIX).await? {
        let Some(bytes) = store.get_bytes(&key).await? else {
            continue;
        };
        let session: PersistedSession = match serde_json::from_slice(&bytes) {
            Ok(session) => session,
            Err(err) => {
                tracing::warn!(error = %err, %key, "skipping unreadable session blob");
                continue;
            }
        };
        if session.expired() {
            let _ = store.delete_bytes(&key).await;
        }
    }
    Ok(())
}

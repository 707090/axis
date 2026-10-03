//! Lobby blob keys and load/save helpers on top of [`GameStore`].

use uuid::Uuid;

use super::types::{LobbyData, PersistedPlayer, Room};
use crate::store::GameStore;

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

/// Offline / scenario helper: write a player blob without going through the hot cache.
pub async fn persist_player(store: &dyn GameStore, player: &PersistedPlayer) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(player).map_err(|err| format!("failed to serialize player: {err}"))?;
    store.put_bytes(&player_blob_key(player.id), &json).await
}

pub async fn persist_room(store: &dyn GameStore, room: &Room) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(room).map_err(|err| format!("failed to serialize room: {err}"))?;
    let id = Uuid::parse_str(&room.id).map_err(|err| format!("invalid room id: {err}"))?;
    store.put_bytes(&room_blob_key(id), &json).await
}

pub async fn delete_room(store: &dyn GameStore, id: Uuid) -> Result<(), String> {
    store.delete_bytes(&room_blob_key(id)).await
}

/// Load a single player blob by display name (scans player keys). Used by axis-scenario.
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

/// Hydrate room map + player name index. Players/sessions are loaded lazily via caches.
pub async fn load_lobby(store: &dyn GameStore) -> Result<LobbyData, String> {
    let mut data = LobbyData::default();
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
        if data.name_taken(&player.name) {
            tracing::warn!(name = %player.name, %key, "skipping player blob with duplicate name");
            continue;
        }
        data.player_ids_by_name.insert(player.name, player.id);
    }
    for key in store.list_keys(ROOM_PREFIX).await? {
        let Some(bytes) = store.get_bytes(&key).await? else {
            continue;
        };
        let room: Room = serde_json::from_slice(&bytes).map_err(|err| format!("failed to parse {key}: {err}"))?;
        let id = Uuid::parse_str(&room.id).map_err(|err| format!("invalid room id in {key}: {err}"))?;
        data.rooms.insert(id, room);
    }
    // Drop expired session blobs eagerly so restarts do not leave stale cookies durable.
    for key in store.list_keys(SESSION_PREFIX).await? {
        let Some(bytes) = store.get_bytes(&key).await? else {
            continue;
        };
        let session: super::types::PersistedSession = match serde_json::from_slice(&bytes) {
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
    Ok(data)
}

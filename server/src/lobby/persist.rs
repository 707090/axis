//! Lobby blob keys and load/save helpers on top of [`GameStore`].

use uuid::Uuid;

use super::types::{LobbyData, PersistedPlayer, Room};
use crate::store::GameStore;

pub const PLAYER_PREFIX: &str = "lobby/players/";
pub const ROOM_PREFIX: &str = "lobby/rooms/";

pub fn player_blob_key(name: &str) -> String {
    let mut encoded = String::new();
    for byte in name.as_bytes() {
        match byte {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'_' | b'.' => encoded.push(*byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    format!("{PLAYER_PREFIX}{encoded}.json")
}

pub fn room_blob_key(id: Uuid) -> String {
    format!("{ROOM_PREFIX}{id}.json")
}

pub async fn persist_player(store: &dyn GameStore, player: &PersistedPlayer) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(player).map_err(|err| format!("failed to serialize player: {err}"))?;
    store.put_bytes(&player_blob_key(&player.name), &json).await
}

pub async fn persist_room(store: &dyn GameStore, room: &Room) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(room).map_err(|err| format!("failed to serialize room: {err}"))?;
    let id = Uuid::parse_str(&room.id).map_err(|err| format!("invalid room id: {err}"))?;
    store.put_bytes(&room_blob_key(id), &json).await
}

pub async fn delete_room(store: &dyn GameStore, id: Uuid) -> Result<(), String> {
    store.delete_bytes(&room_blob_key(id)).await
}

pub async fn load_lobby(store: &dyn GameStore) -> Result<LobbyData, String> {
    let mut data = LobbyData::default();
    for key in store.list_keys(PLAYER_PREFIX).await? {
        let Some(bytes) = store.get_bytes(&key).await? else {
            continue;
        };
        let player: PersistedPlayer = serde_json::from_slice(&bytes).map_err(|err| format!("failed to parse {key}: {err}"))?;
        data.players.insert(player.name.clone(), player);
    }
    for key in store.list_keys(ROOM_PREFIX).await? {
        let Some(bytes) = store.get_bytes(&key).await? else {
            continue;
        };
        let room: Room = serde_json::from_slice(&bytes).map_err(|err| format!("failed to parse {key}: {err}"))?;
        let id = Uuid::parse_str(&room.id).map_err(|err| format!("invalid room id in {key}: {err}"))?;
        data.rooms.insert(id, room);
    }
    Ok(data)
}

//! Lobby API DTOs matching `openapi/lobby.yaml` / `openapi/schemas/lobby/`.

use serde::{Deserialize, Serialize};

pub const DEFAULT_RATING: u16 = 1000;
pub const PLAYER_NAME_MAX_CHARS: usize = 32;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ErrorBody {
    pub error: String,
}

impl ErrorBody {
    pub fn new(error: impl Into<String>) -> Self {
        Self { error: error.into() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Player {
    pub name: String,
    pub rating: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreateSessionRequest {
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RulesetSummary {
    pub id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RoomStatus {
    Open,
    Started,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoomSettings {
    pub ruleset_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoomSeat {
    pub power_id: u16,
    pub power_name: String,
    pub player_name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Room {
    pub id: String,
    pub host_name: String,
    pub status: RoomStatus,
    pub game_id: Option<String>,
    pub settings: RoomSettings,
    pub seats: Vec<RoomSeat>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreateRoomRequest {
    pub settings: RoomSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClaimSeatRequest {
    pub power_id: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct StartRoomResponse {
    pub game_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerGame {
    pub game_id: String,
    pub power_id: u16,
    pub power_name: String,
    pub ruleset_id: String,
    pub public_key: String,
    pub private_key: String,
}

/// On-disk player record: public player fields plus seat keys issued at room start.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersistedPlayer {
    pub name: String,
    pub rating: u16,
    #[serde(default)]
    pub games: Vec<PlayerGame>,
}

impl PersistedPlayer {
    pub fn new(name: String) -> Self {
        Self {
            name,
            rating: DEFAULT_RATING,
            games: Vec::new(),
        }
    }

    pub fn public(&self) -> Player {
        Player {
            name: self.name.clone(),
            rating: self.rating,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct LobbyData {
    pub players: std::collections::HashMap<String, PersistedPlayer>,
    pub rooms: std::collections::HashMap<uuid::Uuid, Room>,
}

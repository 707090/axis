//! Lobby HTTP API DTOs matching `openapi/lobby.yaml` / `openapi/schemas/lobby/`.
//!
//! Persisted lobby documents live in [`axis_store`]; this module keeps request/response types
//! and re-exports the store types lobby routes still use via `types::…`.

use serde::{Deserialize, Serialize};
use webauthn_rs::prelude::{PublicKeyCredential, RegisterPublicKeyCredential};

pub use axis_store::{
    DEFAULT_RATING, PLAYER_NAME_MAX_CHARS, PersistedPlayer, PersistedSession, Player, PlayerGame, Room, RoomSeat, RoomSettings, RoomStatus, SESSION_TTL_SECS,
};

pub const SESSION_COOKIE: &str = "axis_session";
pub const CEREMONY_COOKIE: &str = "axis_webauthn";
pub const CEREMONY_TTL_SECS: u64 = 5 * 60;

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
pub struct RegisterNameRequest {
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DevAuthStatus {
    pub enabled: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RegisterRequest {
    pub name: String,
    pub credential: RegisterPublicKeyCredential,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LoginRequest {
    pub credential: PublicKeyCredential,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProfileOption {
    pub id: String,
    pub default: String,
    pub choices: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProfileSummary {
    pub id: String,
    pub name: String,
    pub options: Vec<ProfileOption>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateRoomRequest {
    pub settings: RoomSettings,
}

#[derive(Clone, Debug, Deserialize)]
pub struct UpdateRoomSettingsRequest {
    pub selections: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClaimSeatRequest {
    pub power_id: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StartRoomResponse {
    pub game_id: String,
}

/// Server→client frame for `GET /lobby/rooms/{id}/ws`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum RoomWsMessage {
    Snapshot { room: Room },
}

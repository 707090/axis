//! Lobby API DTOs matching `openapi/lobby.yaml` / `openapi/schemas/lobby/`.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use webauthn_rs::prelude::{Passkey, PublicKeyCredential, RegisterPublicKeyCredential};

pub const DEFAULT_RATING: u16 = 1000;
pub const PLAYER_NAME_MAX_CHARS: usize = 32;
pub const SESSION_COOKIE: &str = "axis_session";
pub const CEREMONY_COOKIE: &str = "axis_webauthn";
pub const SESSION_TTL_SECS: i64 = 60 * 60 * 24 * 30;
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
pub struct Player {
    pub id: Uuid,
    pub name: String,
    pub rating: u16,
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

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RoomStatus {
    Open,
    Started,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoomSettings {
    pub profile_id: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub selections: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoomSeat {
    pub power_id: u16,
    pub power_name: String,
    /// Occupancy identity. Authorization uses this field, not [`Self::player_name`].
    pub player_id: Option<Uuid>,
    /// Display only; resolved from [`Self::player_id`] when serving clients.
    pub player_name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Room {
    pub id: String,
    /// Host identity. Authorization uses this field, not [`Self::host_name`].
    pub host_id: Uuid,
    /// Display only; resolved from [`Self::host_id`] when serving clients.
    pub host_name: String,
    pub status: RoomStatus,
    pub game_id: Option<String>,
    pub settings: RoomSettings,
    pub seats: Vec<RoomSeat>,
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

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerGame {
    pub game_id: String,
    pub power_id: u16,
    pub power_name: String,
    pub ruleset_id: String,
    pub public_key: String,
    pub private_key: String,
}

/// On-disk player record: public player fields, one passkey, and seat keys issued at room start.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedPlayer {
    pub id: Uuid,
    pub name: String,
    pub rating: u16,
    #[serde(default)]
    pub games: Vec<PlayerGame>,
    /// Present after WebAuthn registration. Tests may create players without one.
    #[serde(default)]
    pub passkey: Option<Passkey>,
}

impl PersistedPlayer {
    pub fn new(name: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            name,
            rating: DEFAULT_RATING,
            games: Vec::new(),
            passkey: None,
        }
    }

    pub fn public(&self) -> Player {
        Player {
            id: self.id,
            name: self.name.clone(),
            rating: self.rating,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedSession {
    pub id: Uuid,
    pub player_id: Uuid,
    pub expires_at_unix: i64,
}

impl PersistedSession {
    pub fn new(player_id: Uuid) -> Self {
        Self {
            id: Uuid::new_v4(),
            player_id,
            expires_at_unix: unix_now() + SESSION_TTL_SECS,
        }
    }

    pub fn expired(&self) -> bool {
        unix_now() >= self.expires_at_unix
    }
}

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

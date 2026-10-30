//! Lobby HTTP API DTOs matching `openapi/lobby.yaml` / `openapi/schemas/lobby/`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use webauthn_rs::prelude::{PublicKeyCredential, RegisterPublicKeyCredential};

use axis_store::{Room, RoomSettings};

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

#[derive(Clone, Debug, Deserialize, Default)]
pub struct StartRoomRequest {
    #[serde(default)]
    pub hotseat: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StartRoomResponse {
    pub game_id: String,
}

/// Host create body for `POST /lobby/rooms/{id}/invites`.
///
/// Untagged: Friend (has `player_id`) must be tried before Link (`power_ids` only).
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum CreateInviteRequest {
    Friend { power_ids: Vec<u16>, player_id: Uuid },
    Link { power_ids: Vec<u16> },
}

/// Create invite response (link includes one-time token).
///
/// Untagged on the wire: `{ room }` vs `{ room, link_token }`.
#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum CreateInviteResponse {
    Link { room: Room, link_token: String },
    Friend { room: Room },
}

/// Accept body for `POST /lobby/rooms/{id}/invites/accept`.
///
/// Untagged: `{ "token": "..." }` is link; `{}` is friend (session-matched).
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum AcceptInviteRequest {
    Link { token: String },
    Friend {},
}

/// Server→client frame for `GET /lobby/rooms/{id}/ws`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum RoomWsMessage {
    Snapshot { room: Room },
}

/// Account connection status on the lobby presence channel.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PresenceStatus {
    Online,
    Offline,
}

/// Server→client frame for `GET /lobby/presence/ws`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum PresenceWsMessage {
    /// `statuses` is plural: player id → status for accounts currently online.
    Snapshot {
        statuses: std::collections::BTreeMap<String, PresenceStatus>,
    },
    /// Singular `status` for one account change.
    Update { player_id: String, status: PresenceStatus },
}

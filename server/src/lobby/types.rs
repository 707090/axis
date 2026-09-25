//! Lobby API DTOs matching `openapi/lobby.yaml` / `openapi/schemas/lobby/`.

use std::collections::HashMap;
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
pub struct RulesetSummary {
    pub id: String,
    /// Categories from the loaded base ruleset JSON (`ruleset.optional_rules`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional_rules: Option<axis_engine::domain::api::openapi_gen::RulesetOverlayOptionalRules>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RoomStatus {
    Open,
    Started,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoomSettings {
    pub ruleset_id: String,
    /// Forwarded to `POST /games` as `CreateGameRequest.options` on room start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<axis_engine::domain::api::openapi_gen::GameOptions>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoomSeat {
    pub power_id: u16,
    pub power_name: String,
    pub player_name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Room {
    pub id: String,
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
    pub options: axis_engine::domain::api::openapi_gen::GameOptions,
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

#[derive(Clone, Debug, Default)]
pub struct LobbyData {
    pub players_by_id: HashMap<Uuid, PersistedPlayer>,
    pub player_ids_by_name: HashMap<String, Uuid>,
    pub rooms: HashMap<Uuid, Room>,
    pub sessions: HashMap<Uuid, PersistedSession>,
}

impl LobbyData {
    pub fn insert_player(&mut self, player: PersistedPlayer) {
        self.player_ids_by_name.insert(player.name.clone(), player.id);
        self.players_by_id.insert(player.id, player);
    }

    pub fn player_by_name(&self, name: &str) -> Option<&PersistedPlayer> {
        let id = self.player_ids_by_name.get(name)?;
        self.players_by_id.get(id)
    }

    pub fn player_by_name_mut(&mut self, name: &str) -> Option<&mut PersistedPlayer> {
        let id = *self.player_ids_by_name.get(name)?;
        self.players_by_id.get_mut(&id)
    }

    pub fn name_taken(&self, name: &str) -> bool {
        self.player_ids_by_name.contains_key(name)
    }
}

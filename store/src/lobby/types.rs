//! Persisted lobby documents (players, rooms, sessions) and shared constants.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use webauthn_rs::prelude::Passkey;

pub const DEFAULT_RATING: u16 = 1000;
pub const PLAYER_NAME_MAX_CHARS: usize = 32;
pub const SESSION_TTL_SECS: i64 = 60 * 60 * 24 * 30;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Player {
    pub id: Uuid,
    pub name: String,
    pub rating: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoomSettings {
    pub profile_id: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub selections: std::collections::BTreeMap<String, String>,
}

/// Vacant, occupied by a player, or reserved by a pending invite.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind")]
pub enum SeatOccupancy {
    Vacant,
    Player(Player),
    Invite { invite_id: Uuid },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoomSeat {
    pub power_id: u16,
    pub power_name: String,
    /// Catalog alliance id for this power. Multi-power players must stay on one side.
    pub alliance_id: u16,
    pub occupancy: SeatOccupancy,
}

/// Pending multi-seat invite on a room.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind")]
pub enum RoomInvite {
    Friend {
        id: Uuid,
        power_ids: Vec<u16>,
        player: Player,
    },
    Link {
        id: Uuid,
        power_ids: Vec<u16>,
        /// SHA-256 hex of the one-time link token. Cleared before client responses.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token_hash: Option<String>,
    },
}

impl RoomInvite {
    pub fn id(&self) -> Uuid {
        match self {
            RoomInvite::Friend { id, .. } | RoomInvite::Link { id, .. } => *id,
        }
    }

    pub fn power_ids(&self) -> &[u16] {
        match self {
            RoomInvite::Friend { power_ids, .. } | RoomInvite::Link { power_ids, .. } => power_ids,
        }
    }
}

/// Open lobby room. Deleted when the host starts; the game reuses [`Self::id`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Room {
    pub id: String,
    /// Host identity. Authorization uses this field, not [`Self::host_name`].
    pub host_id: Uuid,
    /// Display only; resolved from [`Self::host_id`] when serving clients.
    pub host_name: String,
    pub settings: RoomSettings,
    pub seats: Vec<RoomSeat>,
    #[serde(default)]
    pub invites: Vec<RoomInvite>,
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

/// Occupant of one power seat in a started game (lobby identity map; no signing keys).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameSeat {
    pub player_id: Uuid,
    pub player_name: String,
}

/// Durable power→player roster written when a room starts; deleted with the game.
///
/// [`Self::seats`] keys are catalog power ids (JSON object keys are decimal strings).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameSeatRoster {
    pub game_id: String,
    pub seats: std::collections::BTreeMap<u16, GameSeat>,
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

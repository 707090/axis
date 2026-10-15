//! On-disk / object-store event-log document for one game.

use axis_engine::domain::api::openapi_gen::{GameConfigDerivation, PhaseAction};
use axis_engine::random::RollSeed;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Latest live draft stored beside the event log (same fields as wire `GameWsDraft`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedDraft {
    pub history_len: u64,
    pub slug: String,
    pub action: Option<PhaseAction>,
}

/// Wire document stored at `games/{uuid}.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedGame {
    pub v: u32,
    pub id: String,
    /// Secret master seed as 64 hex chars — never sent to clients.
    pub master_seed: String,
    pub seat_keys: Vec<String>,
    pub history: Vec<PhaseAction>,
    pub roll_log: Vec<String>,
    pub history_len: u64,
    /// Recipe used to compose this game's ruleset. Required; v2 `options` blobs are not migrated.
    pub derivation: GameConfigDerivation,
    /// In-progress draft for `history_len`; omitted when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_draft: Option<PersistedDraft>,
}

impl PersistedGame {
    pub const VERSION: u32 = 4;

    pub fn new(id: Uuid, master: [u8; 32], seat_keys: Vec<String>, history: Vec<PhaseAction>, roll_log: &[RollSeed], derivation: GameConfigDerivation) -> Self {
        let history_len = history.len() as u64;
        Self {
            v: Self::VERSION,
            id: id.to_string(),
            master_seed: RollSeed(master).to_hex(),
            seat_keys,
            history,
            roll_log: roll_log.iter().map(RollSeed::to_hex).collect(),
            history_len,
            derivation,
            latest_draft: None,
        }
    }

    pub fn parse_master_seed(&self) -> Result<[u8; 32], String> {
        RollSeed::from_hex(&self.master_seed).map(|seed| seed.0).ok_or_else(|| format!("invalid master_seed hex (len {})", self.master_seed.len()))
    }

    pub fn parse_roll_log(&self) -> Result<Vec<RollSeed>, String> {
        self.roll_log.iter().map(|hex| RollSeed::from_hex(hex).ok_or_else(|| format!("invalid roll_log entry {hex:?}"))).collect()
    }

    pub fn parse_id(&self) -> Result<Uuid, String> {
        Uuid::parse_str(&self.id).map_err(|err| format!("invalid persisted game id: {err}"))
    }
}

pub fn object_key(id: Uuid) -> String {
    format!("games/{id}.json")
}

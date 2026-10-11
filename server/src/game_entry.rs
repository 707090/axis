//! In-memory playing instance: owned config plus a [`Game`] that borrows its catalogs.

use std::sync::Arc;

use axis_engine::domain::Game;
use axis_engine::domain::api::compose::{ComponentLibrary, compose_derivation};
use axis_engine::domain::api::game_config::GameConfig;
use axis_engine::domain::api::openapi_gen::{GameConfigDerivation, PhaseAction};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use ed25519_dalek::VerifyingKey;
use tokio::sync::broadcast;
use uuid::Uuid;

use axis_store::{PersistedDraft, PersistedGame};

/// How many recent WS frames to retain for late subscribers / slow clients.
pub(crate) const GAME_BROADCAST_CAPACITY: usize = 128;

/// In-memory playing instance: owned [`Arc<GameConfig>`] plus the [`Game`] built from it.
///
/// `Game` no longer borrows its catalogs from `GameConfig` (both are owned), so this is a plain
/// pair rather than a self-referential cell -- `owner` is kept only because some callers (debug
/// dumps, `#[cfg(test)]` assertions) still want the original config document.
pub(crate) struct LiveGame {
    owner: Arc<GameConfig>,
    dependent: Game,
}

impl LiveGame {
    pub(crate) fn new(owner: Arc<GameConfig>, builder: impl FnOnce(&GameConfig) -> Game) -> Self {
        let dependent = builder(&owner);
        Self { owner, dependent }
    }

    pub(crate) fn try_new<E>(owner: Arc<GameConfig>, builder: impl FnOnce(&GameConfig) -> Result<Game, E>) -> Result<Self, E> {
        let dependent = builder(&owner)?;
        Ok(Self { owner, dependent })
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn borrow_owner(&self) -> &Arc<GameConfig> {
        &self.owner
    }

    pub(crate) fn borrow_dependent(&self) -> &Game {
        &self.dependent
    }

    pub(crate) fn with_dependent_mut<R>(&mut self, f: impl FnOnce(&Arc<GameConfig>, &mut Game) -> R) -> R {
        f(&self.owner, &mut self.dependent)
    }
}

pub(crate) struct GameEntry {
    live_game: LiveGame,
    /// Recipe that composed this game's ruleset (persisted; resume recomposes it).
    pub(crate) derivation: GameConfigDerivation,
    /// Secret master seed (also written to the durable event-log blob; never sent to clients).
    master: [u8; 32],
    /// Verifying keys indexed by [`PowerId`](axis_engine::domain::PowerId) / catalog order.
    pub(crate) seat_keys: Vec<VerifyingKey>,
    /// Fan-out of serialized `GameWsMessage` JSON (`Snapshot` after commits, `Draft` as edited).
    pub(crate) updates: broadcast::Sender<String>,
    /// Latest live draft for this history length (persisted on the event-log blob).
    pub(crate) latest_draft: Option<(u64, String, Option<PhaseAction>)>,
}

impl GameEntry {
    pub(crate) fn new(live_game: LiveGame, derivation: GameConfigDerivation, master: [u8; 32], seat_keys: Vec<VerifyingKey>) -> Self {
        Self {
            live_game,
            derivation,
            master,
            seat_keys,
            updates: broadcast::channel(GAME_BROADCAST_CAPACITY).0,
            latest_draft: None,
        }
    }

    pub(crate) fn game(&self) -> &Game {
        self.live_game.borrow_dependent()
    }

    pub(crate) fn with_game_mut<R>(&mut self, f: impl FnOnce(&mut Game) -> R) -> R {
        self.live_game.with_dependent_mut(|_owner, game| f(game))
    }

    #[cfg(test)]
    pub(crate) fn game_config_arc(&self) -> &Arc<GameConfig> {
        self.live_game.borrow_owner()
    }

    /// Resume a durable event-log blob into a hot-cache entry (recomposes derivation).
    pub(crate) fn try_from_persisted(library: &ComponentLibrary, record: PersistedGame) -> Result<(Uuid, Self), String> {
        if record.v != PersistedGame::VERSION {
            return Err(format!("unsupported persisted game version {} (expected {})", record.v, PersistedGame::VERSION));
        }
        let id = record.parse_id()?;
        let master = record.parse_master_seed()?;
        let roll_log = record.parse_roll_log()?;
        let game_config = compose_derivation(library, &record.derivation).map_err(|err| err.to_string())?;
        let effective = Arc::new(game_config);
        let mut seat_keys = Vec::with_capacity(record.seat_keys.len());
        for wire in &record.seat_keys {
            seat_keys.push(decode_verifying_key(wire)?);
        }
        if seat_keys.len() != effective.catalogs.powers.additional_properties.len() {
            return Err(format!(
                "persisted seat_keys length {} does not match catalog powers {}",
                seat_keys.len(),
                effective.catalogs.powers.additional_properties.len()
            ));
        }
        let history = record.history;
        let derivation = record.derivation;
        let latest_draft = record.latest_draft.map(|draft| (draft.history_len, draft.slug, draft.action));
        let live_game = LiveGame::try_new(effective, |game_config| Game::resume_secure(game_config, master, history, roll_log))
            .map_err(|err| format!("resume failed: {err:?}"))?;
        let mut entry = GameEntry::new(live_game, derivation, master, seat_keys);
        entry.latest_draft = latest_draft;
        Ok((id, entry))
    }

    pub(crate) fn to_persisted(&self, id: Uuid) -> PersistedGame {
        let game = self.game();
        let mut record = PersistedGame::new(
            id,
            self.master,
            self.seat_keys.iter().map(|key| STANDARD_NO_PAD.encode(key.as_bytes())).collect(),
            game.history.clone(),
            &game.roll_log,
            self.derivation.clone(),
        );
        record.latest_draft = self.latest_draft.as_ref().map(|(history_len, slug, action)| PersistedDraft {
            history_len: *history_len,
            slug: slug.clone(),
            action: action.clone(),
        });
        record
    }
}

pub(crate) fn decode_verifying_key(wire: &str) -> Result<VerifyingKey, String> {
    let bytes = STANDARD_NO_PAD.decode(wire.trim()).map_err(|err| format!("invalid seat key encoding: {err}"))?;
    let bytes: [u8; 32] = bytes.try_into().map_err(|bytes: Vec<u8>| format!("seat key must be 32 bytes, got {}", bytes.len()))?;
    VerifyingKey::from_bytes(&bytes).map_err(|err| format!("invalid Ed25519 public key: {err}"))
}

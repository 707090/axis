//! Library crate for the Axis HTTP server.
//!
//! The `axis-server` binary calls [`run`]. Seat clients can subscribe to live board updates via
//! `GET /games/{id}/ws`. Frames are a `kind`-tagged `GameWsMessage` envelope: `Snapshot` (full
//! `GameResponse` on hello and after each successful signed `POST /games/{id}/actions` commit) and
//! `Draft` (in-progress `PhaseAction`, inbound from clients, persisted on the game blob, and fanned out to subscribers).

mod cache;
mod game_entry;
mod lobby;

use axis_store::{GameStore, load_library, open_from_env, resolve_config_dir};

use std::collections::{HashMap, HashSet};
use std::env;
use std::net::SocketAddr;
use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axis_engine::action::NextPhaseError;
use axis_engine::domain::Game;
use axis_engine::domain::api::action_signing::action_signing_message;
use axis_engine::domain::api::compose::{ComponentLibrary, compose_derivation, expand_profile, project_strings_locale};
use axis_engine::domain::api::convert::{self, ConvertError};
use axis_engine::domain::api::game_config::GameConfig;
use axis_engine::domain::api::openapi_gen::server::{
    CreateGameResponse, DebugApi, DeleteGameResponse, DumpGameStateResponse, GamesApi, GetGameConfigResponse, GetGameDebugDumpResponse, GetGameResponse,
    ListGamesServerResponse, PlayActionResponse, build_router,
};
use axis_engine::domain::api::openapi_gen::{
    CreateGameRequest, ErrorBody, GameResponse, GameStateDumpBody, GameStateDumpResponse, GameSummary, GameWsDraft, GameWsMessage, GameWsSnapshot, PhaseAction,
    PlayActionErrorBody, SignedPhaseAction,
};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::random::RollSeed;
use axum::Json;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Request, State};
use axum::http::header::{CONTENT_ENCODING, CONTENT_TYPE};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use rand::RngCore;
use rand::rngs::OsRng;
use tokio::sync::{RwLock, broadcast};
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;
use webauthn_rs::prelude::Webauthn;

use cache::{GameBackend, PlayerBackend, ReadThroughCache, RoomBackend, SessionBackend};
use game_entry::{GameEntry, LiveGame, decode_verifying_key};
use lobby::{Ceremony, webauthn_from_env};

/// Interval for WebSocket ping frames (keeps proxies from closing idle seats).
const WS_PING_INTERVAL: Duration = Duration::from_secs(30);
const GAME_NOT_FOUND: &str = "game not found";
const INVALID_GAME_ID: &str = "invalid game id";
const DEFAULT_CACHE_TTI_SECS: u64 = 3 * 60 * 60;
const DEFAULT_CACHE_MAX_CAPACITY: u64 = 5000;
#[cfg(test)]
pub(crate) const TEST_CACHE_MAX_CAPACITY: u64 = 100_000;

pub(crate) struct AppState {
    /// Preloaded component / profile library (from disk via [`load_library`] or built in-memory).
    library: Arc<ComponentLibrary>,
    /// Read-through hot cache for games (API → cache → [`GameStore`]).
    pub(crate) games: ReadThroughCache<GameBackend>,
    /// Read-through hot cache for lobby players.
    pub(crate) players: ReadThroughCache<PlayerBackend>,
    /// Read-through hot cache for lobby sessions.
    pub(crate) sessions: ReadThroughCache<SessionBackend>,
    /// Read-through hot cache for lobby rooms.
    pub(crate) rooms: ReadThroughCache<RoomBackend>,
    /// Durable store for startup session expiry sweep (entity caches hold their own store arcs).
    pub(crate) store: Arc<dyn GameStore>,
    /// Live room snapshot fans for `GET /lobby/rooms/{id}/ws` (not persisted).
    pub(crate) room_updates: RwLock<HashMap<Uuid, broadcast::Sender<String>>>,
    /// Live account presence: player_id → connection ids for `GET /lobby/presence/ws` (not persisted).
    pub(crate) presence_conns: RwLock<HashMap<Uuid, HashSet<Uuid>>>,
    /// Fan-out of serialized `PresenceWsMessage` JSON to presence subscribers.
    pub(crate) presence_updates: broadcast::Sender<String>,
    /// In-memory ranked search tickets (player id → ticket). Stub only; not persisted.
    pub(crate) ranked_tickets: RwLock<HashMap<Uuid, lobby::types::RankedQueueTicket>>,
    webauthn: Webauthn,
    ceremonies: RwLock<HashMap<Uuid, Ceremony>>,
    cookie_secure: bool,
    /// When true, `POST /lobby/dev/session` may mint sessions by display name (no passkey).
    dev_auth: bool,
}

#[derive(Clone)]
pub(crate) struct ApiState {
    inner: Arc<AppState>,
}

impl ApiState {
    pub(crate) fn new(library: ComponentLibrary, store: Arc<dyn GameStore>, dev_auth: bool, max_capacity: u64, time_to_idle: Option<Duration>) -> Self {
        let library = Arc::new(library);
        let games = ReadThroughCache::new(Arc::new(GameBackend::new(Arc::clone(&store), Arc::clone(&library))), max_capacity, time_to_idle);
        let players = ReadThroughCache::new(Arc::new(PlayerBackend::new(Arc::clone(&store))), max_capacity, time_to_idle);
        let sessions = ReadThroughCache::new(Arc::new(SessionBackend::new(Arc::clone(&store))), max_capacity, time_to_idle);
        let rooms = ReadThroughCache::new(Arc::new(RoomBackend::new(Arc::clone(&store))), max_capacity, time_to_idle);
        let (webauthn, cookie_secure) = webauthn_from_env();
        let (presence_updates, _) = broadcast::channel(256);
        Self {
            inner: Arc::new(AppState {
                library,
                games,
                players,
                sessions,
                rooms,
                store,
                room_updates: RwLock::new(HashMap::new()),
                presence_conns: RwLock::new(HashMap::new()),
                presence_updates,
                ranked_tickets: RwLock::new(HashMap::new()),
                webauthn,
                ceremonies: RwLock::new(HashMap::new()),
                cookie_secure,
                dev_auth,
            }),
        }
    }

    /// Create a game at a fixed id (lobby start reuses the room uuid). Fails if the id is taken.
    pub(crate) async fn create_game_at(&self, id: Uuid, body: CreateGameRequest) -> CreateGameResponse {
        match self.inner.games.get(id).await {
            Ok(Some(_)) => {
                return CreateGameResponse::BadRequest(ErrorBody {
                    error: "game already exists".into(),
                });
            }
            Ok(None) => {}
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to probe game id before create");
                return CreateGameResponse::InternalServerError(ErrorBody {
                    error: format!("failed to create game: {err}"),
                });
            }
        }

        let game_config = match compose_derivation(&self.inner.library, &body.derivation) {
            Ok(projected) => projected,
            Err(err) => return CreateGameResponse::BadRequest(ErrorBody { error: err.to_string() }),
        };
        let game_config = Arc::new(game_config);
        let seat_keys = match parse_seat_keys(game_config.as_ref(), &body) {
            Ok(keys) => keys,
            Err(err) => return CreateGameResponse::BadRequest(err),
        };

        // Secret master seed: the source of every sub-seed this game will publish.
        let mut master = [0u8; 32];
        OsRng.fill_bytes(&mut master);
        let live_game = LiveGame::new(game_config, |loaded| Game::secure(loaded, master));
        let entry = GameEntry::new(live_game, body.derivation, master, seat_keys);
        let body = match game_response(id, &entry) {
            Ok(body) => body,
            Err(err) => panic!("failed to encode created game: {err}"),
        };
        if let Err(err) = self.inner.games.insert(id, entry).await {
            tracing::error!(error = %err, %id, "failed to persist created game");
            return CreateGameResponse::InternalServerError(ErrorBody {
                error: format!("failed to persist game: {err}"),
            });
        }
        CreateGameResponse::Ok(body)
    }
}

#[cfg(test)]
pub(crate) fn tiny_test_library() -> (ComponentLibrary, Arc<GameConfig>) {
    let mut library = ComponentLibrary::default();
    let document: serde_json::Value = serde_json::from_str(include_str!("../../test_config/components/tiny/base.json")).expect("tiny/base");
    library.insert_component("tiny/base", document).expect("insert tiny/base");
    let derivation = tiny_derivation();
    let game_config = compose_derivation(&library, &derivation).expect("compose tiny");
    (library, Arc::new(game_config))
}

#[cfg(test)]
fn tiny_derivation() -> axis_engine::domain::api::openapi_gen::GameConfigDerivation {
    use axis_engine::domain::api::openapi_gen::{GameConfigDerivationLayer, GameConfigLayerReference};
    axis_engine::domain::api::openapi_gen::GameConfigDerivation {
        layers: vec![GameConfigDerivationLayer::GameConfigLayerReference(GameConfigLayerReference {
            component: "tiny/base".into(),
        })],
    }
}

fn game_response(id: Uuid, entry: &GameEntry) -> Result<GameResponse, ConvertError> {
    let game = entry.game();
    Ok(GameResponse {
        id: id.to_string(),
        state: convert::game_state_to_openapi(&game.rules, &game.state)?,
        history: game.history.clone(),
        roll_log: game.roll_log.iter().map(RollSeed::to_hex).collect(),
    })
}

fn serialize_ws_message(message: &GameWsMessage) -> Result<String, String> {
    serde_json::to_string(message).map_err(|err| format!("failed to serialize websocket message: {err}"))
}

fn ws_snapshot_message(game: GameResponse) -> GameWsMessage {
    GameWsMessage::GameWsSnapshot(GameWsSnapshot { game })
}

fn ws_draft_message(history_len: u64, slug: String, action: Option<PhaseAction>) -> GameWsMessage {
    GameWsMessage::GameWsDraft(GameWsDraft { history_len, slug, action })
}

fn publish_ws_message(entry: &GameEntry, message: &GameWsMessage) {
    match serialize_ws_message(message) {
        Ok(json) => {
            let _ = entry.updates.send(json);
        }
        Err(err) => {
            tracing::error!(error = %err, "failed to publish websocket message");
        }
    }
}

async fn apply_inbound_ws_text(state: &ApiState, id: Uuid, text: &str) {
    let Ok(message) = serde_json::from_str::<GameWsMessage>(text) else {
        return;
    };
    let GameWsMessage::GameWsDraft(draft) = message else {
        return;
    };
    if draft.slug.is_empty() {
        return;
    }
    let Ok(Some(shared)) = state.inner.games.get(id).await else {
        return;
    };
    {
        let mut entry = shared.write().await;
        let history_len = entry.game().history.len() as u64;
        if draft.history_len != history_len {
            return;
        }
        if let Some((stored_len, stored_slug, _)) = &entry.latest_draft {
            if *stored_len == draft.history_len && stored_slug == &draft.slug {
                return;
            }
        }
        if let Some(action) = draft.action.as_ref() {
            let game = entry.game();
            let Ok(engine_action) = convert::phase_action_from_openapi(&game.rules, action) else {
                return;
            };
            if !engine_action.valid_for(game.state.phase) {
                return;
            }
        }
        entry.latest_draft = Some((draft.history_len, draft.slug.clone(), draft.action.clone()));
        publish_ws_message(&entry, &GameWsMessage::GameWsDraft(draft));
    }
    let entry = shared.read().await;
    if let Err(err) = state.inner.games.save(&id, &entry).await {
        tracing::error!(error = %err, %id, "failed to persist game draft");
    }
}

fn parse_seat_keys(game_config: &GameConfig, request: &CreateGameRequest) -> Result<Vec<VerifyingKey>, ErrorBody> {
    let expected = game_config.rules.powers.additional_properties.len();
    if request.seat_keys.len() != expected {
        return Err(ErrorBody {
            error: format!("expected {expected} seat_keys (one per power), got {}", request.seat_keys.len()),
        });
    }
    let mut keys = Vec::with_capacity(expected);
    for (index, raw) in request.seat_keys.iter().enumerate() {
        match decode_verifying_key(raw) {
            Ok(key) => keys.push(key),
            Err(err) => {
                return Err(ErrorBody {
                    error: format!("seat_keys[{index}]: {err}"),
                });
            }
        }
    }
    Ok(keys)
}

fn decode_signature(wire: &str) -> Result<Signature, String> {
    let bytes = STANDARD_NO_PAD.decode(wire.trim()).map_err(|err| format!("invalid signature encoding: {err}"))?;
    let bytes: [u8; 64] = bytes.try_into().map_err(|bytes: Vec<u8>| format!("signature must be 64 bytes, got {}", bytes.len()))?;
    Ok(Signature::from_bytes(&bytes))
}

fn verify_play_signature(game_id: Uuid, entry: &GameEntry, body: SignedPhaseAction) -> Result<PhaseAction, ErrorBody> {
    let game = entry.game();
    let expected_len = game.history.len() as u64;
    if body.history_len != expected_len {
        return Err(ErrorBody {
            error: format!("history_len mismatch: got {}, expected {expected_len}", body.history_len),
        });
    }

    let acting = game.state.acting_power();
    let verifying_key = entry.seat_keys.get(acting.id.as_usize()).ok_or_else(|| ErrorBody {
        error: "acting power has no seat key".into(),
    })?;

    let message = action_signing_message(&game_id.to_string(), body.history_len, &body.action).map_err(|err| ErrorBody {
        error: format!("failed to build signing message: {err}"),
    })?;

    let signature = decode_signature(&body.signature).map_err(|err| ErrorBody { error: err })?;
    verifying_key.verify(&message, &signature).map_err(|_| ErrorBody {
        error: "invalid seat signature".into(),
    })?;
    Ok(body.action)
}

fn debug_dumps_enabled() -> bool {
    match env::var("AXIS_ENABLE_DEBUG") {
        Ok(value) => matches!(value.as_str(), "1" | "true" | "TRUE" | "yes" | "YES"),
        Err(_) => false,
    }
}

fn debug_dump_dir() -> PathBuf {
    env::var_os("AXIS_DEBUG_DUMP_DIR").map(PathBuf::from).unwrap_or_else(|| {
        let cargo_default = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug-dumps");
        if cargo_default.parent().is_some_and(|p| p.exists()) {
            cargo_default
        } else {
            PathBuf::from("/tmp/axis-debug-dumps")
        }
    })
}

#[async_trait]
impl DebugApi for ApiState {
    async fn get_game_debug_dump(&self, id: String) -> GetGameDebugDumpResponse {
        let id = match Uuid::parse_str(&id) {
            Ok(id) => id,
            Err(_) => return GetGameDebugDumpResponse::NotFound(ErrorBody { error: INVALID_GAME_ID.into() }),
        };
        let shared = match self.inner.games.get(id).await {
            Ok(Some(shared)) => shared,
            Ok(None) => return GetGameDebugDumpResponse::NotFound(ErrorBody { error: GAME_NOT_FOUND.into() }),
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to load game from store for debug dump");
                return GetGameDebugDumpResponse::InternalServerError(ErrorBody {
                    error: format!("failed to load game: {err}"),
                });
            }
        };
        let entry = shared.read().await;
        match game_response(id, &entry) {
            Ok(body) => GetGameDebugDumpResponse::Ok(body),
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to encode game debug dump");
                GetGameDebugDumpResponse::InternalServerError(ErrorBody {
                    error: "failed to encode game state".into(),
                })
            }
        }
    }

    async fn dump_game_state(&self, body: GameStateDumpBody) -> DumpGameStateResponse {
        if !debug_dumps_enabled() {
            return DumpGameStateResponse::InternalServerError(ErrorBody {
                error: "debug dumps disabled; set AXIS_ENABLE_DEBUG=1 to enable".into(),
            });
        }

        let id = Uuid::new_v4();
        let dir = debug_dump_dir();
        if let Err(err) = std::fs::create_dir_all(&dir) {
            tracing::error!(error = %err, "failed to create debug dump directory");
            return DumpGameStateResponse::InternalServerError(ErrorBody {
                error: format!("failed to create dump directory: {err}"),
            });
        }

        let path = dir.join(format!("{id}.json"));
        let json = match serde_json::to_string_pretty(&body) {
            Ok(json) => json,
            Err(err) => {
                return DumpGameStateResponse::InternalServerError(ErrorBody {
                    error: format!("failed to serialize game state: {err}"),
                });
            }
        };

        if let Err(err) = std::fs::write(&path, json) {
            tracing::error!(error = %err, path = %path.display(), "failed to write debug dump");
            return DumpGameStateResponse::InternalServerError(ErrorBody {
                error: format!("failed to write dump file: {err}"),
            });
        }

        tracing::info!(%id, path = %path.display(), "saved game state dump");
        DumpGameStateResponse::Created(GameStateDumpResponse {
            id: id.to_string(),
            path: path.display().to_string(),
        })
    }
}

#[async_trait]
impl GamesApi for ApiState {
    async fn list_games(&self) -> ListGamesServerResponse {
        match self.inner.games.list_keys().await {
            Ok(mut ids) => {
                for id in self.inner.games.resident_keys() {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                ids.sort_unstable();
                ids.dedup();
                ListGamesServerResponse::Ok(ids.into_iter().map(|id| GameSummary { id: id.to_string() }).collect())
            }
            Err(err) => {
                tracing::error!(error = %err, "failed to list persisted games; falling back to memory");
                ListGamesServerResponse::Ok(self.inner.games.resident_keys().into_iter().map(|id| GameSummary { id: id.to_string() }).collect())
            }
        }
    }

    async fn create_game(&self, body: CreateGameRequest) -> CreateGameResponse {
        self.create_game_at(Uuid::new_v4(), body).await
    }

    async fn get_game_config(&self, id: String, locale: Option<String>) -> GetGameConfigResponse {
        let id = match Uuid::parse_str(&id) {
            Ok(id) => id,
            Err(_) => return GetGameConfigResponse::NotFound(ErrorBody { error: INVALID_GAME_ID.into() }),
        };
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        let locale = locale.unwrap_or_else(|| "en".to_string());
        let shared = match self.inner.games.get(id).await {
            Ok(Some(shared)) => shared,
            Ok(None) => return GetGameConfigResponse::NotFound(ErrorBody { error: GAME_NOT_FOUND.into() }),
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to load game from store");
                return GetGameConfigResponse::NotFound(ErrorBody {
                    error: format!("failed to load game: {err}"),
                });
            }
        };
        let entry = shared.read().await;
        match compose_derivation(&self.inner.library, &entry.derivation) {
            Ok(file) => match project_strings_locale(file, &locale) {
                Ok(file) => GetGameConfigResponse::Ok(file),
                Err(err) => GetGameConfigResponse::BadRequest(ErrorBody { error: err.to_string() }),
            },
            Err(err) => GetGameConfigResponse::NotFound(ErrorBody { error: err.to_string() }),
        }
    }

    async fn get_game(&self, id: String) -> GetGameResponse {
        let id = match Uuid::parse_str(&id) {
            Ok(id) => id,
            Err(_) => return GetGameResponse::NotFound(ErrorBody { error: INVALID_GAME_ID.into() }),
        };
        let shared = match self.inner.games.get(id).await {
            Ok(Some(shared)) => shared,
            Ok(None) => return GetGameResponse::NotFound(ErrorBody { error: GAME_NOT_FOUND.into() }),
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to load game from store");
                return GetGameResponse::NotFound(ErrorBody {
                    error: format!("failed to load game: {err}"),
                });
            }
        };
        let entry = shared.read().await;
        match game_response(id, &entry) {
            Ok(body) => GetGameResponse::Ok(body),
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to encode game");
                GetGameResponse::NotFound(ErrorBody {
                    error: "failed to encode game state".into(),
                })
            }
        }
    }

    async fn delete_game(&self, id: String) -> DeleteGameResponse {
        let id = match Uuid::parse_str(&id) {
            Ok(id) => id,
            Err(_) => return DeleteGameResponse::NotFound(ErrorBody { error: INVALID_GAME_ID.into() }),
        };
        match self.inner.games.remove(&id).await {
            Ok(true) => {}
            Ok(false) => return DeleteGameResponse::NotFound(ErrorBody { error: GAME_NOT_FOUND.into() }),
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to delete game");
                return DeleteGameResponse::NotFound(ErrorBody {
                    error: format!("failed to delete game: {err}"),
                });
            }
        }
        lobby::forget_game(self, &id.to_string()).await;
        DeleteGameResponse::NoContent
    }

    async fn play_action(&self, id: String, body: SignedPhaseAction) -> PlayActionResponse {
        let id = match Uuid::parse_str(&id) {
            Ok(id) => id,
            Err(_) => return PlayActionResponse::NotFound(ErrorBody { error: INVALID_GAME_ID.into() }),
        };

        let shared = match self.inner.games.get(id).await {
            Ok(Some(shared)) => shared,
            Ok(None) => return PlayActionResponse::NotFound(ErrorBody { error: GAME_NOT_FOUND.into() }),
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to load game from store");
                return PlayActionResponse::InternalServerError(ErrorBody {
                    error: format!("failed to load game: {err}"),
                });
            }
        };
        {
            let mut entry = shared.write().await;

            if let TurnPhase::GameOver { victor } = entry.game().state.phase {
                return PlayActionResponse::BadRequest(PlayActionErrorBody {
                    error: NextPhaseError::GameOver { victor }.into(),
                });
            }

            let action = match verify_play_signature(id, &entry, body) {
                Ok(action) => action,
                Err(err) => return PlayActionResponse::Unauthorized(err),
            };
            let play_result = entry.with_game_mut(|game| game.play_wire(action));
            if let Err(err) = play_result {
                return PlayActionResponse::BadRequest(PlayActionErrorBody { error: err.into() });
            }
            entry.latest_draft = None;
        }

        {
            let entry = shared.read().await;
            if let Err(err) = self.inner.games.save(&id, &entry).await {
                tracing::error!(error = %err, %id, "failed to persist game after action; evicting cache");
                self.inner.games.invalidate_local(&id).await;
                return PlayActionResponse::InternalServerError(ErrorBody {
                    error: format!("failed to persist game: {err}"),
                });
            }
        }

        let entry = shared.read().await;
        match game_response(id, &entry) {
            Ok(body) => {
                publish_ws_message(&entry, &ws_snapshot_message(body.clone()));
                PlayActionResponse::Ok(body)
            }
            Err(err) => PlayActionResponse::BadRequest(PlayActionErrorBody {
                error: NextPhaseError::Convert(err).into(),
            }),
        }
    }
}

/// `GET /games/{id}/ws` — subscribe to `GameWsMessage` frames (`Snapshot` / `Draft`) for a game.
async fn game_ws_handler(ws: WebSocketUpgrade, Path(id): Path<String>, State(state): State<ApiState>) -> impl IntoResponse {
    let id = match Uuid::parse_str(&id) {
        Ok(id) => id,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };

    let shared = match state.inner.games.get(id).await {
        Ok(Some(shared)) => shared,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(err) => {
            tracing::error!(error = %err, %id, "failed to load game for websocket");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let (hello, rx) = {
        let entry = shared.read().await;
        let body = match game_response(id, &entry) {
            Ok(body) => body,
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to encode game for websocket hello");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        let snapshot = match serialize_ws_message(&ws_snapshot_message(body)) {
            Ok(json) => json,
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to serialize game for websocket hello");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        let mut hello = vec![snapshot];
        if let Some((history_len, slug, action)) = &entry.latest_draft {
            if *history_len == entry.game().history.len() as u64 {
                match serialize_ws_message(&ws_draft_message(*history_len, slug.clone(), action.clone())) {
                    Ok(json) => hello.push(json),
                    Err(err) => {
                        tracing::error!(error = %err, %id, "failed to serialize draft for websocket hello");
                    }
                }
            }
        }
        (hello, entry.updates.subscribe())
    };

    ws.on_upgrade(move |socket| handle_game_socket(socket, hello, rx, state, id))
}

async fn handle_game_socket(mut socket: WebSocket, hello: Vec<String>, mut rx: broadcast::Receiver<String>, state: ApiState, game_id: Uuid) {
    for frame in hello {
        if socket.send(Message::Text(frame.into())).await.is_err() {
            return;
        }
    }

    // Refresh TTI while this websocket is live.
    state.inner.games.touch(&game_id).await;

    let mut ping = tokio::time::interval(WS_PING_INTERVAL);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Skip the immediate first tick so we don't ping right after hello.
    ping.tick().await;

    loop {
        tokio::select! {
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(Message::Ping(payload))) => {
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Text(text))) => {
                        apply_inbound_ws_text(&state, game_id, text.as_str()).await;
                    }
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
            update = rx.recv() => {
                match update {
                    Ok(json) => {
                        if socket.send(Message::Text(json.into())).await.is_err() {
                            break;
                        }
                    }
                    // Slow client missed snapshots — close so they reconnect and GET/hello catch up.
                    Err(broadcast::error::RecvError::Lagged(_)) => break,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            _ = ping.tick() => {
                // Cheap Fly: server ping also refreshes TTI so idle seats stay hot.
                state.inner.games.touch(&game_id).await;
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
}

fn load_config_library() -> (ComponentLibrary, Arc<GameConfig>) {
    let config_dir = resolve_config_dir();
    let library = load_library(&config_dir).unwrap_or_else(|err| panic!("failed to load config library from {}: {err}", config_dir.display()));
    let profile_id = "1942".to_string();
    let derivation = expand_profile(&library, &profile_id, &std::collections::BTreeMap::new())
        .unwrap_or_else(|err| panic!("failed to expand default profile `{profile_id}`: {err}"));
    let game_config = compose_derivation(&library, &derivation).unwrap_or_else(|err| panic!("failed to compose default profile `{profile_id}`: {err}"));
    (library, Arc::new(game_config))
}

fn listen_addr() -> SocketAddr {
    let port = env::var("PORT").ok().or_else(|| env::var("AXIS_PORT").ok()).and_then(|s| s.parse().ok()).unwrap_or(3000u16);
    SocketAddr::from(([0, 0, 0, 0], port))
}

pub(crate) fn api_router(app_state: ApiState) -> Router {
    Router::new()
        .route("/games/{id}/ws", get(game_ws_handler))
        .route("/configs", get(list_editor_configs))
        .route("/configs/{id}", get(get_editor_config))
        .with_state(app_state.clone())
        .merge(build_router(app_state.clone(), app_state.clone()))
        .merge(lobby::router(app_state))
}

#[derive(serde::Serialize)]
struct EditorConfigSummary {
    id: String,
    name: String,
}

#[derive(serde::Serialize)]
struct EditorConfigBody {
    config: GameConfig,
}

/// Profiles in the server config library, for the board editor's game-config picker.
async fn list_editor_configs(State(state): State<ApiState>) -> Json<Vec<EditorConfigSummary>> {
    let mut profiles: Vec<EditorConfigSummary> = state
        .inner
        .library
        .profiles()
        .map(|profile| EditorConfigSummary {
            id: profile.id.clone(),
            name: profile.name.clone(),
        })
        .collect();
    profiles.sort_by(|a, b| a.id.cmp(&b.id));
    Json(profiles)
}

/// Default-option composition of one profile: rules, ruleset (board edges), and display strings.
async fn get_editor_config(State(state): State<ApiState>, Path(id): Path<String>) -> Response {
    let library = &state.inner.library;
    let derivation = match expand_profile(library, &id, &std::collections::BTreeMap::new()) {
        Ok(derivation) => derivation,
        Err(err) => {
            let status = if err.to_string().contains("unknown profile") {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::BAD_REQUEST
            };
            return (status, Json(ErrorBody { error: err.to_string() })).into_response();
        }
    };
    let file = match compose_derivation(library, &derivation) {
        Ok(file) => file,
        Err(err) => {
            return (StatusCode::BAD_REQUEST, Json(ErrorBody { error: err.to_string() })).into_response();
        }
    };
    // Editor returns the full locale map (compose-all). Play path uses serve-one via project_strings_locale.
    Json(EditorConfigBody { config: file }).into_response()
}

fn cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_origin([
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://127.0.0.1:5173"),
        ])
        .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::DELETE])
        .allow_headers([CONTENT_TYPE])
        .allow_credentials(true)
}

fn spa_dir_service(dir: &FsPath) -> ServeDir<ServeFile> {
    let index = dir.join("index.html");
    ServeDir::new(dir).append_index_html_on_directories(true).fallback(ServeFile::new(index))
}

/// Serve the SPA from `AXIS_STATIC_DIR` at `/` when set.
fn with_static_fallback(api: Router, static_dir: Option<PathBuf>) -> Router {
    match static_dir {
        Some(dir) => {
            tracing::info!(path = %dir.display(), "serving static files");
            api.fallback_service(spa_dir_service(&dir))
        }
        None => api,
    }
}

/// Run the HTTP server (config load, store open, listen). Used by the `axis-server` binary.
pub async fn run() {
    tracing_subscriber::fmt().with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("axis_server=info,tower_http=info"))).init();

    let (library, base) = load_config_library();
    tracing::info!(
        name = %base.name,
        territories = base.rules.board.territories.additional_properties.len(),
        powers = base.rules.powers.additional_properties.len(),
        "game_config default composed ruleset"
    );

    let opened = open_from_env().unwrap_or_else(|err| panic!("failed to open game store: {err}"));
    tracing::info!(kind = %opened.kind, label = %opened.label, "using game store");
    let store = opened.store;

    let dev_auth = env::var("AXIS_DEV_AUTH").as_deref() == Ok("1");
    if dev_auth {
        tracing::warn!("AXIS_DEV_AUTH enabled: POST /lobby/dev/session accepts name-only login (do not use in production)");
    }
    let max_capacity = env_u64("AXIS_GAME_CACHE_MAX_CAPACITY", DEFAULT_CACHE_MAX_CAPACITY);
    let tti_secs = env_u64("AXIS_GAME_CACHE_TTI_SECS", DEFAULT_CACHE_TTI_SECS);
    let app_state = ApiState::new(library, store, dev_auth, max_capacity, Some(Duration::from_secs(tti_secs)));
    lobby::hydrate(&app_state).await;

    let api = api_router(app_state).layer(TraceLayer::new_for_http()).layer(cors_layer());
    let app = with_static_fallback(api, env::var_os("AXIS_STATIC_DIR").map(PathBuf::from)).layer(middleware::from_fn(skip_fly_compression_for_static));

    let addr = listen_addr();
    tracing::info!(%addr, "listening");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap_or_else(|err| panic!("failed to bind {addr}: {err}"));
    axum::serve(listener, app).await.unwrap_or_else(|err| panic!("server error: {err}"));
}

fn env_u64(name: &str, default: u64) -> u64 {
    match env::var(name) {
        Ok(raw) => raw.parse().unwrap_or_else(|_| {
            tracing::warn!(%name, %raw, %default, "invalid u64 env; using default");
            default
        }),
        Err(_) => default,
    }
}

/// Opt static assets out of Fly proxy zstd so browsers cannot hang on wasm/json/js decode.
async fn skip_fly_compression_for_static(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let skip = response.headers().get(CONTENT_TYPE).and_then(|value| value.to_str().ok()).is_some_and(|content_type| {
        content_type.starts_with("application/wasm")
            || content_type.starts_with("application/json")
            || content_type.starts_with("text/html")
            || content_type.starts_with("text/javascript")
            || content_type.starts_with("application/javascript")
            || content_type.starts_with("text/css")
    });
    if skip {
        response.headers_mut().insert(CONTENT_ENCODING, HeaderValue::from_static("none"));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axis_engine::domain::api::convert::test::{phase_action_combat_move, phase_action_purchase, purchases_from_units, unit_stacks_from_wire};
    use axis_engine::domain::api::openapi_gen::{DiceMode, GameConfigDerivation, GameConfigDerivationLayer, GameConfigLayerReference};
    use ed25519_dalek::{Signer, SigningKey};

    fn sample_keys(n: usize) -> (Vec<SigningKey>, CreateGameRequest) {
        sample_keys_with_derivation(n, tiny_derivation())
    }

    fn sample_keys_with_derivation(n: usize, derivation: GameConfigDerivation) -> (Vec<SigningKey>, CreateGameRequest) {
        let mut signing = Vec::with_capacity(n);
        let mut seat_keys = Vec::with_capacity(n);
        for _ in 0..n {
            let key = SigningKey::generate(&mut OsRng);
            seat_keys.push(STANDARD_NO_PAD.encode(key.verifying_key().as_bytes()));
            signing.push(key);
        }
        (
            signing,
            CreateGameRequest {
                seat_keys: seat_keys,
                derivation: derivation,
            },
        )
    }

    fn entry_with_keys(library: &ComponentLibrary, request: &CreateGameRequest) -> GameEntry {
        let game_config = compose_derivation(library, &request.derivation).expect("compose");
        let effective = Arc::new(game_config);
        let seat_keys = parse_seat_keys(effective.as_ref(), request).unwrap();
        let master = [7u8; 32];
        let live_game = LiveGame::new(effective, |loaded| Game::secure(loaded, master));
        GameEntry::new(live_game, request.derivation.clone(), master, seat_keys)
    }

    #[test]
    fn parse_seat_keys_accepts_valid_ed25519() {
        let (_library, game_config) = tiny_test_library();
        let (_signing, request) = sample_keys(game_config.rules.powers.additional_properties.len());
        let keys = parse_seat_keys(&game_config, &request).unwrap();
        assert_eq!(keys.len(), game_config.rules.powers.additional_properties.len());
    }

    #[test]
    fn parse_seat_keys_rejects_wrong_count() {
        let (_library, game_config) = tiny_test_library();
        let err = parse_seat_keys(
            &game_config,
            &CreateGameRequest {
                seat_keys: vec![],
                derivation: tiny_derivation(),
            },
        )
        .unwrap_err();
        assert!(err.error.contains("expected"));
    }

    #[test]
    fn verify_accepts_acting_seat_and_rejects_stale_history_len() {
        let (library, game_config) = tiny_test_library();
        let (signing, request) = sample_keys(game_config.rules.powers.additional_properties.len());
        let entry = entry_with_keys(&library, &request);
        let id = Uuid::new_v4();
        let history_len = 0u64;
        let action = phase_action_purchase(purchases_from_units(unit_stacks_from_wire([])));
        let message = action_signing_message(&id.to_string(), history_len, &action).unwrap();
        let signature = signing[0].sign(&message);
        let body = SignedPhaseAction {
            action,
            signature: STANDARD_NO_PAD.encode(signature.to_bytes()),
            history_len,
        };
        verify_play_signature(id, &entry, body.clone()).unwrap();

        let mut bad = body.clone();
        bad.history_len = 1;
        assert!(verify_play_signature(id, &entry, bad).is_err());
    }

    #[tokio::test]
    async fn get_game_debug_dump_returns_game_response_json() {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;

        let (library, base) = tiny_test_library();
        let app_state = ApiState::new(library, Arc::new(axis_store::MemoryGameStore::new()), true, TEST_CACHE_MAX_CAPACITY, None);
        let (_signing, request) = sample_keys(base.rules.powers.additional_properties.len());
        let CreateGameResponse::Ok(created) = app_state.create_game(request).await else {
            panic!("create_game failed");
        };

        let GetGameDebugDumpResponse::Ok(dump) = app_state.get_game_debug_dump(created.id.clone()).await else {
            panic!("get_game_debug_dump failed");
        };
        assert_eq!(dump.id, created.id);
        assert_eq!(serde_json::to_value(&dump.state).unwrap(), serde_json::to_value(&created.state).unwrap());
        assert_eq!(serde_json::to_value(&dump.history).unwrap(), serde_json::to_value(&created.history).unwrap());
        assert_eq!(dump.roll_log, created.roll_log);

        let app = api_router(app_state);
        let response = app.oneshot(Request::builder().uri(format!("/games/{}/debug", created.id)).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["id"], created.id);
        assert!(body.get("state").is_some());
        assert!(body.get("history").is_some());
        assert!(body.get("roll_log").is_some());
    }

    #[tokio::test]
    async fn play_action_rejects_game_over_before_signature() {
        use axis_engine::domain::AllianceId;

        let (library, base) = tiny_test_library();
        let app_state = ApiState::new(library, Arc::new(axis_store::MemoryGameStore::new()), true, TEST_CACHE_MAX_CAPACITY, None);
        let (_signing, request) = sample_keys(base.rules.powers.additional_properties.len());
        let CreateGameResponse::Ok(created) = app_state.create_game(request).await else {
            panic!("create_game failed");
        };
        let game_id = created.id.clone();
        let uuid = Uuid::parse_str(&game_id).unwrap();

        {
            let shared = app_state.inner.games.get(uuid).await.expect("get").expect("created game");
            let mut entry = shared.write().await;
            entry.with_game_mut(|game| {
                game.state.phase = TurnPhase::GameOver { victor: AllianceId::new(0) };
            });
        }

        let action = phase_action_purchase(purchases_from_units(unit_stacks_from_wire([])));
        let play = SignedPhaseAction {
            action,
            signature: "not-a-signature".into(),
            history_len: 0,
        };
        let PlayActionResponse::BadRequest(body) = app_state.play_action(game_id, play).await else {
            panic!("expected BadRequest game-over");
        };
        assert!(matches!(
            body.error,
            axis_engine::domain::api::openapi_gen::NextPhaseError::NextPhaseErrorGameOver(_)
        ));
    }

    #[test]
    fn verify_rejects_wrong_seat_key() {
        let (library, game_config) = tiny_test_library();
        let (signing, request) = sample_keys(game_config.rules.powers.additional_properties.len());
        let entry = entry_with_keys(&library, &request);
        let id = Uuid::new_v4();
        let action = phase_action_purchase(purchases_from_units(unit_stacks_from_wire([])));
        let message = action_signing_message(&id.to_string(), 0, &action).unwrap();
        // Power 0 is acting; sign with power 1's key.
        let signature = signing[1].sign(&message);
        let body = SignedPhaseAction {
            action,
            signature: STANDARD_NO_PAD.encode(signature.to_bytes()),
            history_len: 0,
        };
        assert!(verify_play_signature(id, &entry, body).is_err());
    }

    #[tokio::test]
    async fn websocket_hello_and_commit_push_full_game_response() {
        use futures_util::StreamExt;
        use tokio_tungstenite::tungstenite::Message as WsMessage;

        let (library, base) = tiny_test_library();
        let app_state = ApiState::new(library, Arc::new(axis_store::MemoryGameStore::new()), true, TEST_CACHE_MAX_CAPACITY, None);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = api_router(app_state.clone());
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let (signing, request) = sample_keys(base.rules.powers.additional_properties.len());
        let CreateGameResponse::Ok(created) = app_state.create_game(request).await else {
            panic!("create_game failed");
        };
        let game_id = created.id.clone();
        assert!(created.history.is_empty());

        let (mut ws_a, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/games/{game_id}/ws")).await.expect("websocket connect A");
        let (mut ws_b, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/games/{game_id}/ws")).await.expect("websocket connect B");

        for (label, ws) in [("A", &mut ws_a), ("B", &mut ws_b)] {
            let hello = match ws.next().await {
                Some(Ok(WsMessage::Text(text))) => text,
                other => panic!("expected hello text frame on {label}, got {other:?}"),
            };
            let hello_json: serde_json::Value = serde_json::from_str(&hello).unwrap();
            assert_eq!(hello_json["kind"], "Snapshot");
            assert_eq!(hello_json["game"]["id"], game_id);
            assert_eq!(hello_json["game"]["history"].as_array().unwrap().len(), 0);
        }

        let action = phase_action_purchase(purchases_from_units(unit_stacks_from_wire([])));
        let message = action_signing_message(&game_id, 0, &action).unwrap();
        let signature = signing[0].sign(&message);
        let play = SignedPhaseAction {
            action,
            signature: STANDARD_NO_PAD.encode(signature.to_bytes()),
            history_len: 0,
        };
        let PlayActionResponse::Ok(played) = app_state.play_action(game_id.clone(), play).await else {
            panic!("play_action failed");
        };
        assert_eq!(played.history.len(), 1);

        for (label, ws) in [("A", &mut ws_a), ("B", &mut ws_b)] {
            let pushed = match ws.next().await {
                Some(Ok(WsMessage::Text(text))) => text,
                other => panic!("expected commit text frame on {label}, got {other:?}"),
            };
            let pushed_json: serde_json::Value = serde_json::from_str(&pushed).unwrap();
            assert_eq!(pushed_json["kind"], "Snapshot");
            assert_eq!(pushed_json["game"]["id"], game_id);
            assert_eq!(pushed_json["game"]["history"].as_array().unwrap().len(), 1);
        }
    }

    #[tokio::test]
    async fn websocket_draft_fan_out_and_clears_on_commit() {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::Message as WsMessage;

        let (library, base) = tiny_test_library();
        let app_state = ApiState::new(library, Arc::new(axis_store::MemoryGameStore::new()), true, TEST_CACHE_MAX_CAPACITY, None);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = api_router(app_state.clone());
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let (signing, request) = sample_keys(base.rules.powers.additional_properties.len());
        let CreateGameResponse::Ok(created) = app_state.create_game(request).await else {
            panic!("create_game failed");
        };
        let game_id = created.id.clone();

        let (mut ws_a, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/games/{game_id}/ws")).await.expect("websocket connect A");
        let (mut ws_b, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/games/{game_id}/ws")).await.expect("websocket connect B");

        for (label, ws) in [("A", &mut ws_a), ("B", &mut ws_b)] {
            let hello = match ws.next().await {
                Some(Ok(WsMessage::Text(text))) => text,
                other => panic!("expected hello snapshot on {label}, got {other:?}"),
            };
            let hello_json: serde_json::Value = serde_json::from_str(&hello).unwrap();
            assert_eq!(hello_json["kind"], "Snapshot");
        }

        let wrong_phase = phase_action_combat_move(Vec::new());
        let wrong_json = serde_json::to_string(&ws_draft_message(0, "wrong-phase".into(), Some(wrong_phase))).unwrap();
        ws_a.send(WsMessage::Text(wrong_json.into())).await.expect("send mismatched-phase draft");

        let purchase = phase_action_purchase(purchases_from_units(unit_stacks_from_wire([])));
        let draft_json = serde_json::to_string(&ws_draft_message(0, "purchase-1".into(), Some(purchase.clone()))).unwrap();
        ws_a.send(WsMessage::Text(draft_json.into())).await.expect("send purchase draft");

        let received = match ws_b.next().await {
            Some(Ok(WsMessage::Text(text))) => text,
            other => panic!("expected draft fan-out on B, got {other:?}"),
        };
        let received_json: serde_json::Value = serde_json::from_str(&received).unwrap();
        assert_eq!(received_json["kind"], "Draft");
        assert_eq!(received_json["history_len"], 0);
        assert_eq!(received_json["slug"], "purchase-1");
        assert_eq!(received_json["action"]["kind"], "Purchase");

        // Same slug is rejected at the server (no second fan-out).
        let dup_json = serde_json::to_string(&ws_draft_message(0, "purchase-1".into(), Some(purchase.clone()))).unwrap();
        ws_a.send(WsMessage::Text(dup_json.into())).await.expect("send duplicate-slug draft");

        // Actor A also receives the echo; drain it so the commit snapshot is next.
        let echoed = match ws_a.next().await {
            Some(Ok(WsMessage::Text(text))) => text,
            other => panic!("expected draft echo on A, got {other:?}"),
        };
        let echoed_json: serde_json::Value = serde_json::from_str(&echoed).unwrap();
        assert_eq!(echoed_json["kind"], "Draft");
        assert_eq!(echoed_json["slug"], "purchase-1");

        // B must not see a second draft from the duplicate slug (next frame is the commit Snapshot).
        let message = action_signing_message(&game_id, 0, &purchase).unwrap();
        let signature = signing[0].sign(&message);
        let play = SignedPhaseAction {
            action: purchase,
            signature: STANDARD_NO_PAD.encode(signature.to_bytes()),
            history_len: 0,
        };
        let PlayActionResponse::Ok(played) = app_state.play_action(game_id.clone(), play).await else {
            panic!("play_action failed");
        };
        assert_eq!(played.history.len(), 1);

        for (label, ws) in [("A", &mut ws_a), ("B", &mut ws_b)] {
            let pushed = match ws.next().await {
                Some(Ok(WsMessage::Text(text))) => text,
                other => panic!("expected commit snapshot on {label}, got {other:?}"),
            };
            let pushed_json: serde_json::Value = serde_json::from_str(&pushed).unwrap();
            assert_eq!(pushed_json["kind"], "Snapshot");
            assert_eq!(pushed_json["game"]["history"].as_array().unwrap().len(), 1);
        }

        let (mut ws_c, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/games/{game_id}/ws")).await.expect("websocket connect C");
        let hello_c = match ws_c.next().await {
            Some(Ok(WsMessage::Text(text))) => text,
            other => panic!("expected hello snapshot on C, got {other:?}"),
        };
        let hello_c_json: serde_json::Value = serde_json::from_str(&hello_c).unwrap();
        assert_eq!(hello_c_json["kind"], "Snapshot");
        assert_eq!(hello_c_json["game"]["history"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn filesystem_store_survives_memory_cache_eviction() {
        let dir = std::env::temp_dir().join(format!("axis-game-store-{}", Uuid::new_v4()));
        let store = Arc::new(axis_store::FsGameStore::new(&dir));
        let (library, base) = tiny_test_library();
        let app_state = ApiState::new(library, store, true, TEST_CACHE_MAX_CAPACITY, None);

        let (signing, request) = sample_keys(base.rules.powers.additional_properties.len());
        let CreateGameResponse::Ok(created) = app_state.create_game(request).await else {
            panic!("create_game failed");
        };
        let game_id = created.id.clone();

        let action = phase_action_purchase(purchases_from_units(unit_stacks_from_wire([])));
        let message = action_signing_message(&game_id, 0, &action).unwrap();
        let signature = signing[0].sign(&message);
        let play = SignedPhaseAction {
            action,
            signature: STANDARD_NO_PAD.encode(signature.to_bytes()),
            history_len: 0,
        };
        let PlayActionResponse::Ok(played) = app_state.play_action(game_id.clone(), play).await else {
            panic!("play_action failed");
        };
        assert_eq!(played.history.len(), 1);
        assert_eq!(played.roll_log, created.roll_log); // purchase alone mints no batches

        // Simulate process restart: drop the hot cache, keep the filesystem store.
        app_state.inner.games.clear().await;

        let GetGameResponse::Ok(reloaded) = app_state.get_game(game_id.clone()).await else {
            panic!("get_game after eviction failed");
        };
        assert_eq!(reloaded.history.len(), 1);
        assert_eq!(serde_json::to_value(&reloaded.history).unwrap(), serde_json::to_value(&played.history).unwrap());

        let action2 = axis_engine::domain::api::convert::test::empty_combat_move();
        let message = action_signing_message(&game_id, 1, &action2).unwrap();
        let signature = signing[0].sign(&message);
        let play2 = SignedPhaseAction {
            action: action2,
            signature: STANDARD_NO_PAD.encode(signature.to_bytes()),
            history_len: 1,
        };
        let PlayActionResponse::Ok(played2) = app_state.play_action(game_id.clone(), play2).await else {
            panic!("play_action after reload failed");
        };
        assert_eq!(played2.history.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn persisted_draft_survives_memory_cache_eviction() {
        let dir = std::env::temp_dir().join(format!("axis-game-store-draft-{}", Uuid::new_v4()));
        let (library, base) = tiny_test_library();
        let app_state = ApiState::new(library, Arc::new(axis_store::FsGameStore::new(&dir)), true, TEST_CACHE_MAX_CAPACITY, None);

        let (_signing, request) = sample_keys(base.rules.powers.additional_properties.len());
        let CreateGameResponse::Ok(created) = app_state.create_game(request).await else {
            panic!("create_game failed");
        };
        let game_id = Uuid::parse_str(&created.id).unwrap();
        let purchase = phase_action_purchase(purchases_from_units(unit_stacks_from_wire([])));

        {
            let shared = app_state.inner.games.get(game_id).await.expect("get").expect("cached");
            let mut entry = shared.write().await;
            entry.latest_draft = Some((0, "purchase-1".into(), Some(purchase.clone())));
            let record = entry.to_persisted(game_id);
            assert_eq!(record.v, axis_store::PersistedGame::VERSION);
            assert_eq!(record.latest_draft.as_ref().map(|d| d.slug.as_str()), Some("purchase-1"));
            app_state.inner.games.save(&game_id, &entry).await.expect("persist draft");
        }

        app_state.inner.games.clear().await;
        assert!(app_state.inner.games.get(game_id).await.expect("ensure").is_some());

        {
            let shared = app_state.inner.games.get(game_id).await.expect("get").expect("rehydrated");
            let entry = shared.read().await;
            let (history_len, slug, action) = entry.latest_draft.as_ref().expect("draft restored");
            assert_eq!(*history_len, 0);
            assert_eq!(slug, "purchase-1");
            assert_eq!(serde_json::to_value(action).unwrap(), serde_json::to_value(&Some(purchase)).unwrap());
        }

        {
            let shared = app_state.inner.games.get(game_id).await.expect("get").expect("cached");
            let mut entry = shared.write().await;
            entry.latest_draft = None;
            drop(entry);
            let entry = shared.read().await;
            app_state.inner.games.save(&game_id, &entry).await.expect("persist cleared draft");
        }
        app_state.inner.games.clear().await;
        assert!(app_state.inner.games.get(game_id).await.expect("ensure after clear").is_some());
        {
            let shared = app_state.inner.games.get(game_id).await.expect("get").expect("rehydrated");
            let entry = shared.read().await;
            assert!(entry.latest_draft.is_none());
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn edition_fixture_test_state(store: Arc<dyn GameStore>) -> (ApiState, Arc<GameConfig>) {
        let library = axis_engine::domain::rules::test::edition_fixture_library();
        let derivation = expand_profile(&library, "edition", &std::collections::BTreeMap::new()).expect("expand");
        let base = Arc::new(compose_derivation(&library, &derivation).expect("compose"));
        let state = ApiState::new(library, store, true, TEST_CACHE_MAX_CAPACITY, None);
        (state, base)
    }

    fn request_with_profile_selections(n: usize, selections: &[(&str, &str)]) -> CreateGameRequest {
        let library = axis_engine::domain::rules::test::edition_fixture_library();
        let map = selections.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let derivation = expand_profile(&library, "edition", &map).expect("expand");
        sample_keys_with_derivation(n, derivation).1
    }

    #[tokio::test]
    async fn derivation_create_and_resume_applies_larry_harris() {
        let dir = std::env::temp_dir().join(format!("axis-game-store-opts-{}", Uuid::new_v4()));
        let store = Arc::new(axis_store::FsGameStore::new(&dir));
        let (app_state, base) = edition_fixture_test_state(store);

        let request = request_with_profile_selections(base.rules.powers.additional_properties.len(), &[("initial_setup", "larry_harris")]);
        let CreateGameResponse::Ok(created) = app_state.create_game(request).await else {
            panic!("create_game with larry_harris failed");
        };
        let game_id = Uuid::parse_str(&created.id).unwrap();

        {
            let shared = app_state.inner.games.get(game_id).await.expect("get").expect("cached");
            let entry = shared.read().await;
            assert!(entry.derivation.layers.iter().any(|layer| {
                matches!(
                    layer,
                    GameConfigDerivationLayer::GameConfigLayerReference(GameConfigLayerReference {
                        component
                    }) if component == "edition/larry_harris"
                )
            }));
            assert_ne!(
                serde_json::to_value(&entry.game_config_arc().setup.units).unwrap(),
                serde_json::to_value(&base.setup.units).unwrap()
            );
            assert!(!Arc::ptr_eq(entry.game_config_arc(), &base));
        }

        app_state.inner.games.clear().await;
        let GetGameResponse::Ok(_) = app_state.get_game(created.id.clone()).await else {
            panic!("resume after eviction failed");
        };
        {
            let shared = app_state.inner.games.get(game_id).await.expect("get").expect("rehydrated");
            let entry = shared.read().await;
            assert!(entry.derivation.layers.iter().any(|layer| {
                matches!(
                    layer,
                    GameConfigDerivationLayer::GameConfigLayerReference(GameConfigLayerReference {
                        component
                    }) if component == "edition/larry_harris"
                )
            }));
            assert_ne!(
                serde_json::to_value(&entry.game_config_arc().setup.units).unwrap(),
                serde_json::to_value(&base.setup.units).unwrap()
            );
        }

        let GetGameConfigResponse::Ok(config) = app_state.get_game_config(created.id.clone(), None).await else {
            panic!("get_game_config failed");
        };
        assert!(!config.setup.units.additional_properties.contains_key("0"));
        assert_eq!(
            config.rules.options.as_ref().and_then(|r| r.dice_mode.clone()).unwrap_or(DiceMode::Normal),
            DiceMode::Normal
        );
        assert!(!config.rules.options.as_ref().is_some_and(|r| r.sbr_escorts_interceptors));
        assert!(config.geometry.is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn get_game_config_returns_behavioral_flags() {
        let (app_state, base) = edition_fixture_test_state(Arc::new(axis_store::MemoryGameStore::new()));
        let request = request_with_profile_selections(
            base.rules.powers.additional_properties.len(),
            &[("dice_mode", "LowLuck"), ("sbr_escorts", "on")],
        );
        let CreateGameResponse::Ok(created) = app_state.create_game(request).await else {
            panic!("create_game with behavioral flags failed");
        };

        let GetGameConfigResponse::Ok(config) = app_state.get_game_config(created.id, None).await else {
            panic!("get_game_config failed");
        };
        assert_eq!(config.rules.options.as_ref().and_then(|r| r.dice_mode.clone()), Some(DiceMode::LowLuck));
        assert!(config.rules.options.as_ref().is_some_and(|r| r.sbr_escorts_interceptors));
        assert!(!config.rules.powers.additional_properties.is_empty());
        assert!(!config.name.is_empty());
        assert!(config.geometry.is_some());
    }

    #[tokio::test]
    async fn create_without_en_strings_is_400() {
        let mut library = ComponentLibrary::default();
        let mut document: serde_json::Value = serde_json::from_str(include_str!("../../test_config/components/tiny/base.json")).expect("tiny/base");
        document.as_object_mut().expect("object").remove("strings");
        library.insert_component("tiny/nostings", document).expect("insert");
        let err = compose_derivation(
            &library,
            &GameConfigDerivation {
                layers: vec![GameConfigDerivationLayer::GameConfigLayerReference(GameConfigLayerReference {
                    component: "tiny/nostings".into(),
                })],
            },
        )
        .expect_err("missing en");
        assert!(err.to_string().contains("missing strings locale"), "{err}");
    }

    #[tokio::test]
    async fn get_game_config_rejects_missing_locale() {
        let (app_state, base) = edition_fixture_test_state(Arc::new(axis_store::MemoryGameStore::new()));
        let request = request_with_profile_selections(base.rules.powers.additional_properties.len(), &[]);
        let CreateGameResponse::Ok(created) = app_state.create_game(request).await else {
            panic!("create_game failed");
        };
        let GetGameConfigResponse::BadRequest(err) = app_state.get_game_config(created.id, Some("fr".into())).await else {
            panic!("expected BadRequest for missing locale");
        };
        assert!(err.error.contains("missing strings locale `fr`"), "{err:?}");
    }

    #[tokio::test]
    async fn distinct_derivations_own_distinct_arcs() {
        let (app_state, base) = edition_fixture_test_state(Arc::new(axis_store::MemoryGameStore::new()));
        let n = base.rules.powers.additional_properties.len();

        let CreateGameResponse::Ok(larry) = app_state.create_game(request_with_profile_selections(n, &[("initial_setup", "larry_harris")])).await else {
            panic!("larry create failed");
        };
        let CreateGameResponse::Ok(straits) = app_state.create_game(request_with_profile_selections(n, &[("straits", "on")])).await else {
            panic!("straits create failed");
        };
        let CreateGameResponse::Ok(plain) = app_state.create_game(request_with_profile_selections(n, &[])).await else {
            panic!("plain create failed");
        };

        let larry_arc =
            app_state.inner.games.get(Uuid::parse_str(&larry.id).unwrap()).await.expect("get").expect("larry").read().await.game_config_arc().clone();
        let straits_arc =
            app_state.inner.games.get(Uuid::parse_str(&straits.id).unwrap()).await.expect("get").expect("straits").read().await.game_config_arc().clone();
        let plain_arc =
            app_state.inner.games.get(Uuid::parse_str(&plain.id).unwrap()).await.expect("get").expect("plain").read().await.game_config_arc().clone();
        assert!(!Arc::ptr_eq(&larry_arc, &straits_arc));
        assert!(!Arc::ptr_eq(&larry_arc, &base));
        assert!(!Arc::ptr_eq(&straits_arc, &base));
        assert_eq!(
            serde_json::to_value(&plain_arc.setup.units).unwrap(),
            serde_json::to_value(&base.setup.units).unwrap()
        );
        assert!(!Arc::ptr_eq(&plain_arc, &base));
    }

    #[tokio::test]
    async fn create_game_rejects_seat_key_count_mismatch_after_compose() {
        let (app_state, base) = edition_fixture_test_state(Arc::new(axis_store::MemoryGameStore::new()));
        let mut request = request_with_profile_selections(base.rules.powers.additional_properties.len(), &[("initial_setup", "larry_harris")]);
        request.seat_keys.pop();
        let CreateGameResponse::BadRequest(err) = app_state.create_game(request).await else {
            panic!("expected BadRequest for seat_keys mismatch");
        };
        assert!(err.error.contains("expected"), "{err:?}");
    }

    #[tokio::test]
    async fn cors_allows_vite_origin_and_credentials() {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;

        let (library, _) = tiny_test_library();
        let app = api_router(ApiState::new(
            library,
            Arc::new(axis_store::MemoryGameStore::new()),
            true,
            TEST_CACHE_MAX_CAPACITY,
            None,
        ))
        .layer(cors_layer());
        let response = app
            .oneshot(
                Request::builder()
                    .method("OPTIONS")
                    .uri("/lobby/rooms")
                    .header("Origin", "http://localhost:5173")
                    .header("Access-Control-Request-Method", "GET")
                    .header("Access-Control-Request-Headers", "content-type")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers().get("access-control-allow-origin").unwrap(), "http://localhost:5173");
        assert_eq!(response.headers().get("access-control-allow-credentials").unwrap(), "true");
        let allowed = response.headers().get("access-control-allow-headers").unwrap().to_str().unwrap().to_ascii_lowercase();
        assert!(allowed.contains("content-type"), "{allowed}");
    }

    #[tokio::test]
    async fn static_serves_spa_at_root() {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;

        let static_dir = std::env::temp_dir().join(format!("axis-static-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&static_dir).unwrap();
        std::fs::write(static_dir.join("index.html"), "<html>spa-root</html>").unwrap();

        let (library, _) = tiny_test_library();
        let app = with_static_fallback(
            api_router(ApiState::new(
                library,
                Arc::new(axis_store::MemoryGameStore::new()),
                true,
                TEST_CACHE_MAX_CAPACITY,
                None,
            )),
            Some(static_dir.clone()),
        );

        async fn get_text(app: Router, uri: &str) -> (StatusCode, String) {
            let response = app.oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap()).await.unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, String::from_utf8_lossy(&bytes).into_owned())
        }

        let (status, body) = get_text(app.clone(), "/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("spa-root"), "{body}");

        let (status, body) = get_text(app.clone(), "/rooms/abc").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("spa-root"), "{body}");

        let _ = std::fs::remove_dir_all(&static_dir);
    }

    #[tokio::test]
    async fn editor_configs_lists_profiles_and_returns_composed_document() {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;

        let config_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../config");
        let library = load_library(&config_dir).expect("load config library");
        let app = api_router(ApiState::new(
            library,
            Arc::new(axis_store::MemoryGameStore::new()),
            true,
            TEST_CACHE_MAX_CAPACITY,
            None,
        ));

        async fn get_json(app: Router, uri: &str) -> (StatusCode, serde_json::Value) {
            let response = app.oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap()).await.unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
        }

        let (status, listed) = get_json(app.clone(), "/configs").await;
        assert_eq!(status, StatusCode::OK);
        let profiles = listed.as_array().expect("profile list");
        let edition = profiles.iter().find(|profile| profile["id"] == "1942").expect("1942 profile");
        assert_eq!(edition["name"], "Axis & Allies 1942 Second Edition");

        let (status, body) = get_json(app.clone(), "/configs/1942").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body["config"]["rules"]["board"]["territories"].as_object().unwrap().len() > 0);
        assert!(body["config"]["rules"]["board"]["edges"].as_array().unwrap().len() > 0);
        let territory_names = body["config"]["strings"]["en"]["catalogs"]["territories"].as_object().unwrap();
        assert!(territory_names.len() > 0);
        assert!(territory_names["0"]["name"].as_str().unwrap().len() > 0);

        let (status, missing) = get_json(app, "/configs/missing").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(missing["error"].as_str().unwrap().contains("unknown profile"));
    }
}

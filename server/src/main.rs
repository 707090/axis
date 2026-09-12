//! HTTP server for multi-game Axis & Allies sessions (1942 ruleset).
//!
//! Seat clients can subscribe to live board updates via `GET /games/{id}/ws`, which pushes
//! full `GameResponse` JSON snapshots after successful signed `POST /games/{id}/actions` commits.

use std::collections::HashMap;
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axis_engine::domain::Session;
use axis_engine::domain::api::action_signing::action_signing_message;
use axis_engine::domain::api::convert::{self, ConvertError};
use axis_engine::domain::api::openapi_gen::server::{
    CreateGameResponse, DebugApi, DeleteGameResponse, DumpGameStateResponse, GamesApi, GetGameResponse, ListGamesServerResponse, PlayActionResponse,
    build_router,
};
use axis_engine::domain::api::openapi_gen::{CreateGameRequest, ErrorBody, GameResponse, GameState, GameStateDumpResponse, GameSummary, SignedPhaseAction};
use axis_engine::domain::loaded::LoadedRuleset;
use axis_engine::random::RollSeed;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::IntoResponse;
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

/// How many recent commit snapshots to retain for late subscribers / slow clients.
const GAME_BROADCAST_CAPACITY: usize = 32;
/// Interval for WebSocket ping frames (keeps proxies from closing idle seats).
const WS_PING_INTERVAL: Duration = Duration::from_secs(30);

struct GameEntry<'a> {
    session: Session<'a>,
    /// Verifying keys indexed by [`PowerId`](axis_engine::domain::PowerId) / catalog order.
    seat_keys: Vec<VerifyingKey>,
    /// Wire form of the pubkeys (unpadded base64), echoed on responses.
    seat_keys_wire: Vec<String>,
    /// Fan-out of serialized `GameResponse` JSON after successful commits.
    updates: broadcast::Sender<String>,
}

struct AppState {
    loaded: &'static LoadedRuleset,
    games: RwLock<HashMap<Uuid, GameEntry<'static>>>,
}

#[derive(Clone)]
struct ApiState {
    inner: Arc<AppState>,
}

fn not_found() -> ErrorBody {
    ErrorBody {
        error: "game not found".into(),
    }
}

fn parse_game_id(id: &str) -> Result<Uuid, ErrorBody> {
    Uuid::parse_str(id).map_err(|_| ErrorBody {
        error: "invalid game id".into(),
    })
}

fn game_response(id: Uuid, entry: &GameEntry<'_>) -> Result<GameResponse, ConvertError> {
    Ok(GameResponse {
        id: id.to_string(),
        state: convert::game_state_to_openapi(entry.session.catalogs, &entry.session.state)?,
        history: entry.session.history.clone(),
        roll_log: entry.session.roll_log.iter().map(RollSeed::to_hex).collect(),
        seat_keys: entry.seat_keys_wire.clone(),
    })
}

fn serialize_game_response(body: &GameResponse) -> Result<String, String> {
    serde_json::to_string(body).map_err(|err| format!("failed to serialize game response: {err}"))
}

fn publish_game_update(entry: &GameEntry<'_>, body: &GameResponse) {
    match serialize_game_response(body) {
        Ok(json) => {
            let _ = entry.updates.send(json);
        }
        Err(err) => {
            tracing::error!(error = %err, "failed to publish game update");
        }
    }
}

fn new_game_updates() -> broadcast::Sender<String> {
    broadcast::channel(GAME_BROADCAST_CAPACITY).0
}

fn decode_verifying_key(wire: &str) -> Result<VerifyingKey, String> {
    let bytes = STANDARD_NO_PAD.decode(wire.trim()).map_err(|err| format!("invalid seat key encoding: {err}"))?;
    let bytes: [u8; 32] = bytes.try_into().map_err(|bytes: Vec<u8>| format!("seat key must be 32 bytes, got {}", bytes.len()))?;
    VerifyingKey::from_bytes(&bytes).map_err(|err| format!("invalid Ed25519 public key: {err}"))
}

fn parse_seat_keys(loaded: &LoadedRuleset, request: &CreateGameRequest) -> Result<(Vec<VerifyingKey>, Vec<String>), ErrorBody> {
    let expected = loaded.catalogs.powers.len();
    if request.seat_keys.len() != expected {
        return Err(ErrorBody {
            error: format!("expected {expected} seat_keys (one per power), got {}", request.seat_keys.len()),
        });
    }
    let mut keys = Vec::with_capacity(expected);
    let mut wire = Vec::with_capacity(expected);
    for (index, raw) in request.seat_keys.iter().enumerate() {
        match decode_verifying_key(raw) {
            Ok(key) => {
                keys.push(key);
                wire.push(STANDARD_NO_PAD.encode(key.as_bytes()));
            }
            Err(err) => {
                return Err(ErrorBody {
                    error: format!("seat_keys[{index}]: {err}"),
                });
            }
        }
    }
    Ok((keys, wire))
}

fn decode_signature(wire: &str) -> Result<Signature, String> {
    let bytes = STANDARD_NO_PAD.decode(wire.trim()).map_err(|err| format!("invalid signature encoding: {err}"))?;
    let bytes: [u8; 64] = bytes.try_into().map_err(|bytes: Vec<u8>| format!("signature must be 64 bytes, got {}", bytes.len()))?;
    Ok(Signature::from_bytes(&bytes))
}

fn verify_play_signature(game_id: Uuid, entry: &GameEntry<'_>, body: &SignedPhaseAction) -> Result<(), ErrorBody> {
    let expected_len = entry.session.history.len() as u64;
    if body.history_len != expected_len {
        return Err(ErrorBody {
            error: format!("history_len mismatch: got {}, expected {expected_len}", body.history_len),
        });
    }

    let acting = entry.session.state.acting_power();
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
    Ok(())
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
    async fn dump_game_state(&self, body: GameState) -> DumpGameStateResponse {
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
        let games = self.inner.games.read().await;
        ListGamesServerResponse::Ok(games.keys().copied().map(|id| GameSummary { id: id.to_string() }).collect())
    }

    async fn create_game(&self, body: CreateGameRequest) -> CreateGameResponse {
        let (seat_keys, seat_keys_wire) = match parse_seat_keys(self.inner.loaded, &body) {
            Ok(keys) => keys,
            Err(err) => return CreateGameResponse::BadRequest(err),
        };

        let id = Uuid::new_v4();
        // Secret master seed: the source of every sub-seed this game will publish.
        let mut master = [0u8; 32];
        OsRng.fill_bytes(&mut master);
        let session = Session::secure(&self.inner.loaded.catalogs, &self.inner.loaded.ruleset, master);
        let entry = GameEntry {
            session,
            seat_keys,
            seat_keys_wire,
            updates: new_game_updates(),
        };
        let body = match game_response(id, &entry) {
            Ok(body) => body,
            Err(err) => panic!("failed to encode created game: {err}"),
        };
        self.inner.games.write().await.insert(id, entry);
        CreateGameResponse::Ok(body)
    }

    async fn get_game(&self, id: String) -> GetGameResponse {
        let id = match parse_game_id(&id) {
            Ok(id) => id,
            Err(body) => return GetGameResponse::NotFound(body),
        };
        let games = self.inner.games.read().await;
        let Some(entry) = games.get(&id) else {
            return GetGameResponse::NotFound(not_found());
        };
        match game_response(id, entry) {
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
        let id = match parse_game_id(&id) {
            Ok(id) => id,
            Err(body) => return DeleteGameResponse::NotFound(body),
        };
        if self.inner.games.write().await.remove(&id).is_some() {
            DeleteGameResponse::NoContent
        } else {
            DeleteGameResponse::NotFound(not_found())
        }
    }

    async fn play_action(&self, id: String, body: SignedPhaseAction) -> PlayActionResponse {
        let id = match parse_game_id(&id) {
            Ok(id) => id,
            Err(body) => return PlayActionResponse::NotFound(body),
        };

        let mut games = self.inner.games.write().await;
        let Some(entry) = games.get_mut(&id) else {
            return PlayActionResponse::NotFound(not_found());
        };

        if let Err(err) = verify_play_signature(id, entry, &body) {
            return PlayActionResponse::Unauthorized(err);
        }

        let SignedPhaseAction { action, .. } = body;
        if let Err(err) = entry.session.play_wire(action) {
            return PlayActionResponse::BadRequest(ErrorBody {
                error: err.format_with_catalogs(entry.session.catalogs),
            });
        }
        match game_response(id, entry) {
            Ok(body) => {
                publish_game_update(entry, &body);
                PlayActionResponse::Ok(body)
            }
            Err(err) => PlayActionResponse::BadRequest(ErrorBody {
                error: err.format_with_catalogs(entry.session.catalogs),
            }),
        }
    }
}

/// `GET /games/{id}/ws` — subscribe to full `GameResponse` JSON snapshots for a game.
async fn game_ws_handler(ws: WebSocketUpgrade, Path(id): Path<String>, State(state): State<ApiState>) -> impl IntoResponse {
    let id = match parse_game_id(&id) {
        Ok(id) => id,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };

    let (hello, rx) = {
        let games = state.inner.games.read().await;
        let Some(entry) = games.get(&id) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let body = match game_response(id, entry) {
            Ok(body) => body,
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to encode game for websocket hello");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        let hello = match serialize_game_response(&body) {
            Ok(json) => json,
            Err(err) => {
                tracing::error!(error = %err, %id, "failed to serialize game for websocket hello");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        (hello, entry.updates.subscribe())
    };

    ws.on_upgrade(move |socket| handle_game_socket(socket, hello, rx))
}

async fn handle_game_socket(mut socket: WebSocket, hello: String, mut rx: broadcast::Receiver<String>) {
    if socket.send(Message::Text(hello.into())).await.is_err() {
        return;
    }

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
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
}

fn load_ruleset() -> LoadedRuleset {
    let path =
        env::var_os("AXIS_RULESET").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../engine/config/aa_1942.json"));
    LoadedRuleset::from_json_path(&path).unwrap_or_else(|err| {
        panic!("failed to load ruleset {}: {err}", path.display());
    })
}

fn listen_addr() -> SocketAddr {
    let port = env::var("PORT").ok().or_else(|| env::var("AXIS_PORT").ok()).and_then(|s| s.parse().ok()).unwrap_or(3000u16);
    SocketAddr::from(([0, 0, 0, 0], port))
}

fn api_router(app_state: ApiState) -> Router {
    Router::new().route("/games/{id}/ws", get(game_ws_handler)).with_state(app_state.clone()).merge(build_router(app_state.clone(), app_state))
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("axis_server=info,tower_http=info"))).init();

    let loaded: &'static LoadedRuleset = Box::leak(Box::new(load_ruleset()));
    tracing::info!(
        name = %loaded.ruleset.name,
        territories = loaded.catalogs.territories.len(),
        powers = loaded.catalogs.powers.len(),
        "loaded ruleset"
    );

    let app_state = ApiState {
        inner: Arc::new(AppState {
            loaded,
            games: RwLock::new(HashMap::new()),
        }),
    };

    let cors = CorsLayer::new()
        .allow_origin([
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://127.0.0.1:5173"),
        ])
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([axum::http::header::CONTENT_TYPE]);

    let api = api_router(app_state).layer(TraceLayer::new_for_http()).layer(cors);

    let addr = listen_addr();
    tracing::info!(%addr, "listening");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap_or_else(|err| panic!("failed to bind {addr}: {err}"));

    match env::var_os("AXIS_STATIC_DIR") {
        Some(dir) => {
            let dir = PathBuf::from(dir);
            tracing::info!(path = %dir.display(), "serving static files");
            let index = dir.join("index.html");
            let serve = ServeDir::new(&dir).append_index_html_on_directories(true).fallback(ServeFile::new(index));
            let app = api.fallback_service(serve);
            axum::serve(listener, app).await.unwrap_or_else(|err| panic!("server error: {err}"));
        }
        None => {
            axum::serve(listener, api).await.unwrap_or_else(|err| panic!("server error: {err}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axis_engine::domain::api::convert::{phase_action_purchase, purchases_from_units, unit_stacks_from_wire};
    use ed25519_dalek::{Signer, SigningKey};

    fn sample_keys(n: usize) -> (Vec<SigningKey>, CreateGameRequest) {
        let mut signing = Vec::with_capacity(n);
        let mut seat_keys = Vec::with_capacity(n);
        for _ in 0..n {
            let key = SigningKey::generate(&mut OsRng);
            seat_keys.push(STANDARD_NO_PAD.encode(key.verifying_key().as_bytes()));
            signing.push(key);
        }
        (signing, CreateGameRequest { seat_keys })
    }

    fn entry_with_keys(loaded: &'static LoadedRuleset, request: &CreateGameRequest) -> GameEntry<'static> {
        let (seat_keys, seat_keys_wire) = parse_seat_keys(loaded, request).unwrap();
        GameEntry {
            session: Session::secure(&loaded.catalogs, &loaded.ruleset, [7u8; 32]),
            seat_keys,
            seat_keys_wire,
            updates: new_game_updates(),
        }
    }

    #[test]
    fn parse_seat_keys_accepts_valid_ed25519() {
        let loaded = LoadedRuleset::example_tiny();
        let (_signing, request) = sample_keys(loaded.catalogs.powers.len());
        let (keys, wire) = parse_seat_keys(&loaded, &request).unwrap();
        assert_eq!(keys.len(), loaded.catalogs.powers.len());
        assert_eq!(wire.len(), keys.len());
    }

    #[test]
    fn parse_seat_keys_rejects_wrong_count() {
        let loaded = LoadedRuleset::example_tiny();
        let err = parse_seat_keys(&loaded, &CreateGameRequest { seat_keys: vec![] }).unwrap_err();
        assert!(err.error.contains("expected"));
    }

    #[test]
    fn verify_accepts_acting_seat_and_rejects_stale_history_len() {
        let loaded: &'static LoadedRuleset = Box::leak(Box::new(LoadedRuleset::example_tiny()));
        let (signing, request) = sample_keys(loaded.catalogs.powers.len());
        let entry = entry_with_keys(loaded, &request);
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
        verify_play_signature(id, &entry, &body).unwrap();

        let mut bad = body.clone();
        bad.history_len = 1;
        assert!(verify_play_signature(id, &entry, &bad).is_err());
    }

    #[test]
    fn verify_rejects_wrong_seat_key() {
        let loaded: &'static LoadedRuleset = Box::leak(Box::new(LoadedRuleset::example_tiny()));
        let (signing, request) = sample_keys(loaded.catalogs.powers.len());
        let entry = entry_with_keys(loaded, &request);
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
        assert!(verify_play_signature(id, &entry, &body).is_err());
    }

    #[tokio::test]
    async fn websocket_hello_and_commit_push_full_game_response() {
        use futures_util::StreamExt;
        use tokio_tungstenite::tungstenite::Message as WsMessage;

        let loaded: &'static LoadedRuleset = Box::leak(Box::new(LoadedRuleset::example_tiny()));
        let app_state = ApiState {
            inner: Arc::new(AppState {
                loaded,
                games: RwLock::new(HashMap::new()),
            }),
        };

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = api_router(app_state.clone());
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let (signing, request) = sample_keys(loaded.catalogs.powers.len());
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
            assert_eq!(hello_json["id"], game_id);
            assert_eq!(hello_json["history"].as_array().unwrap().len(), 0);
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
            assert_eq!(pushed_json["id"], game_id);
            assert_eq!(pushed_json["history"].as_array().unwrap().len(), 1);
        }
    }
}

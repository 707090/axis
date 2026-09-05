//! HTTP server for multi-game Axis & Allies sessions (1942 ruleset).

use std::collections::HashMap;
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use axis_engine::domain::Session;
use axis_engine::domain::api::convert::{self, ConvertError};
use axis_engine::domain::api::openapi_gen::server::{
    CreateGameResponse, DebugApi, DeleteGameResponse, DumpGameStateResponse, GamesApi, GetGameResponse, ListGamesServerResponse, PlayActionResponse,
    build_router,
};
use axis_engine::domain::api::openapi_gen::{ErrorBody, GameResponse, GameState, GameStateDumpResponse, GameSummary, PhaseAction};
use axis_engine::domain::loaded::LoadedRuleset;
use axum::http::{HeaderValue, Method};
use tokio::sync::RwLock;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

struct AppState {
    loaded: &'static LoadedRuleset,
    games: RwLock<HashMap<Uuid, Session<'static>>>,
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

fn game_response(id: Uuid, session: &Session<'_>) -> Result<GameResponse, ConvertError> {
    Ok(GameResponse {
        id: id.to_string(),
        state: convert::game_state_to_openapi(session.catalogs, &session.ruleset.board, &session.state)?,
        history_len: u64::try_from(session.history.len()).map_err(|_| ConvertError::HistoryLenOverflow)?,
    })
}

fn debug_dump_dir() -> PathBuf {
    env::var_os("AXIS_DEBUG_DUMP_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug-dumps"))
}

#[async_trait]
impl DebugApi for ApiState {
    async fn dump_game_state(&self, body: GameState) -> DumpGameStateResponse {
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

    async fn create_game(&self) -> CreateGameResponse {
        let id = Uuid::new_v4();
        let session = Session::new(&self.inner.loaded.catalogs, &self.inner.loaded.ruleset);
        let body = game_response(id, &session).unwrap_or_else(|err| panic!("failed to encode created game: {err}"));
        self.inner.games.write().await.insert(id, session);
        CreateGameResponse::Ok(body)
    }

    async fn get_game(&self, id: String) -> GetGameResponse {
        let id = match parse_game_id(&id) {
            Ok(id) => id,
            Err(body) => return GetGameResponse::NotFound(body),
        };
        let games = self.inner.games.read().await;
        let Some(session) = games.get(&id) else {
            return GetGameResponse::NotFound(not_found());
        };
        match game_response(id, session) {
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

    async fn play_action(&self, id: String, body: PhaseAction) -> PlayActionResponse {
        let id = match parse_game_id(&id) {
            Ok(id) => id,
            Err(body) => return PlayActionResponse::NotFound(body),
        };

        let mut games = self.inner.games.write().await;
        let Some(session) = games.get_mut(&id) else {
            return PlayActionResponse::NotFound(not_found());
        };
        if let Err(err) = session.play_wire(body) {
            return PlayActionResponse::BadRequest(ErrorBody {
                error: err.format_with_catalogs(session.catalogs),
            });
        }
        match game_response(id, session) {
            Ok(body) => PlayActionResponse::Ok(body),
            Err(err) => PlayActionResponse::BadRequest(ErrorBody {
                error: err.format_with_catalogs(session.catalogs),
            }),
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
    let port = env::var("AXIS_PORT").ok().and_then(|s| s.parse().ok()).unwrap_or(3000u16);
    SocketAddr::from(([0, 0, 0, 0], port))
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

    let app = build_router(app_state.clone(), app_state).layer(TraceLayer::new_for_http()).layer(cors);

    let addr = listen_addr();
    tracing::info!(%addr, "listening");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap_or_else(|err| panic!("failed to bind {addr}: {err}"));
    axum::serve(listener, app).await.unwrap_or_else(|err| panic!("server error: {err}"));
}

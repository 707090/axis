//! HTTP server for multi-game Axis & Allies sessions (1942 ruleset).

use std::collections::HashMap;
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use axum::http::{HeaderValue, Method};
use axis::api_convert;
use axis::openapi_gen::server::{
    games_api_router, CreateGameResponse, DeleteGameResponse, GamesApi, GetGameResponse,
    ListGamesServerResponse, PlayActionResponse,
};
use axis::openapi_gen::{ErrorBody, GameSummary, PhaseAction};
use axis::{Ruleset, Session};
use tokio::sync::RwLock;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

struct AppState {
    ruleset: &'static Ruleset,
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

#[async_trait]
impl GamesApi for ApiState {
    async fn list_games(&self) -> ListGamesServerResponse {
        let games = self.inner.games.read().await;
        ListGamesServerResponse::Ok(
            games
                .keys()
                .copied()
                .map(|id| GameSummary { id })
                .collect(),
        )
    }

    async fn create_game(&self) -> CreateGameResponse {
        let id = Uuid::new_v4();
        let session = Session::new(self.inner.ruleset);
        let body = api_convert::game_response(id, &session)
            .unwrap_or_else(|err| panic!("failed to encode created game: {err}"));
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
        match api_convert::game_response(id, session) {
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

        let action = match api_convert::phase_action_to_engine(&body) {
            Ok(action) => action,
            Err(err) => {
                return PlayActionResponse::BadRequest(ErrorBody {
                    error: err.to_string(),
                });
            }
        };

        let mut games = self.inner.games.write().await;
        let Some(session) = games.get_mut(&id) else {
            return PlayActionResponse::NotFound(not_found());
        };
        if let Err(err) = session.play_recording(action, body) {
            return PlayActionResponse::BadRequest(ErrorBody {
                error: err.to_string(),
            });
        }
        match api_convert::game_response(id, session) {
            Ok(body) => PlayActionResponse::Ok(body),
            Err(err) => PlayActionResponse::BadRequest(ErrorBody {
                error: err.to_string(),
            }),
        }
    }
}

fn load_ruleset() -> Ruleset {
    let path = env::var_os("AXIS_RULESET")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config/aa_1942.json")
        });
    Ruleset::from_json_path(&path).unwrap_or_else(|err| {
        panic!("failed to load ruleset {}: {err}", path.display());
    })
}

fn listen_addr() -> SocketAddr {
    let port = env::var("AXIS_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3000u16);
    SocketAddr::from(([0, 0, 0, 0], port))
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("axis_server=info,tower_http=info")),
        )
        .init();

    let ruleset: &'static Ruleset = Box::leak(Box::new(load_ruleset()));
    tracing::info!(
        name = %ruleset.name,
        territories = ruleset.board.territories.len(),
        powers = ruleset.powers.len(),
        "loaded ruleset"
    );

    let app_state = ApiState {
        inner: Arc::new(AppState {
            ruleset,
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

    let app = games_api_router(app_state)
        .layer(TraceLayer::new_for_http())
        .layer(cors);

    let addr = listen_addr();
    tracing::info!(%addr, "listening");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|err| panic!("failed to bind {addr}: {err}"));
    axum::serve(listener, app)
        .await
        .unwrap_or_else(|err| panic!("server error: {err}"));
}

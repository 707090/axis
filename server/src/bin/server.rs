//! HTTP server for multi-game Axis & Allies sessions (1942 ruleset).

use std::collections::HashMap;
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use axis::{GameStateIds, PhaseActionIds, Ruleset, Session};
use tokio::sync::RwLock;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

struct AppState {
    ruleset: &'static Ruleset,
    games: RwLock<HashMap<Uuid, Session<'static>>>,
}

#[derive(serde::Serialize)]
struct GameSummary {
    id: Uuid,
}

#[derive(serde::Serialize)]
struct GameResponse {
    id: Uuid,
    state: GameStateIds,
    history_len: usize,
}

#[derive(serde::Serialize)]
struct ErrorBody {
    error: String,
}

enum ApiError {
    NotFound,
    BadRequest(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match self {
            ApiError::NotFound => (
                StatusCode::NOT_FOUND,
                Json(ErrorBody {
                    error: "game not found".into(),
                }),
            )
                .into_response(),
            ApiError::BadRequest(error) => {
                (StatusCode::BAD_REQUEST, Json(ErrorBody { error })).into_response()
            }
        }
    }
}

fn game_response(id: Uuid, session: &Session<'_>) -> GameResponse {
    GameResponse {
        id,
        state: GameStateIds::from_state(session.ruleset, &session.state),
        history_len: session.history.len(),
    }
}

async fn list_games(State(app): State<Arc<AppState>>) -> Json<Vec<GameSummary>> {
    let games = app.games.read().await;
    Json(
        games
            .keys()
            .copied()
            .map(|id| GameSummary { id })
            .collect(),
    )
}

async fn create_game(State(app): State<Arc<AppState>>) -> Json<GameResponse> {
    let id = Uuid::new_v4();
    let session = Session::new(app.ruleset);
    let body = game_response(id, &session);
    app.games.write().await.insert(id, session);
    Json(body)
}

async fn get_game(
    State(app): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<GameResponse>, ApiError> {
    let games = app.games.read().await;
    let session = games.get(&id).ok_or(ApiError::NotFound)?;
    Ok(Json(game_response(id, session)))
}

async fn delete_game(
    State(app): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    if app.games.write().await.remove(&id).is_some() {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::NotFound)
    }
}

async fn play_action(
    State(app): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    Json(action): Json<PhaseActionIds>,
) -> Result<Json<GameResponse>, ApiError> {
    let mut games = app.games.write().await;
    let session = games.get_mut(&id).ok_or(ApiError::NotFound)?;
    session
        .play_ids(action)
        .map_err(|err| ApiError::BadRequest(err.to_string()))?;
    Ok(Json(game_response(id, session)))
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

    let app_state = Arc::new(AppState {
        ruleset,
        games: RwLock::new(HashMap::new()),
    });

    let cors = CorsLayer::new()
        .allow_origin([
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://127.0.0.1:5173"),
        ])
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([axum::http::header::CONTENT_TYPE]);

    let app = Router::new()
        .route("/games", get(list_games).post(create_game))
        .route(
            "/games/{id}",
            get(get_game).delete(delete_game),
        )
        .route("/games/{id}/actions", post(play_action))
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(app_state);

    let addr = listen_addr();
    tracing::info!(%addr, "listening");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|err| panic!("failed to bind {addr}: {err}"));
    axum::serve(listener, app)
        .await
        .unwrap_or_else(|err| panic!("server error: {err}"));
}

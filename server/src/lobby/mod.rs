//! Lobby HTTP API: passkey players, rooms, seat claims, and host start.

mod auth;
mod presence;
pub mod types;

use std::collections::BTreeMap;
use std::time::Duration;

use axis_engine::domain::api::openapi_gen::CreateGameRequest;
use axis_engine::domain::api::openapi_gen::server::CreateGameResponse;

use axis_store::{
    GameSeat, GameSeatRoster, PLAYER_NAME_MAX_CHARS, PlayerGame, Room, RoomSeat, RoomSettings, delete_game_seat_roster, load_game_seat_roster,
    persist_game_seat_roster, sweep_expired_sessions, unix_now,
};
use axum::Json;
use axum::Router;
use axum::extract::rejection::JsonRejection;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{delete, get, patch, post, put};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use ed25519_dalek::SigningKey;
use rand::rngs::OsRng;
use tokio::sync::broadcast;
use uuid::Uuid;

use types::{
    ClaimSeatRequest, CreateRoomRequest, EnqueueRankedRequest, ErrorBody, GamePace, ProfileOption, ProfileSummary, RankedQueue, RankedQueueTicket,
    RankedQueuesResponse, RoomWsMessage, StartRoomRequest, StartRoomResponse, UpdateRoomSettingsRequest,
};

pub(crate) use auth::{Ceremony, webauthn_from_env};

use crate::ApiState;

type LobbyError = (StatusCode, Json<ErrorBody>);

const ROOM_BROADCAST_CAPACITY: usize = 64;
const ROOM_WS_PING_INTERVAL: Duration = Duration::from_secs(30);

fn unauthorized(msg: impl Into<String>) -> LobbyError {
    (StatusCode::UNAUTHORIZED, Json(ErrorBody::new(msg)))
}

fn bad_request(msg: impl Into<String>) -> LobbyError {
    (StatusCode::BAD_REQUEST, Json(ErrorBody::new(msg)))
}

fn not_found(msg: impl Into<String>) -> LobbyError {
    (StatusCode::NOT_FOUND, Json(ErrorBody::new(msg)))
}

fn forbidden(msg: impl Into<String>) -> LobbyError {
    (StatusCode::FORBIDDEN, Json(ErrorBody::new(msg)))
}

fn persist_failed(what: &str, err: String) -> LobbyError {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(ErrorBody::new(format!("failed to persist {what}: {err}"))),
    )
}

fn new_room_updates() -> broadcast::Sender<String> {
    broadcast::channel(ROOM_BROADCAST_CAPACITY).0
}

fn serialize_room_ws(message: &RoomWsMessage) -> Result<String, String> {
    serde_json::to_string(message).map_err(|err| format!("failed to serialize room websocket message: {err}"))
}

/// Resolve host/seat display names from player ids for API and WS clients.
async fn enrich_room_names(state: &ApiState, room: &mut Room) {
    if let Ok(Some(shared)) = state.inner.players.get(room.host_id).await {
        room.host_name = shared.read().await.name.clone();
    }
    for seat in &mut room.seats {
        match seat.player_id {
            Some(player_id) => {
                if let Ok(Some(shared)) = state.inner.players.get(player_id).await {
                    seat.player_name = Some(shared.read().await.name.clone());
                }
            }
            None => seat.player_name = None,
        }
    }
}

async fn room_for_clients(state: &ApiState, mut room: Room) -> Room {
    enrich_room_names(state, &mut room).await;
    room
}

async fn publish_room_snapshot(state: &ApiState, room: &Room) {
    let Ok(id) = Uuid::parse_str(&room.id) else {
        return;
    };
    let room = room_for_clients(state, room.clone()).await;
    let message = RoomWsMessage::Snapshot { room };
    let Ok(json) = serialize_room_ws(&message) else {
        tracing::error!(room_id = %id, "failed to serialize room snapshot for websocket");
        return;
    };
    let mut fans = state.inner.room_updates.write().await;
    let tx = fans.entry(id).or_insert_with(new_room_updates);
    let _ = tx.send(json);
}

async fn drop_room_updates(state: &ApiState, room_id: Uuid) {
    state.inner.room_updates.write().await.remove(&room_id);
}

fn normalize_player_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    let chars = name.chars().count();
    if name.is_empty() {
        return Err("name must not be empty".into());
    }
    if chars > PLAYER_NAME_MAX_CHARS {
        return Err(format!("name must be at most {PLAYER_NAME_MAX_CHARS} characters"));
    }
    Ok(name.to_string())
}

fn parse_room_id(id: &str) -> Result<Uuid, LobbyError> {
    Uuid::parse_str(id).map_err(|_| not_found("room not found"))
}

pub fn router(state: ApiState) -> Router {
    Router::new()
        .route("/lobby/register/options", post(auth::register_options))
        .route("/lobby/register", post(auth::register))
        .route("/lobby/login/options", post(auth::login_options))
        .route("/lobby/login", post(auth::login))
        .route("/lobby/session", get(auth::get_session).delete(auth::delete_session))
        .route("/lobby/dev/enabled", get(auth::get_dev_auth_status))
        .route("/lobby/dev/session", post(auth::create_dev_session))
        .route("/lobby/profiles", get(list_profiles))
        .route("/lobby/rooms", get(list_rooms).post(create_room))
        .route("/lobby/rooms/{id}", get(get_room))
        .route("/lobby/rooms/{id}/ws", get(room_ws_handler))
        .route("/lobby/rooms/{id}/settings", patch(update_room_settings))
        .route("/lobby/rooms/{id}/seats", post(claim_seat))
        .route("/lobby/rooms/{id}/seats/{power_id}", delete(leave_seat))
        .route("/lobby/rooms/{id}/start", post(start_room))
        .route("/lobby/games/{id}/seats", get(get_game_seat_roster))
        .route("/lobby/presence/ws", get(presence::presence_ws_handler))
        .route("/lobby/me/games", get(list_my_games))
        .route("/lobby/ranked/queues", get(list_ranked_queues))
        .route("/lobby/ranked/ticket", put(put_ranked_ticket).delete(delete_ranked_ticket))
        .with_state(state)
}

pub async fn hydrate(state: &ApiState) {
    match sweep_expired_sessions(&*state.inner.store).await {
        Ok(()) => tracing::info!("swept expired lobby sessions"),
        Err(err) => tracing::error!(error = %err, "failed to sweep expired lobby sessions"),
    }
}

async fn load_room(state: &ApiState, id: Uuid) -> Result<crate::cache::Shared<Room>, LobbyError> {
    match state.inner.rooms.get(id).await {
        Ok(Some(shared)) => Ok(shared),
        Ok(None) => Err(not_found("room not found")),
        Err(err) => {
            tracing::error!(error = %err, %id, "failed to load room");
            Err(persist_failed("room", err))
        }
    }
}

fn profile_summaries(state: &ApiState) -> Vec<ProfileSummary> {
    use axis_engine::domain::api::openapi_gen::GameConfigProfileLayer;

    let mut profiles: Vec<ProfileSummary> = state
        .inner
        .library
        .profiles()
        .map(|profile| {
            let mut options = Vec::new();
            let mut seen = std::collections::BTreeSet::new();
            for layer in &profile.layers {
                if let GameConfigProfileLayer::GameConfigProfileLayerSlot(step) = layer {
                    if let Some(option) = profile.options.additional_properties.get(&step.slot) {
                        let choices: Vec<String> = option.choices.additional_properties.keys().cloned().collect();
                        options.push(ProfileOption {
                            id: step.slot.clone(),
                            default: option.default.clone(),
                            choices,
                        });
                        seen.insert(step.slot.clone());
                    }
                }
            }
            for (id, option) in &profile.options.additional_properties {
                if seen.contains(id) {
                    continue;
                }
                let choices: Vec<String> = option.choices.additional_properties.keys().cloned().collect();
                options.push(ProfileOption {
                    id: id.clone(),
                    default: option.default.clone(),
                    choices,
                });
            }
            ProfileSummary {
                id: profile.id.clone(),
                name: profile.name.clone(),
                options,
            }
        })
        .collect();
    profiles.sort_by(|a, b| a.id.cmp(&b.id));
    profiles
}

fn seats_for_settings(state: &ApiState, settings: &RoomSettings) -> Result<Vec<RoomSeat>, LobbyError> {
    let derivation = axis_engine::domain::api::compose::expand_profile(&state.inner.library, &settings.profile_id, &settings.selections)
        .map_err(|err| bad_request(err.to_string()))?;
    let game_config = axis_engine::domain::api::compose::compose_derivation(&state.inner.library, &derivation).map_err(|err| bad_request(err.to_string()))?;
    let rules = game_config.try_rules().map_err(|err| bad_request(format!("{err:?}")))?;
    // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
    let pack =
        game_config.strings.as_ref().and_then(|packs| packs.locale("en")).ok_or_else(|| bad_request("composed game config missing strings locale `en`"))?;
    Ok(rules
        .powers
        .iter()
        .map(|(power_id, power)| RoomSeat {
            power_id: power_id.get(),
            power_name: pack.power_name(*power_id),
            alliance_id: power.alliance.get(),
            player_id: None,
            player_name: None,
        })
        .collect())
}

fn reconcile_seats(existing: &[RoomSeat], next_powers: Vec<RoomSeat>) -> Vec<RoomSeat> {
    let by_id: std::collections::HashMap<u16, &RoomSeat> = existing.iter().map(|seat| (seat.power_id, seat)).collect();
    next_powers
        .into_iter()
        .map(|mut seat| {
            if let Some(prev) = by_id.get(&seat.power_id) {
                seat.player_id = prev.player_id;
                seat.player_name = prev.player_name.clone();
            }
            seat
        })
        .collect()
}

fn validate_selections(state: &ApiState, profile_id: &str, selections: &std::collections::BTreeMap<String, String>) -> Result<(), LobbyError> {
    let Some(profile) = state.inner.library.profile(profile_id) else {
        return Err(bad_request(format!("unknown profile_id {profile_id:?}")));
    };
    for (option_id, choice_id) in selections {
        let Some(option) = profile.options.additional_properties.get(option_id) else {
            return Err(bad_request(format!("unknown option {option_id:?}")));
        };
        if !option.choices.additional_properties.contains_key(choice_id) {
            return Err(bad_request(format!("unknown choice {choice_id:?} for option {option_id}")));
        }
    }
    Ok(())
}

async fn list_profiles(State(state): State<ApiState>, _player: auth::KnownPlayer) -> Json<Vec<ProfileSummary>> {
    Json(profile_summaries(&state))
}

async fn list_rooms(State(state): State<ApiState>, _player: auth::KnownPlayer) -> Json<Vec<Room>> {
    let ids = match state.inner.rooms.list_keys().await {
        Ok(ids) => ids,
        Err(err) => {
            tracing::error!(error = %err, "failed to list rooms");
            return Json(Vec::new());
        }
    };
    let mut rooms = Vec::new();
    for id in ids {
        let Ok(Some(shared)) = state.inner.rooms.get(id).await else {
            continue;
        };
        let room = shared.read().await;
        rooms.push(room_for_clients(&state, room.clone()).await);
    }
    rooms.sort_by(|a, b| a.id.cmp(&b.id));
    Json(rooms)
}

async fn create_room(
    State(state): State<ApiState>,
    player: auth::KnownPlayer,
    body: Result<Json<CreateRoomRequest>, JsonRejection>,
) -> Result<Json<Room>, LobbyError> {
    let Json(body) = body.map_err(|err| bad_request(err.body_text()))?;
    validate_selections(&state, &body.settings.profile_id, &body.settings.selections)?;
    let seats = seats_for_settings(&state, &body.settings)?;
    let id = Uuid::new_v4();
    let room = Room {
        id: id.to_string(),
        host_id: player.id,
        host_name: player.name.clone(),
        settings: body.settings,
        seats,
    };
    state.inner.rooms.insert(id, room.clone()).await.map_err(|err| persist_failed("room", err))?;
    let room = room_for_clients(&state, room).await;
    publish_room_snapshot(&state, &room).await;
    Ok(Json(room))
}

async fn get_room(State(state): State<ApiState>, Path(id): Path<String>, _player: auth::KnownPlayer) -> Result<Json<Room>, LobbyError> {
    let id = parse_room_id(&id)?;
    let shared = load_room(&state, id).await?;
    Ok(Json(room_for_clients(&state, shared.read().await.clone()).await))
}

async fn update_room_settings(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    player: auth::KnownPlayer,
    body: Result<Json<UpdateRoomSettingsRequest>, JsonRejection>,
) -> Result<Json<Room>, LobbyError> {
    let Json(body) = body.map_err(|err| bad_request(err.body_text()))?;
    let id = parse_room_id(&id)?;
    let shared = load_room(&state, id).await?;
    let room = {
        let mut room = shared.write().await;
        if room.host_id != player.id {
            return Err(forbidden("only the host can update room settings"));
        }
        validate_selections(&state, &room.settings.profile_id, &body.selections)?;
        room.settings.selections = body.selections;
        let next_powers = seats_for_settings(&state, &room.settings)?;
        room.seats = reconcile_seats(&room.seats, next_powers);
        room.clone()
    };
    state.inner.rooms.save(&id, &room).await.map_err(|err| persist_failed("room", err))?;
    let room = room_for_clients(&state, room).await;
    publish_room_snapshot(&state, &room).await;
    Ok(Json(room))
}

async fn claim_seat(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    player: auth::KnownPlayer,
    body: Result<Json<ClaimSeatRequest>, JsonRejection>,
) -> Result<Json<Room>, LobbyError> {
    let Json(body) = body.map_err(|err| bad_request(err.body_text()))?;
    let id = parse_room_id(&id)?;
    let shared = load_room(&state, id).await?;
    let room = {
        let mut room = shared.write().await;
        let alliance_id =
            room.seats.iter().find(|seat| seat.power_id == body.power_id).map(|seat| seat.alliance_id).ok_or_else(|| not_found("seat not found"))?;
        if let Some(mine) = room.seats.iter().find(|seat| seat.player_id == Some(player.id)) {
            if mine.alliance_id != alliance_id {
                return Err(bad_request("claimed powers must share an alliance"));
            }
        }
        let seat = room.seats.iter_mut().find(|seat| seat.power_id == body.power_id).ok_or_else(|| not_found("seat not found"))?;
        if seat.player_id.is_some() {
            return Err(bad_request("seat already claimed"));
        }
        seat.player_id = Some(player.id);
        seat.player_name = Some(player.name.clone());
        room.clone()
    };
    state.inner.rooms.save(&id, &room).await.map_err(|err| persist_failed("room", err))?;
    let room = room_for_clients(&state, room).await;
    publish_room_snapshot(&state, &room).await;
    Ok(Json(room))
}

async fn leave_seat(
    State(state): State<ApiState>,
    Path((id, power_id)): Path<(String, u16)>,
    player: auth::KnownPlayer,
) -> Result<impl IntoResponse, LobbyError> {
    let id = parse_room_id(&id)?;
    let shared = load_room(&state, id).await?;
    let room = {
        let mut room = shared.write().await;
        let seat = room.seats.iter_mut().find(|seat| seat.power_id == power_id).ok_or_else(|| not_found("seat not found"))?;
        match seat.player_id {
            Some(occupant) if occupant == player.id => {
                seat.player_id = None;
                seat.player_name = None;
            }
            Some(_) => return Err(bad_request("seat is claimed by another player")),
            None => return Err(bad_request("seat is empty")),
        }
        room.clone()
    };
    state.inner.rooms.save(&id, &room).await.map_err(|err| persist_failed("room", err))?;
    publish_room_snapshot(&state, &room).await;
    Ok(StatusCode::NO_CONTENT)
}

async fn start_room(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    player: auth::KnownPlayer,
    body: Result<Option<Json<StartRoomRequest>>, JsonRejection>,
) -> Result<Json<StartRoomResponse>, LobbyError> {
    let body = body.map_err(|err| bad_request(err.body_text()))?.map(|Json(body)| body).unwrap_or_default();
    let id = parse_room_id(&id)?;
    let shared = load_room(&state, id).await?;
    let (seats, profile_id, selections) = {
        let room = shared.read().await;
        if room.host_id != player.id {
            return Err(forbidden("only the host can start this room"));
        }
        let seats = if body.hotseat {
            room.seats
                .iter()
                .map(|seat| RoomSeat {
                    power_id: seat.power_id,
                    power_name: seat.power_name.clone(),
                    alliance_id: seat.alliance_id,
                    player_id: Some(player.id),
                    player_name: Some(player.name.clone()),
                })
                .collect()
        } else {
            if room.seats.iter().any(|seat| seat.player_id.is_none()) {
                return Err(bad_request("all seats must be claimed before start"));
            }
            room.seats.clone()
        };
        (seats, room.settings.profile_id.clone(), room.settings.selections.clone())
    };

    let game_id = id.to_string();
    let derivation =
        axis_engine::domain::api::compose::expand_profile(&state.inner.library, &profile_id, &selections).map_err(|err| bad_request(err.to_string()))?;
    let mut seat_keys = Vec::with_capacity(seats.len());
    let mut issued: Vec<(Uuid, PlayerGame)> = Vec::with_capacity(seats.len());
    for seat in &seats {
        let signing = SigningKey::generate(&mut OsRng);
        let public_key = STANDARD_NO_PAD.encode(signing.verifying_key().as_bytes());
        let private_key = STANDARD_NO_PAD.encode(signing.to_bytes());
        seat_keys.push(public_key.clone());
        issued.push((
            seat.player_id.expect("seats were checked filled"),
            PlayerGame {
                game_id: game_id.clone(),
                power_id: seat.power_id,
                power_name: seat.power_name.clone(),
                ruleset_id: profile_id.clone(),
                public_key,
                private_key,
            },
        ));
    }

    let create_request = CreateGameRequest { seat_keys, derivation };
    match state.create_game_at(id, create_request).await {
        CreateGameResponse::Ok(_) => {}
        CreateGameResponse::BadRequest(err) => {
            // Peer already created the game under this room id; drop the lobby blob.
            if err.error == "game already exists" {
                if let Err(remove_err) = state.inner.rooms.remove(&id).await {
                    tracing::error!(error = %remove_err, %id, "failed to delete room after start race");
                }
                drop_room_updates(&state, id).await;
                return Err(bad_request("room already started"));
            }
            return Err(bad_request(err.error));
        }
        CreateGameResponse::InternalServerError(err) => {
            return Err((StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorBody::new(err.error))));
        }
    }

    for (player_id, game) in &issued {
        match state.inner.players.get(*player_id).await {
            Ok(Some(player_shared)) => {
                let mut occupant = player_shared.write().await;
                occupant.games.push(game.clone());
                if let Err(err) = state.inner.players.save(player_id, &occupant).await {
                    tracing::error!(error = %err, %player_id, "failed to persist player keys");
                }
            }
            Ok(None) => tracing::error!(%player_id, "player missing while attaching seat keys"),
            Err(err) => tracing::error!(error = %err, %player_id, "failed to load player for seat keys"),
        }
    }

    let mut roster_seats = BTreeMap::new();
    for seat in &seats {
        let player_id = seat.player_id.expect("seats were checked filled");
        let player_name = match state.inner.players.get(player_id).await {
            Ok(Some(shared)) => shared.read().await.name.clone(),
            Ok(None) => seat.player_name.clone().unwrap_or_else(|| player_id.to_string()),
            Err(_) => seat.player_name.clone().unwrap_or_else(|| player_id.to_string()),
        };
        roster_seats.insert(seat.power_id, GameSeat { player_id, player_name });
    }
    let roster = GameSeatRoster {
        game_id: game_id.clone(),
        seats: roster_seats,
    };
    if let Err(err) = persist_game_seat_roster(state.inner.store.as_ref(), &roster).await {
        tracing::error!(error = %err, %game_id, "failed to persist game seat roster");
    }

    if let Err(err) = state.inner.rooms.remove(&id).await {
        tracing::error!(error = %err, %id, "failed to delete room after start");
    }
    drop_room_updates(&state, id).await;

    Ok(Json(StartRoomResponse { game_id }))
}

async fn get_game_seat_roster(State(state): State<ApiState>, Path(id): Path<String>, player: auth::KnownPlayer) -> Result<Json<GameSeatRoster>, LobbyError> {
    let game_id = Uuid::parse_str(&id).map_err(|_| not_found("game seat roster not found"))?;
    let holds_seat = match state.inner.players.get(player.id).await {
        Ok(Some(shared)) => shared.read().await.games.iter().any(|game| game.game_id == id),
        Ok(None) => false,
        Err(err) => {
            tracing::error!(error = %err, player_id = %player.id, "failed to load player for seat roster auth");
            return Err((StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorBody::new("failed to authorize seat roster"))));
        }
    };
    if !holds_seat {
        return Err(forbidden("only seated players can read this game seat roster"));
    }
    match load_game_seat_roster(state.inner.store.as_ref(), game_id).await {
        Ok(Some(roster)) => Ok(Json(roster)),
        Ok(None) => Err(not_found("game seat roster not found")),
        Err(err) => {
            tracing::error!(error = %err, %game_id, "failed to load game seat roster");
            Err((StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorBody::new("failed to load game seat roster"))))
        }
    }
}

/// `GET /lobby/rooms/{id}/ws` — subscribe to `RoomWsMessage` Snapshot frames.
async fn room_ws_handler(
    ws: WebSocketUpgrade,
    Path(id): Path<String>,
    State(state): State<ApiState>,
    _player: auth::KnownPlayer,
) -> Result<impl IntoResponse, LobbyError> {
    let id = parse_room_id(&id)?;
    let shared = load_room(&state, id).await?;
    let hello = {
        let room = room_for_clients(&state, shared.read().await.clone()).await;
        serialize_room_ws(&RoomWsMessage::Snapshot { room }).map_err(|err| (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorBody::new(err))))?
    };
    let mut fans = state.inner.room_updates.write().await;
    let tx = fans.entry(id).or_insert_with(new_room_updates);
    let rx = tx.subscribe();
    drop(fans);
    Ok(ws.on_upgrade(move |socket| handle_room_socket(socket, hello, rx)))
}

async fn handle_room_socket(mut socket: WebSocket, hello: String, mut rx: broadcast::Receiver<String>) {
    if socket.send(Message::Text(hello.into())).await.is_err() {
        return;
    }

    let mut ping = tokio::time::interval(ROOM_WS_PING_INTERVAL);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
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
                    // Inbound chat / mutations deferred; ignore text for now.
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

async fn list_my_games(State(state): State<ApiState>, player: auth::KnownPlayer) -> Json<Vec<PlayerGame>> {
    match state.inner.players.get(player.id).await {
        Ok(Some(shared)) => Json(shared.read().await.games.clone()),
        Ok(None) => Json(Vec::new()),
        Err(err) => {
            tracing::error!(error = %err, player_id = %player.id, "failed to load player games");
            Json(Vec::new())
        }
    }
}

const STUB_RANKED_QUEUE_ID: &str = "1942";
const STUB_RANKED_QUEUE_ETA: &str = "~2 min";
const STUB_RANKED_QUEUE_FALLBACK_NAME: &str = "1942 Second Edition";

fn stub_ranked_queue_name(state: &ApiState) -> String {
    state.inner.library.profile(STUB_RANKED_QUEUE_ID).map(|profile| profile.name.clone()).unwrap_or_else(|| STUB_RANKED_QUEUE_FALLBACK_NAME.to_string())
}

fn validate_enqueue(body: &EnqueueRankedRequest) -> Result<(), LobbyError> {
    if body.queue_id != STUB_RANKED_QUEUE_ID {
        return Err(bad_request(format!("unknown queue_id {:?}", body.queue_id)));
    }
    match (body.pace, body.deadline) {
        (GamePace::Live, Some(_)) => Err(bad_request("deadline must be omitted when pace is live")),
        (GamePace::Live, None) => Ok(()),
        (GamePace::Async, None) => Err(bad_request("deadline is required when pace is async")),
        (GamePace::Async, Some(_)) => Ok(()),
    }
}

async fn list_ranked_queues(State(state): State<ApiState>, player: auth::KnownPlayer) -> Json<RankedQueuesResponse> {
    let tickets = state.inner.ranked_tickets.read().await;
    let players = tickets.values().filter(|ticket| ticket.queue_id == STUB_RANKED_QUEUE_ID).count() as u32;
    let ticket = tickets.get(&player.id).cloned();
    Json(RankedQueuesResponse {
        queues: vec![RankedQueue {
            id: STUB_RANKED_QUEUE_ID.to_string(),
            name: stub_ranked_queue_name(&state),
            players,
            eta: STUB_RANKED_QUEUE_ETA.to_string(),
        }],
        ticket,
    })
}

async fn put_ranked_ticket(
    State(state): State<ApiState>,
    player: auth::KnownPlayer,
    body: Result<Json<EnqueueRankedRequest>, JsonRejection>,
) -> Result<Json<RankedQueueTicket>, LobbyError> {
    let Json(body) = body.map_err(|err| bad_request(err.body_text()))?;
    validate_enqueue(&body)?;
    let ticket = RankedQueueTicket {
        queue_id: body.queue_id,
        pace: body.pace,
        deadline: body.deadline,
        queued_at_unix: unix_now(),
    };
    state.inner.ranked_tickets.write().await.insert(player.id, ticket.clone());
    Ok(Json(ticket))
}

async fn delete_ranked_ticket(State(state): State<ApiState>, player: auth::KnownPlayer) -> StatusCode {
    state.inner.ranked_tickets.write().await.remove(&player.id);
    StatusCode::NO_CONTENT
}

/// Drop player seat keys (and any leftover room blob) for a deleted game.
/// Room and game share the same uuid after start; the room is normally gone already.
pub async fn forget_game(state: &ApiState, game_id: &str) {
    match state.inner.players.list_keys().await {
        Ok(ids) => {
            for player_id in ids {
                let Ok(Some(shared)) = state.inner.players.get(player_id).await else {
                    continue;
                };
                let mut player = shared.write().await;
                let before = player.games.len();
                player.games.retain(|game| game.game_id != game_id);
                if player.games.len() != before {
                    if let Err(err) = state.inner.players.save(&player_id, &player).await {
                        tracing::error!(error = %err, %player_id, %game_id, "failed to persist player after game delete");
                    }
                }
            }
        }
        Err(err) => tracing::error!(error = %err, %game_id, "failed to list players after game delete"),
    }

    if let Ok(room_id) = Uuid::parse_str(game_id) {
        match state.inner.rooms.remove(&room_id).await {
            Ok(true) => drop_room_updates(state, room_id).await,
            Ok(false) => {}
            Err(err) => tracing::error!(error = %err, %room_id, %game_id, "failed to delete leftover room after game delete"),
        }
        if let Err(err) = delete_game_seat_roster(state.inner.store.as_ref(), room_id).await {
            tracing::error!(error = %err, %room_id, %game_id, "failed to delete game seat roster after game delete");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use axis_engine::domain::rules::test::lobby_test_library;
    use axum::body::Body;
    use axum::http::{HeaderMap, Method, Request, header};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    fn test_app() -> (ApiState, Router) {
        let library = lobby_test_library().expect("lobby test library");
        let state = ApiState::new(
            library,
            Arc::new(axis_store::MemoryGameStore::new()),
            true,
            crate::TEST_CACHE_MAX_CAPACITY,
            None,
        );
        let app = crate::api_router(state.clone());
        (state, app)
    }

    async fn call(app: &Router, req: Request<Body>) -> (StatusCode, Value) {
        let response = app.clone().oneshot(req).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        };
        (status, json)
    }

    fn json_req(method: Method, uri: &str, cookie: Option<&str>, body: Option<Value>) -> Request<Body> {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(cookie) = cookie {
            builder = builder.header(header::COOKIE, cookie);
        }
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        let bytes = body.map(|v| serde_json::to_vec(&v).unwrap()).unwrap_or_default();
        builder.body(Body::from(bytes)).unwrap()
    }

    async fn login(state: &ApiState, name: &str) -> String {
        auth::force_login(state, name).await
    }

    #[tokio::test]
    async fn session_requires_cookie_and_survives_login() {
        let (state, app) = test_app();
        let cookie = login(&state, "Alice").await;

        let (status, json) = call(&app, json_req(Method::GET, "/lobby/session", Some(&cookie), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["name"], "Alice");
        assert_eq!(json["rating"], 1000);

        let (status, _) = call(&app, json_req(Method::GET, "/lobby/session", None, None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (status, _) = call(&app, json_req(Method::GET, "/lobby/session", Some("axis_session=not-a-uuid"), None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (status, _) = call(&app, json_req(Method::DELETE, "/lobby/session", Some(&cookie), None)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = call(&app, json_req(Method::GET, "/lobby/session", Some(&cookie), None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn register_options_rejects_empty_and_overlong_names() {
        let (_state, app) = test_app();
        let (status, _) = call(&app, json_req(Method::POST, "/lobby/register/options", None, Some(json!({ "name": "   " })))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let long = "a".repeat(33);
        let (status, _) = call(&app, json_req(Method::POST, "/lobby/register/options", None, Some(json!({ "name": long })))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn register_options_sets_ceremony_cookie_and_prefers_resident_key() {
        let (_state, app) = test_app();
        let response = app.clone().oneshot(json_req(Method::POST, "/lobby/register/options", None, Some(json!({ "name": "Alice" })))).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let set_cookie = response.headers().get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        assert!(set_cookie.contains("axis_webauthn="), "{set_cookie}");
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["publicKey"]["user"]["name"], "Alice");
        assert_eq!(json["publicKey"]["authenticatorSelection"]["residentKey"], "preferred");
    }

    #[tokio::test]
    async fn login_options_sets_ceremony_cookie() {
        let (_state, app) = test_app();
        let response = app.clone().oneshot(json_req(Method::POST, "/lobby/login/options", None, None)).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let headers: &HeaderMap = response.headers();
        let set_cookie = headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("");
        assert!(set_cookie.contains("axis_webauthn="), "{set_cookie}");
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(json.get("publicKey").is_some(), "{json}");
    }

    #[tokio::test]
    async fn dev_session_mints_cookie_when_enabled_and_404_when_disabled() {
        let (_state, app) = test_app();
        let (status, json) = call(&app, json_req(Method::GET, "/lobby/dev/enabled", None, None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["enabled"], true);

        let response = app.clone().oneshot(json_req(Method::POST, "/lobby/dev/session", None, Some(json!({ "name": "DevAlice" })))).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let set_cookie = response.headers().get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        assert!(set_cookie.contains("axis_session="), "{set_cookie}");
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["name"], "DevAlice");

        let cookie = set_cookie.split(';').next().unwrap();
        let (status, session) = call(&app, json_req(Method::GET, "/lobby/session", Some(cookie), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(session["name"], "DevAlice");

        let (library, _) = crate::tiny_test_library();
        let locked = crate::api_router(ApiState::new(
            library,
            Arc::new(axis_store::MemoryGameStore::new()),
            false,
            crate::TEST_CACHE_MAX_CAPACITY,
            None,
        ));
        let (status, json) = call(&locked, json_req(Method::GET, "/lobby/dev/enabled", None, None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["enabled"], false);
        let (status, _) = call(&locked, json_req(Method::POST, "/lobby/dev/session", None, Some(json!({ "name": "Nope" })))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn profiles_list_exposes_choice_ids_only() {
        let (state, app) = test_app();
        let host = login(&state, "Host").await;

        let (status, profiles) = call(&app, json_req(Method::GET, "/lobby/profiles", Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK);
        let edition = profiles.as_array().unwrap().iter().find(|p| p["id"] == "edition").expect("edition profile");
        assert_eq!(edition["name"], "Edition Fixture");
        let option_ids: Vec<&str> = edition["options"].as_array().unwrap().iter().map(|o| o["id"].as_str().unwrap()).collect();
        assert!(option_ids.contains(&"initial_setup"));
        assert!(option_ids.contains(&"dice_mode"));
        let initial = edition["options"].as_array().unwrap().iter().find(|o| o["id"] == "initial_setup").unwrap();
        assert_eq!(initial["choices"], json!(["larry_harris", "standard"]));
        let blob = profiles.to_string();
        assert!(!blob.contains("edition/larry_harris"));
    }

    #[tokio::test]
    async fn profiles_rooms_claim_leave_and_start() {
        let (state, app) = test_app();
        let host = login(&state, "Host").await;
        let guest = login(&state, "Guest").await;

        let (status, profiles) = call(&app, json_req(Method::GET, "/lobby/profiles", Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK);
        let tiny = profiles.as_array().unwrap().iter().find(|p| p["id"] == "tiny").expect("tiny profile");
        assert_eq!(tiny["id"], "tiny");

        let (status, _) = call(
            &app,
            json_req(Method::POST, "/lobby/rooms", Some(&host), Some(json!({ "settings": { "profile_id": "nope" } }))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, room) = call(
            &app,
            json_req(Method::POST, "/lobby/rooms", Some(&host), Some(json!({ "settings": { "profile_id": "tiny" } }))),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{room}");
        assert!(room["host_id"].as_str().is_some());
        assert_eq!(room["host_name"], "Host");
        assert!(room.get("status").is_none());
        assert!(room.get("game_id").is_none());
        assert_eq!(room["settings"]["profile_id"], "tiny");
        assert_eq!(room["seats"].as_array().unwrap().len(), 2);
        assert_eq!(room["seats"][0]["power_name"], "Red Empire");
        assert_eq!(room["seats"][0]["alliance_id"], 0);
        assert_eq!(room["seats"][1]["alliance_id"], 1);
        assert!(room["seats"][0]["player_id"].is_null());
        assert!(room["seats"][0]["player_name"].is_null());
        let room_id = room["id"].as_str().unwrap().to_string();
        let host_id = room["host_id"].as_str().unwrap().to_string();

        let (status, listed) = call(&app, json_req(Method::GET, "/lobby/rooms", Some(&guest), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(listed.as_array().unwrap().len(), 1);

        let (status, _) = call(&app, json_req(Method::POST, &format!("/lobby/rooms/{room_id}/start"), Some(&guest), None)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        let (status, _) = call(&app, json_req(Method::POST, &format!("/lobby/rooms/{room_id}/start"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, claimed) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/seats"),
                Some(&host),
                Some(json!({ "power_id": 0 })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{claimed}");
        assert_eq!(claimed["seats"][0]["player_id"], host_id);
        assert_eq!(claimed["seats"][0]["player_name"], "Host");

        let (status, _) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/seats"),
                Some(&guest),
                Some(json!({ "power_id": 0 })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, _) = call(&app, json_req(Method::DELETE, &format!("/lobby/rooms/{room_id}/seats/0"), Some(&guest), None)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, _) = call(&app, json_req(Method::DELETE, &format!("/lobby/rooms/{room_id}/seats/0"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        let (status, _) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/seats"),
                Some(&host),
                Some(json!({ "power_id": 0 })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/seats"),
                Some(&guest),
                Some(json!({ "power_id": 1 })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, started) = call(&app, json_req(Method::POST, &format!("/lobby/rooms/{room_id}/start"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK, "{started}");
        let game_id = started["game_id"].as_str().unwrap();
        assert_eq!(game_id, room_id);

        let (status, listed) = call(&app, json_req(Method::GET, "/lobby/rooms", Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert!(listed.as_array().unwrap().is_empty());

        let (status, _) = call(&app, json_req(Method::GET, &format!("/lobby/rooms/{room_id}"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, games) = call(&app, json_req(Method::GET, "/lobby/me/games", Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK, "{games}");
        assert_eq!(games.as_array().unwrap().len(), 1);
        assert_eq!(games[0]["game_id"], room_id);
        assert_eq!(games[0]["power_id"], 0);
        assert_eq!(games[0]["power_name"], "Red Empire");
        assert!(!games[0]["public_key"].as_str().unwrap().is_empty());
        assert!(!games[0]["private_key"].as_str().unwrap().is_empty());

        let (status, guest_games) = call(&app, json_req(Method::GET, "/lobby/me/games", Some(&guest), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(guest_games.as_array().unwrap().len(), 1);
        assert_eq!(guest_games[0]["power_id"], 1);
        assert_eq!(guest_games[0]["game_id"], room_id);

        let (status, roster) = call(&app, json_req(Method::GET, &format!("/lobby/games/{game_id}/seats"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK, "{roster}");
        assert_eq!(roster["game_id"], game_id);
        assert_eq!(roster["seats"]["0"]["player_id"], host_id);
        assert_eq!(roster["seats"]["0"]["player_name"], "Host");
        assert_eq!(roster["seats"]["1"]["player_name"], "Guest");
        assert!(roster["seats"].as_object().unwrap().get("0").is_some());
        assert!(roster["seats"].as_object().unwrap().get("1").is_some());

        let outsider = login(&state, "Outsider").await;
        let (status, _) = call(&app, json_req(Method::GET, &format!("/lobby/games/{game_id}/seats"), Some(&outsider), None)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        let (status, game) = call(&app, json_req(Method::GET, &format!("/games/{game_id}"), None, None)).await;
        assert_eq!(status, StatusCode::OK, "{game}");
        assert_eq!(game["id"], game_id);
        assert_eq!(game["id"], room_id);

        let (status, _) = call(&app, json_req(Method::DELETE, &format!("/games/{game_id}"), None, None)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        let (status, games) = call(&app, json_req(Method::GET, "/lobby/me/games", Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK, "{games}");
        assert!(games.as_array().unwrap().is_empty());

        let (status, guest_games) = call(&app, json_req(Method::GET, "/lobby/me/games", Some(&guest), None)).await;
        assert_eq!(status, StatusCode::OK, "{guest_games}");
        assert!(guest_games.as_array().unwrap().is_empty());

        let (status, _) = call(&app, json_req(Method::GET, &format!("/lobby/games/{game_id}/seats"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let forgotten_id = Uuid::parse_str(game_id).unwrap();
        assert!(load_game_seat_roster(state.inner.store.as_ref(), forgotten_id).await.unwrap().is_none());

        let (status, _) = call(&app, json_req(Method::GET, &format!("/lobby/rooms/{room_id}"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn start_expands_larry_harris_into_derivation_layers() {
        let (state, app) = test_app();
        let host = login(&state, "Host").await;
        let guest = login(&state, "Guest").await;

        let (status, room) = call(
            &app,
            json_req(
                Method::POST,
                "/lobby/rooms",
                Some(&host),
                Some(json!({
                    "settings": {
                        "profile_id": "edition",
                        "selections": { "initial_setup": "larry_harris" }
                    }
                })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{room}");
        let room_id = room["id"].as_str().unwrap().to_string();
        let host_alliance = room["seats"][0]["alliance_id"].as_u64().unwrap();
        for seat in room["seats"].as_array().unwrap() {
            let power_id = seat["power_id"].as_u64().unwrap() as u16;
            let cookie = if seat["alliance_id"].as_u64().unwrap() == host_alliance {
                &host
            } else {
                &guest
            };
            let (status, _) = call(
                &app,
                json_req(
                    Method::POST,
                    &format!("/lobby/rooms/{room_id}/seats"),
                    Some(cookie),
                    Some(json!({ "power_id": power_id })),
                ),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
        }

        let (status, started) = call(&app, json_req(Method::POST, &format!("/lobby/rooms/{room_id}/start"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK, "{started}");
        assert_eq!(started["game_id"], room_id);
        let game_id = uuid::Uuid::parse_str(started["game_id"].as_str().unwrap()).expect("game id");
        let shared = state.inner.games.get(game_id).await.expect("get").expect("started game cached");
        let entry = shared.read().await;
        let components: Vec<&str> = entry
            .derivation
            .layers
            .iter()
            .filter_map(|layer| match layer {
                axis_engine::domain::api::openapi_gen::GameConfigDerivationLayer::GameConfigLayerReference(step) => Some(step.component.as_str()),
                axis_engine::domain::api::openapi_gen::GameConfigDerivationLayer::GameConfigLayer(_) => None,
            })
            .collect();
        assert!(components.contains(&"edition/base"));
        assert!(components.contains(&"edition/larry_harris"));
    }

    #[tokio::test]
    async fn start_omits_larry_harris_when_standard() {
        let (state, app) = test_app();
        let host = login(&state, "Host").await;
        let guest = login(&state, "Guest").await;
        let (status, room) = call(
            &app,
            json_req(
                Method::POST,
                "/lobby/rooms",
                Some(&host),
                Some(json!({
                    "settings": {
                        "profile_id": "edition",
                        "selections": { "initial_setup": "standard" }
                    }
                })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{room}");
        let room_id = room["id"].as_str().unwrap().to_string();
        let host_alliance = room["seats"][0]["alliance_id"].as_u64().unwrap();
        for seat in room["seats"].as_array().unwrap() {
            let power_id = seat["power_id"].as_u64().unwrap() as u16;
            let cookie = if seat["alliance_id"].as_u64().unwrap() == host_alliance {
                &host
            } else {
                &guest
            };
            let (status, _) = call(
                &app,
                json_req(
                    Method::POST,
                    &format!("/lobby/rooms/{room_id}/seats"),
                    Some(cookie),
                    Some(json!({ "power_id": power_id })),
                ),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
        }
        let (status, started) = call(&app, json_req(Method::POST, &format!("/lobby/rooms/{room_id}/start"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK, "{started}");
        assert_eq!(started["game_id"], room_id);
        let game_id = uuid::Uuid::parse_str(started["game_id"].as_str().unwrap()).expect("game id");
        let shared = state.inner.games.get(game_id).await.expect("get").expect("started game cached");
        let entry = shared.read().await;
        let components: Vec<&str> = entry
            .derivation
            .layers
            .iter()
            .filter_map(|layer| match layer {
                axis_engine::domain::api::openapi_gen::GameConfigDerivationLayer::GameConfigLayerReference(step) => Some(step.component.as_str()),
                axis_engine::domain::api::openapi_gen::GameConfigDerivationLayer::GameConfigLayer(_) => None,
            })
            .collect();
        assert!(components.contains(&"edition/base"));
        assert!(!components.contains(&"edition/larry_harris"));
    }

    #[tokio::test]
    async fn claim_seat_rejects_cross_alliance_powers_for_same_player() {
        let (state, app) = test_app();
        let host = login(&state, "Host").await;

        let (status, room) = call(
            &app,
            json_req(Method::POST, "/lobby/rooms", Some(&host), Some(json!({ "settings": { "profile_id": "tiny" } }))),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{room}");
        let room_id = room["id"].as_str().unwrap().to_string();
        assert_ne!(room["seats"][0]["alliance_id"], room["seats"][1]["alliance_id"]);

        let (status, _) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/seats"),
                Some(&host),
                Some(json!({ "power_id": 0 })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, body) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/seats"),
                Some(&host),
                Some(json!({ "power_id": 1 })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["error"], "claimed powers must share an alliance");
    }

    #[tokio::test]
    async fn start_hotseat_assigns_every_seat_to_host() {
        let (state, app) = test_app();
        let host = login(&state, "Host").await;
        let guest = login(&state, "Guest").await;

        let (status, room) = call(
            &app,
            json_req(Method::POST, "/lobby/rooms", Some(&host), Some(json!({ "settings": { "profile_id": "tiny" } }))),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{room}");
        let room_id = room["id"].as_str().unwrap().to_string();
        let seat_count = room["seats"].as_array().unwrap().len();
        assert!(seat_count >= 2);
        assert!(room["seats"].as_array().unwrap().iter().all(|seat| seat["player_id"].is_null()));

        let (status, _) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/start"),
                Some(&guest),
                Some(json!({ "hotseat": true })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        let (status, started) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/start"),
                Some(&host),
                Some(json!({ "hotseat": true })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{started}");
        assert_eq!(started["game_id"], room_id);

        let (status, games) = call(&app, json_req(Method::GET, "/lobby/me/games", Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK, "{games}");
        let games = games.as_array().unwrap();
        assert_eq!(games.len(), seat_count);
        assert!(games.iter().all(|game| game["game_id"] == room_id));

        let (status, roster) = call(&app, json_req(Method::GET, &format!("/lobby/games/{room_id}/seats"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK, "{roster}");
        assert_eq!(roster["seats"].as_object().unwrap().len(), seat_count);
        assert!(roster["seats"].as_object().unwrap().values().all(|seat| seat["player_name"] == "Host"));
    }

    #[tokio::test]
    async fn host_patches_selections_and_reconciles_removed_power_seat() {
        let (state, app) = test_app();
        let host = login(&state, "Host").await;
        let guest = login(&state, "Guest").await;

        let (status, room) = call(
            &app,
            json_req(Method::POST, "/lobby/rooms", Some(&host), Some(json!({ "settings": { "profile_id": "tiny" } }))),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{room}");
        let room_id = room["id"].as_str().unwrap().to_string();
        assert_eq!(room["seats"].as_array().unwrap().len(), 2);

        let (status, _) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/seats"),
                Some(&host),
                Some(json!({ "power_id": 0 })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/seats"),
                Some(&guest),
                Some(json!({ "power_id": 1 })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, _) = call(
            &app,
            json_req(
                Method::PATCH,
                &format!("/lobby/rooms/{room_id}/settings"),
                Some(&guest),
                Some(json!({ "selections": { "force": "solo" } })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        let (status, patched) = call(
            &app,
            json_req(
                Method::PATCH,
                &format!("/lobby/rooms/{room_id}/settings"),
                Some(&host),
                Some(json!({ "selections": { "force": "solo" } })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{patched}");
        assert_eq!(patched["settings"]["selections"]["force"], "solo");
        assert_eq!(patched["seats"].as_array().unwrap().len(), 1);
        assert_eq!(patched["seats"][0]["power_id"], 0);
        assert_eq!(patched["seats"][0]["player_name"], "Host");
    }

    #[tokio::test]
    async fn room_ws_hello_and_claim_fan_out() {
        use futures_util::StreamExt;
        use tokio_tungstenite::tungstenite::Message as WsMessage;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        use tokio_tungstenite::tungstenite::http::header::COOKIE;

        let (state, app) = test_app();
        let host = login(&state, "Host").await;
        let guest = login(&state, "Guest").await;

        let (status, room) = call(
            &app,
            json_req(Method::POST, "/lobby/rooms", Some(&host), Some(json!({ "settings": { "profile_id": "tiny" } }))),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{room}");
        let room_id = room["id"].as_str().unwrap().to_string();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let live = crate::api_router(state.clone());
        tokio::spawn(async move {
            axum::serve(listener, live).await.unwrap();
        });

        async fn connect_room_ws(
            addr: std::net::SocketAddr,
            room_id: &str,
            cookie: &str,
        ) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
            let mut req = format!("ws://{addr}/lobby/rooms/{room_id}/ws").into_client_request().unwrap();
            req.headers_mut().insert(COOKIE, cookie.parse().unwrap());
            let (ws, _) = tokio_tungstenite::connect_async(req).await.expect("room websocket connect");
            ws
        }

        let mut ws_a = connect_room_ws(addr, &room_id, &host).await;
        let mut ws_b = connect_room_ws(addr, &room_id, &guest).await;

        for (label, ws) in [("A", &mut ws_a), ("B", &mut ws_b)] {
            let hello = match ws.next().await {
                Some(Ok(WsMessage::Text(text))) => text,
                other => panic!("expected hello text on {label}, got {other:?}"),
            };
            let hello_json: Value = serde_json::from_str(&hello).unwrap();
            assert_eq!(hello_json["kind"], "Snapshot");
            assert_eq!(hello_json["room"]["id"], room_id);
            assert!(hello_json["room"]["seats"][0]["player_name"].is_null());
        }

        let (status, _) = call(
            &app,
            json_req(
                Method::POST,
                &format!("/lobby/rooms/{room_id}/seats"),
                Some(&host),
                Some(json!({ "power_id": 0 })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        for (label, ws) in [("A", &mut ws_a), ("B", &mut ws_b)] {
            let pushed = match ws.next().await {
                Some(Ok(WsMessage::Text(text))) => text,
                other => panic!("expected claim snapshot on {label}, got {other:?}"),
            };
            let pushed_json: Value = serde_json::from_str(&pushed).unwrap();
            assert_eq!(pushed_json["kind"], "Snapshot");
            assert_eq!(pushed_json["room"]["seats"][0]["player_name"], "Host");
        }

        let (status, _) = call(
            &app,
            json_req(
                Method::PATCH,
                &format!("/lobby/rooms/{room_id}/settings"),
                Some(&host),
                Some(json!({ "selections": { "force": "dual" } })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        for (label, ws) in [("A", &mut ws_a), ("B", &mut ws_b)] {
            let pushed = match ws.next().await {
                Some(Ok(WsMessage::Text(text))) => text,
                other => panic!("expected settings snapshot on {label}, got {other:?}"),
            };
            let pushed_json: Value = serde_json::from_str(&pushed).unwrap();
            assert_eq!(pushed_json["kind"], "Snapshot");
            assert_eq!(pushed_json["room"]["settings"]["selections"]["force"], "dual");
        }
    }

    #[tokio::test]
    async fn presence_ws_hello_refcount_and_offline() {
        use futures_util::StreamExt;
        use tokio_tungstenite::tungstenite::Message as WsMessage;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        use tokio_tungstenite::tungstenite::http::header::COOKIE;

        let (state, app) = test_app();
        let alice = login(&state, "Alice").await;
        let bob = login(&state, "Bob").await;
        let alice_id = {
            let (status, session) = call(&app, json_req(Method::GET, "/lobby/session", Some(&alice), None)).await;
            assert_eq!(status, StatusCode::OK);
            session["id"].as_str().unwrap().to_string()
        };
        let bob_id = {
            let (status, session) = call(&app, json_req(Method::GET, "/lobby/session", Some(&bob), None)).await;
            assert_eq!(status, StatusCode::OK);
            session["id"].as_str().unwrap().to_string()
        };

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let live = crate::api_router(state.clone());
        tokio::spawn(async move {
            axum::serve(listener, live).await.unwrap();
        });

        async fn connect_presence_ws(
            addr: std::net::SocketAddr,
            cookie: &str,
        ) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
            let mut req = format!("ws://{addr}/lobby/presence/ws").into_client_request().unwrap();
            req.headers_mut().insert(COOKIE, cookie.parse().unwrap());
            let (ws, _) = tokio_tungstenite::connect_async(req).await.expect("presence websocket connect");
            ws
        }

        let mut alice_a = connect_presence_ws(addr, &alice).await;
        let hello_a = match alice_a.next().await {
            Some(Ok(WsMessage::Text(text))) => text,
            other => panic!("expected Alice hello, got {other:?}"),
        };
        let hello_a_json: Value = serde_json::from_str(&hello_a).unwrap();
        assert_eq!(hello_a_json["kind"], "Snapshot");
        assert_eq!(hello_a_json["statuses"][&alice_id], "online");

        let mut bob_ws = connect_presence_ws(addr, &bob).await;
        let hello_b = match bob_ws.next().await {
            Some(Ok(WsMessage::Text(text))) => text,
            other => panic!("expected Bob hello, got {other:?}"),
        };
        let hello_b_json: Value = serde_json::from_str(&hello_b).unwrap();
        assert_eq!(hello_b_json["kind"], "Snapshot");
        let statuses = hello_b_json["statuses"].as_object().unwrap();
        assert_eq!(statuses.len(), 2);
        assert_eq!(statuses[&alice_id], "online");
        assert_eq!(statuses[&bob_id], "online");

        let bob_online = match alice_a.next().await {
            Some(Ok(WsMessage::Text(text))) => text,
            other => panic!("expected Bob online update on Alice, got {other:?}"),
        };
        let bob_online_json: Value = serde_json::from_str(&bob_online).unwrap();
        assert_eq!(bob_online_json["kind"], "Update");
        assert_eq!(bob_online_json["player_id"], bob_id);
        assert_eq!(bob_online_json["status"], "online");

        let mut alice_b = connect_presence_ws(addr, &alice).await;
        let hello_ab = match alice_b.next().await {
            Some(Ok(WsMessage::Text(text))) => text,
            other => panic!("expected Alice second-tab hello, got {other:?}"),
        };
        let hello_ab_json: Value = serde_json::from_str(&hello_ab).unwrap();
        assert_eq!(hello_ab_json["kind"], "Snapshot");
        assert_eq!(hello_ab_json["statuses"].as_object().unwrap().len(), 2);

        // Closing the first Alice tab must not mark Alice offline while the second tab remains.
        alice_a.close(None).await.expect("close Alice tab A");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(state.inner.presence_conns.read().await.contains_key(&Uuid::parse_str(&alice_id).unwrap()));

        alice_b.close(None).await.expect("close Alice tab B");
        let alice_offline = match bob_ws.next().await {
            Some(Ok(WsMessage::Text(text))) => text,
            other => panic!("expected Alice offline update on Bob, got {other:?}"),
        };
        let alice_offline_json: Value = serde_json::from_str(&alice_offline).unwrap();
        assert_eq!(alice_offline_json["kind"], "Update");
        assert_eq!(alice_offline_json["player_id"], alice_id);
        assert_eq!(alice_offline_json["status"], "offline");
        assert!(!state.inner.presence_conns.read().await.contains_key(&Uuid::parse_str(&alice_id).unwrap()));
    }

    #[tokio::test]
    async fn unknown_session_is_unauthorized_on_lobby_routes() {
        let (_state, app) = test_app();
        let (status, _) = call(
            &app,
            json_req(Method::GET, "/lobby/rooms", Some("axis_session=00000000-0000-0000-0000-000000000000"), None),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn lobby_persists_across_cache_clear() {
        let dir = std::env::temp_dir().join(format!("axis-lobby-store-{}", Uuid::new_v4()));
        let store = Arc::new(axis_store::FsGameStore::new(&dir));
        let library = lobby_test_library().expect("lobby test library");
        let state = ApiState::new(library, store.clone(), true, crate::TEST_CACHE_MAX_CAPACITY, None);
        let app = crate::api_router(state.clone());

        let host = login(&state, "Host").await;
        let (status, room) = call(
            &app,
            json_req(Method::POST, "/lobby/rooms", Some(&host), Some(json!({ "settings": { "profile_id": "tiny" } }))),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let room_id = room["id"].as_str().unwrap().to_string();

        state.inner.players.clear().await;
        state.inner.sessions.clear().await;
        state.inner.rooms.clear().await;

        let (status, json) = call(&app, json_req(Method::GET, "/lobby/session", Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["name"], "Host");

        let (status, detail) = call(&app, json_req(Method::GET, &format!("/lobby/rooms/{room_id}"), Some(&host), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(detail["id"], room_id);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ranked_queues_require_session() {
        let (_state, app) = test_app();
        let (status, _) = call(&app, json_req(Method::GET, "/lobby/ranked/queues", None, None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = call(
            &app,
            json_req(Method::PUT, "/lobby/ranked/ticket", None, Some(json!({ "queue_id": "1942", "pace": "live" }))),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = call(&app, json_req(Method::DELETE, "/lobby/ranked/ticket", None, None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn ranked_list_enqueue_cancel_and_validation() {
        let (state, app) = test_app();
        let alice = login(&state, "Alice").await;
        let bob = login(&state, "Bob").await;

        let (status, json) = call(&app, json_req(Method::GET, "/lobby/ranked/queues", Some(&alice), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["queues"].as_array().unwrap().len(), 1);
        assert_eq!(json["queues"][0]["id"], "1942");
        assert_eq!(json["queues"][0]["players"], 0);
        assert_eq!(json["queues"][0]["eta"], "~2 min");
        assert!(json["ticket"].is_null());
        assert!(!json["queues"][0]["name"].as_str().unwrap().is_empty());

        let (status, ticket) = call(
            &app,
            json_req(
                Method::PUT,
                "/lobby/ranked/ticket",
                Some(&alice),
                Some(json!({ "queue_id": "1942", "pace": "live" })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ticket["queue_id"], "1942");
        assert_eq!(ticket["pace"], "live");
        assert!(ticket.get("deadline").is_none() || ticket["deadline"].is_null());
        assert!(ticket["queued_at_unix"].as_i64().unwrap() > 0);

        let (status, json) = call(&app, json_req(Method::GET, "/lobby/ranked/queues", Some(&alice), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["queues"][0]["players"], 1);
        assert_eq!(json["ticket"]["queue_id"], "1942");
        assert_eq!(json["ticket"]["pace"], "live");

        let (status, ticket) = call(
            &app,
            json_req(
                Method::PUT,
                "/lobby/ranked/ticket",
                Some(&alice),
                Some(json!({ "queue_id": "1942", "pace": "async", "deadline": "48h" })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ticket["pace"], "async");
        assert_eq!(ticket["deadline"], "48h");

        let (status, _) = call(
            &app,
            json_req(
                Method::PUT,
                "/lobby/ranked/ticket",
                Some(&bob),
                Some(json!({ "queue_id": "1942", "pace": "live" })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (status, json) = call(&app, json_req(Method::GET, "/lobby/ranked/queues", Some(&bob), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["queues"][0]["players"], 2);

        let (status, _) = call(
            &app,
            json_req(
                Method::PUT,
                "/lobby/ranked/ticket",
                Some(&alice),
                Some(json!({ "queue_id": "nope", "pace": "live" })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, _) = call(
            &app,
            json_req(
                Method::PUT,
                "/lobby/ranked/ticket",
                Some(&alice),
                Some(json!({ "queue_id": "1942", "pace": "async" })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, _) = call(
            &app,
            json_req(
                Method::PUT,
                "/lobby/ranked/ticket",
                Some(&alice),
                Some(json!({ "queue_id": "1942", "pace": "live", "deadline": "24h" })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let (status, _) = call(&app, json_req(Method::DELETE, "/lobby/ranked/ticket", Some(&alice), None)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, json) = call(&app, json_req(Method::GET, "/lobby/ranked/queues", Some(&alice), None)).await;
        assert_eq!(status, StatusCode::OK);
        assert!(json["ticket"].is_null());
        assert_eq!(json["queues"][0]["players"], 1);

        let (status, _) = call(&app, json_req(Method::DELETE, "/lobby/ranked/ticket", Some(&alice), None)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
}

//! Account presence WebSocket (`GET /lobby/presence/ws`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::IntoResponse;
use uuid::Uuid;

use super::auth::KnownPlayer;
use super::types::{PresenceStatus, PresenceWsMessage};
use crate::ApiState;

const PRESENCE_WS_PING_INTERVAL: Duration = Duration::from_secs(30);

fn serialize_presence_ws(message: &PresenceWsMessage) -> Result<String, String> {
    serde_json::to_string(message).map_err(|err| format!("failed to serialize presence websocket message: {err}"))
}

fn presence_statuses(conns: &HashMap<Uuid, HashSet<Uuid>>) -> BTreeMap<String, PresenceStatus> {
    let mut statuses = BTreeMap::new();
    for player_id in conns.keys() {
        statuses.insert(player_id.to_string(), PresenceStatus::Online);
    }
    statuses
}

fn publish_presence_update(state: &ApiState, player_id: Uuid, status: PresenceStatus) {
    let message = PresenceWsMessage::Update {
        player_id: player_id.to_string(),
        status,
    };
    let Ok(json) = serialize_presence_ws(&message) else {
        tracing::error!(%player_id, "failed to serialize presence update");
        return;
    };
    let _ = state.inner.presence_updates.send(json);
}

/// `GET /lobby/presence/ws` — mark the session player online and subscribe to presence frames.
pub(super) async fn presence_ws_handler(ws: WebSocketUpgrade, State(state): State<ApiState>, player: KnownPlayer) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_presence_socket(socket, state, player.id))
}

async fn handle_presence_socket(mut socket: WebSocket, state: ApiState, player_id: Uuid) {
    let conn_id = Uuid::new_v4();
    let newly_online = {
        let mut conns = state.inner.presence_conns.write().await;
        let set = conns.entry(player_id).or_default();
        let was_empty = set.is_empty();
        set.insert(conn_id);
        was_empty
    };
    if newly_online {
        // Publish before this socket subscribes so it does not echo its own online Update.
        publish_presence_update(&state, player_id, PresenceStatus::Online);
    }

    let hello = {
        let conns = state.inner.presence_conns.read().await;
        let message = PresenceWsMessage::Snapshot {
            statuses: presence_statuses(&conns),
        };
        match serialize_presence_ws(&message) {
            Ok(json) => json,
            Err(err) => {
                tracing::error!(error = %err, %player_id, "failed to serialize presence hello");
                unregister_presence_conn(&state, player_id, conn_id).await;
                return;
            }
        }
    };
    if socket.send(Message::Text(hello.into())).await.is_err() {
        unregister_presence_conn(&state, player_id, conn_id).await;
        return;
    }

    let mut rx = state.inner.presence_updates.subscribe();
    let mut ping = tokio::time::interval(PRESENCE_WS_PING_INTERVAL);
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
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => break,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            _ = ping.tick() => {
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }

    unregister_presence_conn(&state, player_id, conn_id).await;
}

async fn unregister_presence_conn(state: &ApiState, player_id: Uuid, conn_id: Uuid) {
    let went_offline = {
        let mut conns = state.inner.presence_conns.write().await;
        let mut empty = false;
        if let Some(set) = conns.get_mut(&player_id) {
            set.remove(&conn_id);
            if set.is_empty() {
                conns.remove(&player_id);
                empty = true;
            }
        }
        empty
    };
    if went_offline {
        publish_presence_update(state, player_id, PresenceStatus::Offline);
    }
}

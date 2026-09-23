//! Session cookies, WebAuthn ceremonies, and passkey register/login.

use std::collections::HashMap;
use std::env;
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{FromRequestParts, State};
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use cookie::{Cookie, SameSite};
use serde::Serialize;
use url::Url;
use uuid::Uuid;
use webauthn_rs::prelude::{
    CreationChallengeResponse, CredentialID, DiscoverableAuthentication, DiscoverableKey, PasskeyRegistration, RequestChallengeResponse, Webauthn,
    WebauthnBuilder,
};

use super::persist::{delete_session as delete_session_blob, persist_player, persist_session};
use super::types::{
    CEREMONY_COOKIE, CEREMONY_TTL_SECS, DevAuthStatus, LobbyData, LoginRequest, PersistedPlayer, PersistedSession, Player, RegisterNameRequest,
    RegisterRequest, SESSION_COOKIE, SESSION_TTL_SECS,
};
use super::{LobbyError, bad_request, not_found, persist_failed, unauthorized};
use crate::ApiState;

pub(crate) enum CeremonyKind {
    Register { name: String, user_id: Uuid, state: PasskeyRegistration },
    Login { state: DiscoverableAuthentication },
}

pub(crate) struct Ceremony {
    pub expires_at: Instant,
    pub kind: CeremonyKind,
}

pub(crate) fn webauthn_from_env() -> (Webauthn, bool) {
    let rp_id = env::var("AXIS_WEBAUTHN_RP_ID").unwrap_or_else(|_| "localhost".into());
    let origin_raw = env::var("AXIS_WEBAUTHN_RP_ORIGIN").unwrap_or_else(|_| "http://localhost:5173".into());
    let origin = Url::parse(&origin_raw).unwrap_or_else(|err| panic!("invalid AXIS_WEBAUTHN_RP_ORIGIN {origin_raw:?}: {err}"));
    let cookie_secure = origin.scheme() == "https";
    let webauthn = WebauthnBuilder::new(&rp_id, &origin)
        .unwrap_or_else(|err| panic!("invalid WebAuthn RP ({rp_id} / {origin_raw}): {err:?}"))
        .rp_name("Axis lobby")
        .build()
        .unwrap_or_else(|err| panic!("failed to build WebAuthn: {err:?}"));
    (webauthn, cookie_secure)
}

pub(super) struct KnownPlayer {
    pub id: Uuid,
    pub name: String,
}

impl FromRequestParts<ApiState> for KnownPlayer {
    type Rejection = LobbyError;

    async fn from_request_parts(parts: &mut Parts, state: &ApiState) -> Result<Self, Self::Rejection> {
        let Some(session_id) = cookie_from_headers(&parts.headers, SESSION_COOKIE) else {
            return Err(unauthorized("missing session"));
        };
        let session_id = Uuid::parse_str(&session_id).map_err(|_| unauthorized("invalid session"))?;
        let lobby = state.inner.lobby.read().await;
        let Some(session) = lobby.sessions.get(&session_id) else {
            return Err(unauthorized("unknown session"));
        };
        if session.expired() {
            return Err(unauthorized("expired session"));
        }
        let Some(player) = lobby.players_by_id.get(&session.player_id) else {
            return Err(unauthorized("unknown session"));
        };
        Ok(KnownPlayer {
            id: player.id,
            name: player.name.clone(),
        })
    }
}

pub(crate) struct JsonCookies<T> {
    body: T,
    cookies: Vec<Cookie<'static>>,
}

impl<T: Serialize> IntoResponse for JsonCookies<T> {
    fn into_response(self) -> Response {
        let mut response = Json(self.body).into_response();
        append_cookies(response.headers_mut(), &self.cookies);
        response
    }
}

pub(crate) struct EmptyCookies {
    status: StatusCode,
    cookies: Vec<Cookie<'static>>,
}

impl IntoResponse for EmptyCookies {
    fn into_response(self) -> Response {
        let mut response = self.status.into_response();
        append_cookies(response.headers_mut(), &self.cookies);
        response
    }
}

fn append_cookies(headers: &mut HeaderMap, cookies: &[Cookie<'static>]) {
    for cookie in cookies {
        if let Ok(value) = HeaderValue::from_str(&cookie.to_string()) {
            headers.append(SET_COOKIE, value);
        }
    }
}

fn cookie_from_headers(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let part = part.trim();
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        if key == name && !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

fn make_cookie(name: &'static str, value: String, max_age_secs: i64, secure: bool) -> Cookie<'static> {
    let mut builder = Cookie::build((name, value)).path("/").http_only(true).same_site(SameSite::Lax).max_age(cookie::time::Duration::seconds(max_age_secs));
    if secure {
        builder = builder.secure(true);
    }
    builder.build()
}

fn clear_cookie(name: &'static str, secure: bool) -> Cookie<'static> {
    make_cookie(name, String::new(), 0, secure)
}

fn prune_ceremonies(map: &mut HashMap<Uuid, Ceremony>) {
    let now = Instant::now();
    map.retain(|_, ceremony| ceremony.expires_at > now);
}

async fn store_ceremony(state: &ApiState, kind: CeremonyKind) -> Cookie<'static> {
    let id = Uuid::new_v4();
    let mut ceremonies = state.inner.ceremonies.write().await;
    prune_ceremonies(&mut ceremonies);
    ceremonies.insert(
        id,
        Ceremony {
            expires_at: Instant::now() + Duration::from_secs(CEREMONY_TTL_SECS),
            kind,
        },
    );
    make_cookie(CEREMONY_COOKIE, id.to_string(), CEREMONY_TTL_SECS as i64, state.inner.cookie_secure)
}

async fn take_ceremony(state: &ApiState, headers: &HeaderMap) -> Result<CeremonyKind, LobbyError> {
    let Some(raw) = cookie_from_headers(headers, CEREMONY_COOKIE) else {
        return Err(bad_request("missing passkey ceremony"));
    };
    let id = Uuid::parse_str(&raw).map_err(|_| bad_request("invalid passkey ceremony"))?;
    let mut ceremonies = state.inner.ceremonies.write().await;
    prune_ceremonies(&mut ceremonies);
    let Some(ceremony) = ceremonies.remove(&id) else {
        return Err(bad_request("unknown or expired passkey ceremony"));
    };
    Ok(ceremony.kind)
}

async fn issue_session(state: &ApiState, player_id: Uuid) -> Result<Cookie<'static>, LobbyError> {
    let session = PersistedSession::new(player_id);
    persist_session(&*state.inner.store, &session).await.map_err(|err| persist_failed("session", err))?;
    let cookie = make_cookie(SESSION_COOKIE, session.id.to_string(), SESSION_TTL_SECS, state.inner.cookie_secure);
    state.inner.lobby.write().await.sessions.insert(session.id, session);
    Ok(cookie)
}

fn passkey_already_registered(lobby: &LobbyData, cred_id: &CredentialID) -> bool {
    lobby.players_by_id.values().any(|player| player.passkey.as_ref().is_some_and(|passkey| passkey.cred_id() == cred_id))
}

/// `start_passkey_registration` defaults to `residentKey: discouraged`. Usernameless login needs a discoverable credential.
fn prefer_resident_key(ccr: &mut CreationChallengeResponse) {
    if let Some(selection) = &mut ccr.public_key.authenticator_selection {
        selection.resident_key = Some(serde_json::from_value(serde_json::json!("preferred")).expect("valid ResidentKeyRequirement"));
    }
}

pub(super) async fn register_options(
    State(state): State<ApiState>,
    super::Json400(body): super::Json400<RegisterNameRequest>,
) -> Result<JsonCookies<CreationChallengeResponse>, LobbyError> {
    let name = super::normalize_player_name(&body.name).map_err(bad_request)?;
    {
        let lobby = state.inner.lobby.read().await;
        if lobby.name_taken(&name) {
            return Err(bad_request("name already taken"));
        }
    }
    let user_id = Uuid::new_v4();
    let (mut ccr, passkey_state) = state
        .inner
        .webauthn
        .start_passkey_registration(user_id, &name, &name, None)
        .map_err(|err| bad_request(format!("failed to start registration: {err}")))?;
    prefer_resident_key(&mut ccr);
    let ceremony = store_ceremony(
        &state,
        CeremonyKind::Register {
            name,
            user_id,
            state: passkey_state,
        },
    )
    .await;
    Ok(JsonCookies {
        body: ccr,
        cookies: vec![ceremony],
    })
}

pub(super) async fn register(
    State(state): State<ApiState>,
    headers: HeaderMap,
    super::Json400(body): super::Json400<RegisterRequest>,
) -> Result<JsonCookies<Player>, LobbyError> {
    let name = super::normalize_player_name(&body.name).map_err(bad_request)?;
    let CeremonyKind::Register {
        name: expected_name,
        user_id,
        state: passkey_state,
    } = take_ceremony(&state, &headers).await?
    else {
        return Err(bad_request("passkey ceremony is not a registration"));
    };
    if expected_name != name {
        return Err(bad_request("name does not match registration ceremony"));
    }
    let passkey = state
        .inner
        .webauthn
        .finish_passkey_registration(&body.credential, &passkey_state)
        .map_err(|err| bad_request(format!("passkey registration failed: {err}")))?;
    let player = {
        let mut lobby = state.inner.lobby.write().await;
        if lobby.name_taken(&name) {
            return Err(bad_request("name already taken"));
        }
        if passkey_already_registered(&lobby, passkey.cred_id()) {
            return Err(bad_request("passkey already registered"));
        }
        let player = PersistedPlayer {
            id: user_id,
            name,
            rating: super::types::DEFAULT_RATING,
            games: Vec::new(),
            passkey: Some(passkey),
        };
        lobby.insert_player(player.clone());
        player
    };
    persist_player(&*state.inner.store, &player).await.map_err(|err| persist_failed("player", err))?;
    let session = issue_session(&state, player.id).await?;
    Ok(JsonCookies {
        body: player.public(),
        cookies: vec![session, clear_cookie(CEREMONY_COOKIE, state.inner.cookie_secure)],
    })
}

pub(super) async fn login_options(State(state): State<ApiState>) -> Result<JsonCookies<RequestChallengeResponse>, LobbyError> {
    let (mut rcr, auth_state) = state.inner.webauthn.start_discoverable_authentication().map_err(|err| bad_request(format!("failed to start login: {err}")))?;
    rcr.mediation = None;
    let ceremony = store_ceremony(&state, CeremonyKind::Login { state: auth_state }).await;
    Ok(JsonCookies {
        body: rcr,
        cookies: vec![ceremony],
    })
}

pub(super) async fn login(
    State(state): State<ApiState>,
    headers: HeaderMap,
    super::Json400(body): super::Json400<LoginRequest>,
) -> Result<JsonCookies<Player>, LobbyError> {
    let CeremonyKind::Login { state: auth_state } = take_ceremony(&state, &headers).await? else {
        return Err(bad_request("passkey ceremony is not a login"));
    };
    let (user_id, _) =
        state.inner.webauthn.identify_discoverable_authentication(&body.credential).map_err(|err| unauthorized(format!("passkey login failed: {err}")))?;
    let mut player = {
        let lobby = state.inner.lobby.read().await;
        lobby.players_by_id.get(&user_id).cloned().ok_or_else(|| unauthorized("unknown passkey"))?
    };
    let Some(passkey) = player.passkey.as_ref() else {
        return Err(unauthorized("unknown passkey"));
    };
    let discoverable = [DiscoverableKey::from(passkey)];
    let result = state
        .inner
        .webauthn
        .finish_discoverable_authentication(&body.credential, auth_state, &discoverable)
        .map_err(|err| unauthorized(format!("passkey login failed: {err}")))?;
    if let Some(passkey) = player.passkey.as_mut() {
        if passkey.update_credential(&result) == Some(true) {
            persist_player(&*state.inner.store, &player).await.map_err(|err| persist_failed("player", err))?;
            if let Some(stored) = state.inner.lobby.write().await.players_by_id.get_mut(&player.id) {
                stored.passkey = player.passkey.clone();
            }
        }
    }
    let session = issue_session(&state, player.id).await?;
    Ok(JsonCookies {
        body: player.public(),
        cookies: vec![session, clear_cookie(CEREMONY_COOKIE, state.inner.cookie_secure)],
    })
}

pub(super) async fn get_session(player: KnownPlayer, State(state): State<ApiState>) -> Result<Json<Player>, LobbyError> {
    let lobby = state.inner.lobby.read().await;
    lobby.players_by_id.get(&player.id).map(|stored| Json(stored.public())).ok_or_else(|| unauthorized("unknown session"))
}

pub(super) async fn delete_session(State(state): State<ApiState>, headers: HeaderMap) -> EmptyCookies {
    if let Some(raw) = cookie_from_headers(&headers, SESSION_COOKIE) {
        if let Ok(id) = Uuid::parse_str(&raw) {
            state.inner.lobby.write().await.sessions.remove(&id);
            if let Err(err) = delete_session_blob(&*state.inner.store, id).await {
                tracing::error!(error = %err, "failed to delete session blob");
            }
        }
    }
    EmptyCookies {
        status: StatusCode::NO_CONTENT,
        cookies: vec![clear_cookie(SESSION_COOKIE, state.inner.cookie_secure)],
    }
}

pub(super) async fn get_dev_auth_status(State(state): State<ApiState>) -> Json<DevAuthStatus> {
    Json(DevAuthStatus { enabled: state.inner.dev_auth })
}

pub(super) async fn create_dev_session(
    State(state): State<ApiState>,
    super::Json400(body): super::Json400<RegisterNameRequest>,
) -> Result<JsonCookies<Player>, LobbyError> {
    if !state.inner.dev_auth {
        return Err(not_found("not found"));
    }
    let name = super::normalize_player_name(&body.name).map_err(bad_request)?;
    let player = upsert_player_by_name(&state, &name).await?;
    let session = issue_session(&state, player.id).await?;
    Ok(JsonCookies {
        body: player.public(),
        cookies: vec![session],
    })
}

async fn upsert_player_by_name(state: &ApiState, name: &str) -> Result<PersistedPlayer, LobbyError> {
    let player = {
        let mut lobby = state.inner.lobby.write().await;
        if let Some(existing) = lobby.player_by_name(name) {
            existing.clone()
        } else {
            let player = PersistedPlayer::new(name.to_string());
            lobby.insert_player(player.clone());
            player
        }
    };
    persist_player(&*state.inner.store, &player).await.map_err(|err| persist_failed("player", err))?;
    Ok(player)
}

#[cfg(test)]
pub(super) async fn force_login(state: &ApiState, name: &str) -> String {
    let player = upsert_player_by_name(state, name).await.expect("force_login persist");
    let session = PersistedSession::new(player.id);
    let cookie = format!("{SESSION_COOKIE}={}", session.id);
    let _ = persist_session(&*state.inner.store, &session).await;
    state.inner.lobby.write().await.sessions.insert(session.id, session);
    cookie
}

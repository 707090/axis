//! Sign a wire [`PhaseAction`] with a lobby seat key for `POST /games/{id}/actions`.
//!
//! Does not HTTP — prints [`SignedPhaseAction`] JSON on stdout for curl / agents.

use axis_engine::domain::api::action_signing::action_signing_message;
use axis_engine::domain::api::openapi_gen::{PhaseAction, SignedPhaseAction};
use axis_store::{GameStore, PLAYER_PREFIX, PersistedPlayer, PlayerGame, uuid_from_prefixed_json_key};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use ed25519_dalek::{Signer, SigningKey};
use uuid::Uuid;

use crate::crud::{print_json, read_body};

/// Load game + seat private key, sign `file` (PhaseAction JSON), print SignedPhaseAction.
pub async fn sign(store: &dyn GameStore, game_id: Uuid, seat: &str, file: &str) -> Result<(), Box<dyn std::error::Error>> {
    let record = store.get(game_id).await?.ok_or_else(|| format!("game {game_id} not found"))?;
    let history_len = record.history.len() as u64;
    let action: PhaseAction = serde_json::from_str(&read_body(file)?).map_err(|err| format!("parse PhaseAction JSON: {err}"))?;

    let seat_game = find_seat_key(store, &game_id.to_string(), seat).await?;
    let signing = decode_signing_key(&seat_game.private_key)?;
    let message = action_signing_message(&game_id.to_string(), history_len, &action).map_err(|err| format!("signing message: {err}"))?;
    let signature = signing.sign(&message);

    let body = SignedPhaseAction {
        action,
        history_len,
        signature: STANDARD_NO_PAD.encode(signature.to_bytes()),
    };
    print_json(&body)?;
    Ok(())
}

fn decode_signing_key(private_key_b64: &str) -> Result<SigningKey, String> {
    let bytes = STANDARD_NO_PAD.decode(private_key_b64.trim()).map_err(|err| format!("decode seat private_key: {err}"))?;
    let arr: [u8; 32] = bytes.try_into().map_err(|bytes: Vec<u8>| format!("seat private_key must be 32 bytes, got {}", bytes.len()))?;
    Ok(SigningKey::from_bytes(&arr))
}

/// Scan lobby players for a `PlayerGame` matching `game_id` and `--seat` (power id or name).
async fn find_seat_key(store: &dyn GameStore, game_id: &str, seat: &str) -> Result<PlayerGame, String> {
    let want_id = seat.parse::<u16>().ok();
    let mut matches: Vec<(Uuid, PlayerGame)> = Vec::new();

    for key in store.list_keys(PLAYER_PREFIX).await? {
        let Some(player_id) = uuid_from_prefixed_json_key(&key, PLAYER_PREFIX) else {
            continue;
        };
        let Some(bytes) = store.get_bytes(&key).await? else {
            continue;
        };
        let player: PersistedPlayer = serde_json::from_slice(&bytes).map_err(|err| format!("parse player {player_id}: {err}"))?;
        for pg in &player.games {
            if pg.game_id != game_id {
                continue;
            }
            let hit = match want_id {
                Some(id) => pg.power_id == id,
                None => pg.power_name.eq_ignore_ascii_case(seat),
            };
            if hit {
                matches.push((player.id, pg.clone()));
            }
        }
    }

    match matches.len() {
        0 => Err(format!(
            "no seat key for game {game_id} seat `{seat}` on any lobby player (power id or power_name)"
        )),
        1 => Ok(matches.remove(0).1),
        _ => Err(format!("ambiguous seat `{seat}` for game {game_id}: {} player blobs match", matches.len())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axis_engine::domain::api::convert::test::empty_purchase;
    use axis_engine::domain::api::openapi_gen::GameConfigDerivation;
    use axis_store::{MemoryGameStore, PersistedGame, PersistedPlayer, persist_player};
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    use rand::rngs::OsRng;

    #[tokio::test]
    async fn sign_roundtrip_verifies_with_seat_public_key() {
        let store = MemoryGameStore::new();
        let game_id = Uuid::new_v4();
        let signing = SigningKey::generate(&mut OsRng);
        let public_key = STANDARD_NO_PAD.encode(signing.verifying_key().as_bytes());
        let private_key = STANDARD_NO_PAD.encode(signing.to_bytes());

        let mut player = PersistedPlayer::new("Scott".into());
        player.games.push(PlayerGame {
            game_id: game_id.to_string(),
            power_id: 1,
            power_name: "Germany".into(),
            ruleset_id: "scenario".into(),
            public_key: public_key.clone(),
            private_key,
        });
        persist_player(&store, &player).await.unwrap();

        let record = PersistedGame::new(
            game_id,
            [0u8; 32],
            vec![public_key],
            vec![empty_purchase()],
            &[],
            GameConfigDerivation { layers: vec![] },
        );
        store.put(&record).await.unwrap();
        assert_eq!(record.history.len(), 1);

        let action = empty_purchase();
        let action_json = serde_json::to_string(&action).unwrap();
        let tmp = std::env::temp_dir().join(format!("axis-cli-sign-{game_id}.json"));
        std::fs::write(&tmp, &action_json).unwrap();

        // Capture stdout via signing helpers directly (same path as CLI minus print).
        let seat = find_seat_key(&store, &game_id.to_string(), "Germany").await.unwrap();
        assert_eq!(seat.power_id, 1);
        let by_id = find_seat_key(&store, &game_id.to_string(), "1").await.unwrap();
        assert_eq!(by_id.power_name, "Germany");

        let history_len = store.get(game_id).await.unwrap().unwrap().history.len() as u64;
        let signing_key = decode_signing_key(&seat.private_key).unwrap();
        let message = action_signing_message(&game_id.to_string(), history_len, &action).unwrap();
        let sig = signing_key.sign(&message);
        let body = SignedPhaseAction {
            action: action.clone(),
            history_len,
            signature: STANDARD_NO_PAD.encode(sig.to_bytes()),
        };

        let vk_bytes = STANDARD_NO_PAD.decode(seat.public_key.as_bytes()).unwrap();
        let vk = VerifyingKey::from_bytes(vk_bytes.as_slice().try_into().unwrap()).unwrap();
        let sig_bytes = STANDARD_NO_PAD.decode(body.signature.as_bytes()).unwrap();
        let signature = Signature::from_bytes(sig_bytes.as_slice().try_into().unwrap());
        vk.verify(&message, &signature).unwrap();
        assert_eq!(body.history_len, 1);

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn find_seat_missing_errors() {
        let store = MemoryGameStore::new();
        let err = find_seat_key(&store, &Uuid::new_v4().to_string(), "Germany").await.unwrap_err();
        assert!(err.contains("no seat key"), "{err}");
    }
}

//! Durable game / lobby blob store and on-disk config library loading.
//!
//! Shared by `axis-server` and (later) `axis-cli`. No HTTP or hot-cache logic lives here.

mod config;
mod game_store;
pub mod lobby;

pub use config::{load_library, resolve_config_dir};
pub use game_store::{FsGameStore, GameStore, MemoryGameStore, PersistedDraft, PersistedGame, S3GameStore, open_from_env};
pub use lobby::persist::{
    PLAYER_PREFIX, ROOM_PREFIX, SESSION_PREFIX, load_player, load_player_by_name, persist_player, player_blob_key, room_blob_key, session_blob_key,
    sweep_expired_sessions, uuid_from_prefixed_json_key,
};
pub use lobby::types::{
    DEFAULT_RATING, PLAYER_NAME_MAX_CHARS, PersistedPlayer, PersistedSession, Player, PlayerGame, Room, RoomSeat, RoomSettings, RoomStatus, SESSION_TTL_SECS,
    unix_now,
};

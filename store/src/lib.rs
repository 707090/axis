//! Durable game / lobby blob store and on-disk config library loading.
//!
//! Shared by `axis-server` and (later) `axis-cli`. No HTTP or hot-cache logic lives here.

mod config;
mod game_store;
pub mod lobby;

pub use config::{load_library, resolve_config_dir};
pub use game_store::{
    FsGameStore, GameStore, MemoryGameStore, OPEN_FROM_ENV_FALLBACK, OpenedStore, PersistedDraft, PersistedGame, S3GameStore, StoreKind, open_from_env,
    open_store,
};
pub use lobby::persist::{
    GAME_SEAT_ROSTER_PREFIX, PLAYER_PREFIX, ROOM_PREFIX, SESSION_PREFIX, delete_game_seat_roster, game_seat_roster_blob_key, load_game_seat_roster,
    load_player, load_player_by_name, persist_game_seat_roster, persist_player, player_blob_key, room_blob_key, session_blob_key, sweep_expired_sessions,
    uuid_from_prefixed_json_key,
};
pub use lobby::types::{
    DEFAULT_RATING, GameSeat, GameSeatRoster, PLAYER_NAME_MAX_CHARS, PersistedPlayer, PersistedSession, Player, PlayerGame, Room, RoomInvite, RoomSeat,
    RoomSettings, SESSION_TTL_SECS, SeatOccupancy, unix_now,
};

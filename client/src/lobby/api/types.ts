/** Re-export Lobby OpenAPI types. Do not import Game API / engine types. */
export type {
  ErrorBody as ApiErrorBody,
  GameSeat,
  GameSeatRoster,
  Player,
  PlayerGame,
  PlayerPresence,
  ProfileOption,
  ProfileSummary,
  Room,
  RoomSeat,
  RoomSettings,
} from './generated/types.gen'

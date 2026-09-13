/** Re-export Lobby OpenAPI types. Do not import Game API / engine types. */
export type {
  ErrorBody as ApiErrorBody,
  Player,
  PlayerGame,
  Room,
  RoomSeat,
  RoomStatus,
  RulesetSummary,
} from './generated/types.gen'

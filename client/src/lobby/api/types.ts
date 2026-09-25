/** Re-export Lobby OpenAPI types. Do not import Game API / engine types. */
export type {
  DiceMode,
  ErrorBody as ApiErrorBody,
  GameOptions,
  Player,
  PlayerGame,
  Room,
  RoomSeat,
  RoomSettings,
  RoomStatus,
  RulesetSummary,
} from './generated/types.gen'

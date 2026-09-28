import { createContext, useContext, type ReactNode } from 'react'
import type { GameConfig } from './board/gameConfig'
import type { EngineQueries } from './engine'

export type GameContextValue = {
  config: GameConfig
  queries: EngineQueries
}

const GameContext = createContext<GameContextValue | null>(null)

/** Provide per-game config + WASM queries to the play tree under SeatApp. */
export function GameProvider({
  value,
  children,
}: {
  value: GameContextValue
  children: ReactNode
}) {
  return <GameContext.Provider value={value}>{children}</GameContext.Provider>
}

/** Read play-tree `{ config, queries }`. Must be under {@link GameProvider}. */
export function useGame(): GameContextValue {
  const value = useContext(GameContext)
  if (!value) {
    throw new Error('useGame requires GameProvider')
  }
  return value
}

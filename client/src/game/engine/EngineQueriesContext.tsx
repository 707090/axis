import { createContext, useContext, type ReactNode } from 'react'
import type { EngineQueries } from './index'

const EngineQueriesContext = createContext<EngineQueries | null>(null)

/** Provide the per-game WASM query handle to play UI under the player view. */
export function EngineQueriesProvider({
  queries,
  children,
}: {
  queries: EngineQueries
  children: ReactNode
}) {
  return (
    <EngineQueriesContext.Provider value={queries}>{children}</EngineQueriesContext.Provider>
  )
}

/** Read the per-game WASM query handle. Must be under {@link EngineQueriesProvider}. */
export function useEngineQueries(): EngineQueries {
  const queries = useContext(EngineQueriesContext)
  if (!queries) {
    throw new Error('useEngineQueries requires EngineQueriesProvider')
  }
  return queries
}

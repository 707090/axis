import { useCallback, useEffect, useState } from 'react'
import { ApiError, deleteGame, listGames } from '../game/api/games'
import type { GameSummary } from '../game/api/types'
import { appPath } from '../routes'
import '../lobby/lobby.css'
import './AdminApp.css'

export function AdminApp() {
  const [games, setGames] = useState<GameSummary[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [deletingId, setDeletingId] = useState<string | null>(null)
  const [refreshing, setRefreshing] = useState(false)

  const refresh = useCallback(async () => {
    setRefreshing(true)
    try {
      const next = await listGames()
      setGames(next)
      setError(null)
    } catch (err) {
      setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
    } finally {
      setRefreshing(false)
    }
  }, [])

  useEffect(() => {
    void refresh()
  }, [refresh])

  async function onDelete(id: string) {
    if (!window.confirm(`Delete game ${id}?`)) return
    setDeletingId(id)
    setError(null)
    try {
      await deleteGame(id)
      await refresh()
    } catch (err) {
      setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
    } finally {
      setDeletingId(null)
    }
  }

  return (
    <div className="lobby">
      <header className="lobby-header">
        <h1>Admin</h1>
        <p>
          <a className="linkish" href={appPath('/')}>
            Home
          </a>
          {' · '}
          <button type="button" className="linkish" disabled={refreshing} onClick={() => void refresh()}>
            Refresh
          </button>
        </p>
      </header>

      {error ? (
        <div className="error" role="alert">
          {error}
        </div>
      ) : null}

      <section className="panel">
        <div className="panel-header">
          <h2>Games on this server</h2>
        </div>
        {games === null ? (
          <p className="muted">Loading…</p>
        ) : games.length === 0 ? (
          <p className="muted">No games.</p>
        ) : (
          <ul className="item-list admin-game-list">
            {games.map((game) => (
              <li key={game.id}>
                <code>{game.id}</code>
                <button type="button" disabled={deletingId === game.id} onClick={() => void onDelete(game.id)}>
                  Delete
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  )
}

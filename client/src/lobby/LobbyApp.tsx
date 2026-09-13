import { useCallback, useEffect, useState } from 'react'
import { ApiError, createGame, deleteGame, listGames } from '../api/games'
import type { GameSummary, PowerId } from '../api/types'
import { powerName, ruleset } from '../board/catalog'
import {
  generateSeatKeypairs,
  loadSeatKeys,
  removeSeatKeys,
  storeSeatKeys,
  type SeatKeypair,
} from '../auth/seatKeys'
import { seatUrl } from '../routes'
import './LobbyApp.css'

/** Player lobby: create games, list them, and copy seat share links for games this browser hosts. */
export function LobbyApp() {
  const [games, setGames] = useState<GameSummary[]>([])
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [copiedSeat, setCopiedSeat] = useState<PowerId | null>(null)

  const powerCount = ruleset.catalogs.powers.length
  const selectedSeats: SeatKeypair[] | null = selectedId ? loadSeatKeys(selectedId) : null

  const refreshList = useCallback(async () => {
    const next = await listGames()
    setGames(next)
    return next
  }, [])

  useEffect(() => {
    setCopiedSeat(null)
  }, [selectedId])

  useEffect(() => {
    void (async () => {
      try {
        setError(null)
        await refreshList()
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err))
      }
    })()
  }, [refreshList])

  async function withBusy(run: () => Promise<void>) {
    setBusy(true)
    setError(null)
    try {
      await run()
    } catch (err) {
      const message =
        err instanceof ApiError
          ? err.message
          : err instanceof Error
            ? err.message
            : String(err)
      setError(message)
    } finally {
      setBusy(false)
    }
  }

  async function onCreate() {
    await withBusy(async () => {
      const newSeats = await generateSeatKeypairs(powerCount)
      const created = await createGame({
        seat_keys: newSeats.map((s) => s.publicKey),
      })
      storeSeatKeys(created.id, newSeats)
      setSelectedId(created.id)
      await refreshList()
    })
  }

  async function onDelete(id: string) {
    await withBusy(async () => {
      await deleteGame(id)
      removeSeatKeys(id)
      const next = await refreshList()
      if (selectedId === id) {
        setSelectedId(next[0]?.id ?? null)
      }
    })
  }

  const yours = games.filter((g) => loadSeatKeys(g.id) !== null)
  const others = games.filter((g) => loadSeatKeys(g.id) === null)

  function renderGameList(items: GameSummary[]) {
    return (
      <ul className="game-list">
        {items.map((g) => (
          <li key={g.id} className={g.id === selectedId ? 'selected' : undefined}>
            <button
              type="button"
              className="linkish"
              disabled={busy}
              onClick={() => setSelectedId(g.id)}
            >
              {g.id}
            </button>
            <button
              type="button"
              className="danger"
              disabled={busy}
              onClick={() => void onDelete(g.id)}
            >
              Delete
            </button>
          </li>
        ))}
      </ul>
    )
  }

  return (
    <div className="lobby">
      <header className="lobby-header">
        <h1>Axis</h1>
        <p className="muted">
          Create a game and share seat links. Open a link in another tab or browser to play.
        </p>
        <p>
          <a href="/editor">Board editor</a>
        </p>
      </header>

      {error ? (
        <div className="error" role="alert">
          {error}
        </div>
      ) : null}

      <section className="panel">
        <div className="panel-header">
          <h2>Games</h2>
          <button type="button" disabled={busy} onClick={() => void onCreate()}>
            Create game
          </button>
        </div>

        {games.length === 0 ? (
          <p className="muted">No games yet.</p>
        ) : (
          <>
            <h3 className="lobby-section-title">Your games</h3>
            {yours.length === 0 ? (
              <p className="muted">None with seat keys in this browser.</p>
            ) : (
              renderGameList(yours)
            )}

            {others.length > 0 ? (
              <>
                <h3 className="lobby-section-title">Other games</h3>
                {renderGameList(others)}
              </>
            ) : null}
          </>
        )}
      </section>

      {selectedId ? (
        <section className="panel">
          <div className="panel-header">
            <h2>Seat links</h2>
          </div>
          {selectedSeats ? (
            <>
              <p className="muted">Each link carries that seat&apos;s signing key.</p>
              <ul className="seat-link-list">
                {selectedSeats.map((seat, id) => {
                  const power = id as PowerId
                  const url = seatUrl(selectedId, power, seat.privateKey)
                  return (
                    <li key={id}>
                      <a className="linkish" href={url} target="_blank" rel="noreferrer">
                        {powerName(power)}
                      </a>
                      <button
                        type="button"
                        onClick={() => {
                          void navigator.clipboard.writeText(url)
                          setCopiedSeat(power)
                        }}
                      >
                        {copiedSeat === power ? 'Copied' : 'Copy'}
                      </button>
                    </li>
                  )
                })}
              </ul>
            </>
          ) : (
            <p className="muted">
              No seat keys for this game in this browser. Ask the host for a seat link.
            </p>
          )}
        </section>
      ) : null}
    </div>
  )
}

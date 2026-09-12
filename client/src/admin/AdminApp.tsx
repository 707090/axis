import { useCallback, useEffect, useState } from 'react'
import {
  ApiError,
  createGame,
  deleteGame,
  dumpGameState,
  getGame,
  listGames,
  playAction,
} from '../api/games'
import type { GameResponse, GameSummary, PhaseAction, PowerId } from '../api/types'
import { powerName, ruleset, unitName } from '../board/catalog'
import { BoardEditor } from '../editor/BoardEditor'
import { PlayerGameView } from '../game/PlayerGameView'
import {
  actingSeatPower,
  generateSeatKeypairs,
  loadSeatKeys,
  removeSeatKeys,
  signPhaseAction,
  storeSeatKeys,
} from '../auth/seatKeys'
import { seatUrl } from '../routes'
import './AdminApp.css'

/** Hotseat console: manage games, switch between all seats, and hand out seat links. */
export function AdminApp() {
  const [viewMode, setViewMode] = useState<'game' | 'editor'>('game')
  const [games, setGames] = useState<GameSummary[]>([])
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [game, setGame] = useState<GameResponse | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [dumpNotice, setDumpNotice] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [perspectivePower, setPerspectivePower] = useState<PowerId>(0)
  const [copiedSeat, setCopiedSeat] = useState<PowerId | null>(null)

  const powerCount = ruleset.catalogs.powers.length
  const seats = selectedId ? loadSeatKeys(selectedId) : null

  const refreshList = useCallback(async () => {
    const next = await listGames()
    setGames(next)
    return next
  }, [])

  const loadGame = useCallback(async (id: string) => {
    const next = await getGame(id)
    setGame(next)
    setSelectedId(id)
    setPerspectivePower(next.state.current_power)
  }, [])

  useEffect(() => {
    setDumpNotice(null)
    setCopiedSeat(null)
  }, [selectedId])

  useEffect(() => {
    void (async () => {
      try {
        setError(null)
        const next = await refreshList()
        const first = next[0]
        if (first) await loadGame(first.id)
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err))
      }
    })()
  }, [refreshList, loadGame])

  async function withBusy(run: () => Promise<void>) {
    setBusy(true)
    setError(null)
    setDumpNotice(null)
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
      setGame(created)
      setSelectedId(created.id)
      setPerspectivePower(created.state.current_power)
      setViewMode('game')
      await refreshList()
    })
  }

  async function onSelect(id: string) {
    await withBusy(async () => {
      await loadGame(id)
      setViewMode('game')
    })
  }

  async function onDelete(id: string) {
    await withBusy(async () => {
      await deleteGame(id)
      removeSeatKeys(id)
      const next = await refreshList()
      if (selectedId === id) {
        const first = next[0]
        if (first) {
          await loadGame(first.id)
        } else {
          setSelectedId(null)
          setGame(null)
        }
      }
    })
  }

  async function onRefresh() {
    if (!selectedId) return
    await withBusy(async () => {
      await loadGame(selectedId)
      await refreshList()
    })
  }

  async function onDumpState() {
    if (!game) return
    await withBusy(async () => {
      const result = await dumpGameState(game.state)
      setDumpNotice(`Saved to ${result.path}`)
    })
  }

  async function onAction(action: PhaseAction) {
    if (!selectedId || !game) return
    await withBusy(async () => {
      if (!seats) {
        throw new Error(
          'No seat keys in this browser for this game (create the game here, or restore keys).',
        )
      }
      const acting = actingSeatPower(game.state)
      const seat = seats[acting]
      if (!seat) {
        throw new Error(`Missing seat key for acting power ${acting}`)
      }
      const historyLen = game.history.length
      const signature = await signPhaseAction(
        selectedId,
        historyLen,
        action,
        seat.privateKey,
      )
      const next = await playAction(selectedId, {
        action,
        history_len: historyLen,
        signature,
      })
      setGame(next)
      await refreshList()
    })
  }

  return (
    <div className="app">
      <aside className="app-admin">
        <header className="header">
          <div className="header-top">
            <h1>Axis</h1>
            <button
              type="button"
              className="view-toggle-btn"
              onClick={() => setViewMode((v) => (v === 'game' ? 'editor' : 'game'))}
            >
              {viewMode === 'editor' ? 'Game View' : 'Board Editor'}
            </button>
          </div>
          <p>Minimal client for <code>axis-server</code></p>
        </header>

        {error ? <div className="error" role="alert">{error}</div> : null}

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
            <ul className="game-list">
              {games.map((g) => (
                <li key={g.id} className={g.id === selectedId ? 'selected' : undefined}>
                  <button
                    type="button"
                    className="linkish"
                    disabled={busy}
                    onClick={() => void onSelect(g.id)}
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
          )}
        </section>

        <section className="panel">
          <div className="panel-header">
            <h2>Session</h2>
            <button type="button" disabled={busy || !selectedId} onClick={() => void onRefresh()}>
              Refresh
            </button>
          </div>
          {!game ? (
            <p className="muted">Select or create a game.</p>
          ) : (
            <>
              <dl className="detail">
                <div>
                  <dt>ID</dt>
                  <dd>
                    <code>{game.id}</code>
                  </dd>
                </div>
                <div>
                  <dt>History length</dt>
                  <dd>{game.history.length}</dd>
                </div>
                <div>
                  <dt>Local seat keys</dt>
                  <dd>{seats ? 'present' : 'missing'}</dd>
                </div>
                <div>
                  <dt>All IPC</dt>
                  <dd>
                    {game.state.ipc
                      .map((ipc, id) => `${powerName(id as PowerId)} ${ipc}`)
                      .join(', ')}
                  </dd>
                </div>
                <div>
                  <dt>Pending purchases</dt>
                  <dd>
                    {game.state.pending_purchases.units.length === 0
                      ? '—'
                      : game.state.pending_purchases.units
                          .map((stack) => `${unitName(stack.unit)}×${stack.count}`)
                          .join(', ')}
                  </dd>
                </div>
              </dl>
              <button
                type="button"
                className="save-state"
                disabled={busy}
                onClick={() => void onDumpState()}
              >
                Save debug state
              </button>
              {dumpNotice ? <p className="notice">{dumpNotice}</p> : null}
            </>
          )}
        </section>

        {game && seats ? (
          <section className="panel">
            <div className="panel-header">
              <h2>Seat links</h2>
            </div>
            <p className="muted">Each link carries that seat&apos;s signing key.</p>
            <ul className="seat-link-list">
              {seats.map((seat, id) => {
                const power = id as PowerId
                const url = seatUrl(game.id, power, seat.privateKey)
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
          </section>
        ) : null}
      </aside>

      <div className="app-stage">
        {viewMode === 'editor' ? (
          <BoardEditor />
        ) : game ? (
          <PlayerGameView
            game={game}
            perspectivePower={perspectivePower}
            onPerspectiveChange={setPerspectivePower}
            busy={busy}
            onAction={onAction}
          />
        ) : (
          <div className="app-canvas-empty">
            <p className="muted">Select or create a game to open the player view.</p>
          </div>
        )}
      </div>
    </div>
  )
}

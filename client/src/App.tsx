import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  ApiError,
  createGame,
  deleteGame,
  dumpGameState,
  getGame,
  listGames,
  playAction,
} from './api/games'
import type { GameResponse, GameSummary, PhaseAction, TerritoryId } from './api/types'
import { Board, BoardTerritoryDetail } from './board/Board'
import { unitName } from './board/catalog'
import { PurchasePanel } from './purchase/PurchasePanel'
import { MovementPanel } from './movement/MovementPanel'
import { useMoveQueue } from './movement/moveQueue'
import { MobilizationPanel } from './mobilization/MobilizationPanel'
import { fetchMobilizationData } from './mobilization/mobilization'
import { CombatPanel } from './combat/CombatPanel'
import { CasualtyPanel } from './combat/CasualtyPanel'
import { BoardEditor } from './editor/BoardEditor'
import './App.css'

function App() {
  const [viewMode, setViewMode] = useState<'game' | 'editor'>('editor')
  const [games, setGames] = useState<GameSummary[]>([])
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [game, setGame] = useState<GameResponse | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [dumpNotice, setDumpNotice] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [selectedTerritoryId, setSelectedTerritoryId] = useState<TerritoryId | null>(null)
  const moveQueue = useMoveQueue(game?.state ?? null)

  const queuedKeySet = useMemo(
    () => new Set(Object.keys(moveQueue.queue) as `${number}:${number}`[]),
    [moveQueue.queue],
  )

  const refreshList = useCallback(async () => {
    const next = await listGames()
    setGames(next)
  }, [])

  const loadGame = useCallback(async (id: string) => {
    const next = await getGame(id)
    setGame(next)
    setSelectedId(id)
  }, [])

  useEffect(() => {
    setSelectedTerritoryId(null)
    moveQueue.setSelectedStack(null)
    setDumpNotice(null)
  }, [selectedId, moveQueue.setSelectedStack])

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
      const created = await createGame()
      setGame(created)
      setSelectedId(created.id)
      await refreshList()
    })
  }

  async function onSelect(id: string) {
    await withBusy(async () => {
      await loadGame(id)
    })
  }

  async function onDelete(id: string) {
    await withBusy(async () => {
      await deleteGame(id)
      if (selectedId === id) {
        setSelectedId(null)
        setGame(null)
      }
      await refreshList()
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
    if (!selectedId) return
    await withBusy(async () => {
      const next = await playAction(selectedId, action)
      setGame(next)
      await refreshList()
    })
  }

  const mobilizationData =
    game && game.state.phase === 'Mobilization'
      ? fetchMobilizationData(game.state)
      : null

  return (
    <div className="app">
      <main className="app-canvas">
        {viewMode === 'editor' ? (
          <BoardEditor />
        ) : game ? (
          <Board
            state={game.state}
            selectedId={selectedTerritoryId}
            selectedStack={moveQueue.selectedStack}
            queuedKeys={queuedKeySet}
            onSelectTerritory={setSelectedTerritoryId}
            onSelectStack={moveQueue.selectStack}
            onQueueMoveTo={(destination) => {
              moveQueue.queueToDestination(destination)
            }}
          />
        ) : (
          <div className="app-canvas-empty">
            <p className="muted">Select or create a game to view the board.</p>
          </div>
        )}
      </main>

      <aside className="app-sidebar">
        <header className="header">
          <div className="header-top">
            <h1>Axis</h1>
            <button
              type="button"
              className="view-toggle-btn"
              onClick={() => setViewMode((v) => (v === 'game' ? 'editor' : 'game'))}
            >
              {viewMode === 'editor' ? '🎮 Game View' : '✏️ Board Editor'}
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
            <h2>Game detail</h2>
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
                <dt>Phase</dt>
                <dd>{game.state.phase}</dd>
              </div>
              <div>
                <dt>Current power</dt>
                <dd>{game.state.current_power}</dd>
              </div>
              <div>
                <dt>IPC</dt>
                <dd>{game.state.ipc.join(', ')}</dd>
              </div>
              <div>
                <dt>Pending purchases</dt>
                <dd>
                  {game.state.pending_purchases.units.length === 0
                    ? '—'
                    : game.state.pending_purchases.units
                        .map((stack) => {
                          return `${unitName(stack.unit)}×${stack.count}`
                        })
                        .join(', ')}
                </dd>
              </div>
              <div>
                <dt>History length</dt>
                <dd>{game.history_len}</dd>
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

        {game ? (
          <PurchasePanel
            state={game.state}
            busy={busy}
            onPurchase={(action) => void onAction(action)}
          />
        ) : null}

        {game ? (
          <MovementPanel
            state={game.state}
            selectedTerritoryId={selectedTerritoryId}
            selectedStack={moveQueue.selectedStack}
            queue={moveQueue.queue}
            busy={busy}
            onSelectStack={(stack) => {
              moveQueue.setSelectedStack(stack)
              if (stack) setSelectedTerritoryId(stack.territoryId)
            }}
            onSetDestination={moveQueue.setDestination}
            onRemoveQueuedMove={moveQueue.removeQueuedMove}
            onClearQueue={moveQueue.clearQueue}
            onMove={onAction}
          />
        ) : null}

        {game ? (
          <CombatPanel
            state={game.state}
            selectedTerritoryId={selectedTerritoryId}
            busy={busy}
            onResolveCombat={onAction}
          />
        ) : null}

        {game ? (
          <CasualtyPanel state={game.state} busy={busy} onSubmit={onAction} />
        ) : null}

        {game && mobilizationData ? (
          <MobilizationPanel
            key={`${game.id}:${game.history_len}`}
            currentPower={mobilizationData.currentPower}
            territories={mobilizationData.territories}
            pendingUnits={mobilizationData.pendingUnits}
            pendingStructuresCount={mobilizationData.pendingStructuresCount}
            busy={busy}
            onMobilize={onAction}
          />
        ) : null}

        {game ? (
          <BoardTerritoryDetail state={game.state} selectedId={selectedTerritoryId} />
        ) : null}
      </aside>
    </div>
  )
}

export default App

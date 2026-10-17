import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  ApiError,
  createPublishedSlugSet,
  gameWebSocketUrl,
  getGame,
  getGameConfig,
  newDraftSlug,
  parseGameWsMessage,
  playAction,
  serializeGameWsDraft,
} from './api/games'
import type { DraftAction } from './api/games'
import type { GameResponse, PhaseAction, PowerId } from './api/types'
import { actingSeatPower, isSeatKeyValid, signPhaseAction } from './auth/seatKeys'
import { isGameOverPhase } from './turnPhase'
import { FeatureBoot } from '../boot'
import { GameConfig } from './board/gameConfig'
import {
  createEngineQueries,
  type EngineQueries,
} from './engine'
import { ErrorModal } from './ErrorModal'
import { GameProvider } from './GameContext'
import { PlayerGameView } from './PlayerGameView'
import { ApiError as LobbyApiError, listMyGames } from '../lobby/api/lobby'
import { PresenceProvider } from '../lobby/presence/PresenceContext'
import { denseSeatKeys, appPath } from '../routes'
import './SeatApp.css'

const WS_RECONNECT_MIN_MS = 500
const WS_RECONNECT_MAX_MS = 8000

export type SeatAppProps = {
  gameId: string
}

/** Multi-seat view: acts whenever any owned seat is requested to play. */
export function SeatApp(props: SeatAppProps) {
  // Lobby pages need document scroll; the board shell must not (mobile overscroll).
  useEffect(() => {
    document.documentElement.classList.add('no-page-scroll')
    return () => document.documentElement.classList.remove('no-page-scroll')
  }, [])

  return (
    <FeatureBoot>
      <SeatKeyLoader gameId={props.gameId} />
    </FeatureBoot>
  )
}

function SeatKeyLoader({ gameId }: { gameId: string }) {
  const [seatKeys, setSeatKeys] = useState<string[] | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)

  useEffect(() => {
    let cancelled = false
    void (async () => {
      try {
        const games = await listMyGames()
        const mine = games.filter((game) => game.game_id === gameId)
        const dense = denseSeatKeys(mine)
        if (!cancelled) {
          setSeatKeys(dense.map((key) => key ?? ''))
        }
      } catch (err) {
        if (cancelled) return
        if (err instanceof LobbyApiError && err.status === 401) {
          setLoadError('sign-in')
        } else {
          setLoadError(err instanceof Error ? err.message : String(err))
        }
      }
    })()
    return () => {
      cancelled = true
    }
  }, [gameId])

  if (loadError === 'sign-in') {
    return (
      <p className="error seat-app-status" role="alert">
        Sign in to open this table. <a href={appPath('/')}>Go to lobby</a>
      </p>
    )
  }
  if (loadError) {
    return (
      <p className="error seat-app-status" role="alert">
        {loadError}
      </p>
    )
  }
  if (!seatKeys) {
    return <p className="muted seat-app-status">Loading seat…</p>
  }
  if (!seatKeys.some((key) => key.length > 0)) {
    return (
      <p className="error seat-app-status" role="alert">
        You don't have a seat at this table. <a href={appPath('/')}>Go to lobby</a>
      </p>
    )
  }
  return <SeatGame gameId={gameId} seatKeys={seatKeys} />
}

function SeatGame({ gameId, seatKeys }: { gameId: string; seatKeys: string[] }) {
  const [game, setGame] = useState<GameResponse | null>(null)
  const [playConfig, setPlayConfig] = useState<{
    gameConfig: GameConfig
    queries: EngineQueries
  } | null>(null)
  const [configError, setConfigError] = useState<string | null>(null)
  const [remoteDraft, setRemoteDraft] = useState<PhaseAction | null>(null)
  /** Inbound draft when we own the acting seat (multi-client sync). Null = none since last snapshot. */
  const [ownDraftSync, setOwnDraftSync] = useState<DraftAction | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const gameRef = useRef<GameResponse | null>(null)
  const queriesRef = useRef<EngineQueries | null>(null)
  const socketRef = useRef<WebSocket | null>(null)
  const ownedPowersRef = useRef<PowerId[]>([])
  /** Slugs this tab published; inbound frames with these slugs are in-flight echoes. */
  const publishedSlugsRef = useRef(createPublishedSlugSet())

  const { keysValid, ownedPowers } = useMemo(() => {
    const owned: PowerId[] = []
    for (let i = 0; i < seatKeys.length; i++) {
      const key = seatKeys[i]
      if (!key) continue
      if (!isSeatKeyValid(key)) {
        return { keysValid: false, ownedPowers: owned }
      }
      owned.push(i as PowerId)
    }
    return { keysValid: owned.length > 0, ownedPowers: owned }
  }, [seatKeys])
  ownedPowersRef.current = ownedPowers
  queriesRef.current = playConfig?.queries ?? null

  const [perspectivePower, setPerspectivePower] = useState<PowerId>(ownedPowers[0] ?? (0 as PowerId))

  useEffect(() => {
    let cancelled = false
    setPlayConfig(null)
    setConfigError(null)
    void (async () => {
      try {
        const configDocument =
          // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
          await getGameConfig(gameId, 'en')
        if (cancelled) return
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        const gameConfig = GameConfig.fromDocument(configDocument, 'en')
        const queries = createEngineQueries(configDocument)
        setPlayConfig({ gameConfig, queries })
      } catch (err) {
        if (!cancelled) {
          setConfigError(err instanceof Error ? err.message : String(err))
        }
      }
    })()
    return () => {
      cancelled = true
    }
  }, [gameId])

  const applyGame = useCallback((next: GameResponse): boolean => {
    const current = gameRef.current
    if (current && next.history.length <= current.history.length) {
      return false
    }
    gameRef.current = next
    setGame(next)
    setRemoteDraft(null)
    setOwnDraftSync(null)
    publishedSlugsRef.current.clear()
    return true
  }, [])

  const refresh = useCallback(async () => {
    const next = await getGame(gameId)
    applyGame(next)
  }, [applyGame, gameId])

  useEffect(() => {
    if (!keysValid) return
    void refresh().catch((err: unknown) => {
      const detail = err instanceof Error ? err.message : String(err)
      setError(
        err instanceof ApiError && err.status !== 500
          ? `No game found for this link (${detail}). Ask the game host for a fresh link.`
          : detail,
      )
    })
  }, [refresh, keysValid])

  /** Local editor emit only — always mints a new slug. Hydrate never calls this. */
  const publishDraft = useCallback((action: PhaseAction | null) => {
    const current = gameRef.current
    const ws = socketRef.current
    if (!current || !ws || ws.readyState !== WebSocket.OPEN) return
    const slug = newDraftSlug()
    publishedSlugsRef.current.add(slug)
    ws.send(serializeGameWsDraft(current.history.length, slug, action))
  }, [])

  // Live board sync: Snapshot after commits, Draft as the acting seat edits.
  useEffect(() => {
    if (!keysValid || !playConfig) return

    let cancelled = false
    let reconnectTimer: number | undefined
    let backoffMs = WS_RECONNECT_MIN_MS

    const clearReconnect = () => {
      if (reconnectTimer !== undefined) {
        window.clearTimeout(reconnectTimer)
        reconnectTimer = undefined
      }
    }

    const scheduleReconnect = () => {
      clearReconnect()
      reconnectTimer = window.setTimeout(() => {
        void connect()
      }, backoffMs)
      backoffMs = Math.min(backoffMs * 2, WS_RECONNECT_MAX_MS)
    }

    const connect = async () => {
      if (cancelled) return
      // Heal gaps from broadcasts missed while disconnected.
      await refresh().catch(() => {})
      if (cancelled) return

      publishedSlugsRef.current.clear()
      const ws = new WebSocket(gameWebSocketUrl(gameId))
      socketRef.current = ws

      ws.onopen = () => {
        backoffMs = WS_RECONNECT_MIN_MS
      }

      ws.onmessage = (event) => {
        if (typeof event.data !== 'string') return
        const message = parseGameWsMessage(event.data)
        if (!message) return
        if (message.kind === 'Snapshot') {
          applyGame(message.game)
          return
        }
        // Own in-flight echo — drop at the WS layer (ack by removing from the set).
        if (publishedSlugsRef.current.has(message.slug)) {
          publishedSlugsRef.current.delete(message.slug)
          return
        }
        const current = gameRef.current
        const queries = queriesRef.current
        if (!current || !queries || message.history_len !== current.history.length) return
        const acting = actingSeatPower(queries, current.state)
        if (ownedPowersRef.current.includes(acting)) {
          setOwnDraftSync({ slug: message.slug, action: message.action })
          return
        }
        setRemoteDraft(message.action)
      }

      ws.onclose = () => {
        if (socketRef.current === ws) socketRef.current = null
        if (!cancelled) scheduleReconnect()
      }

      ws.onerror = () => {
        ws.close()
      }
    }

    void connect()

    return () => {
      cancelled = true
      clearReconnect()
      socketRef.current?.close()
      socketRef.current = null
    }
  }, [applyGame, gameId, keysValid, playConfig, refresh])

  useEffect(() => {
    if (!game || !playConfig) return
    const acting = actingSeatPower(playConfig.queries, game.state)
    if (ownedPowers.includes(acting)) {
      setPerspectivePower(acting)
    }
  }, [game, ownedPowers, playConfig])

  async function onAction(action: PhaseAction): Promise<boolean> {
    if (!game || !playConfig) return false
    if (isGameOverPhase(game.state.phase)) return false
    const acting = actingSeatPower(playConfig.queries, game.state)
    const privateKey = seatKeys[acting]
    if (!privateKey) return false
    setBusy(true)
    setError(null)
    try {
      const historyLen = game.history.length
      const signature = await signPhaseAction(
        playConfig.queries,
        gameId,
        historyLen,
        action,
        privateKey,
      )
      const next = await playAction(gameId, {
        action,
        history_len: historyLen,
        signature,
      })
      applyGame(next)
      return true
    } catch (err) {
      if (err instanceof ApiError && err.playError && playConfig) {
        try {
          // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
          setError(playConfig.queries.format_next_phase_error(JSON.stringify(err.playError), 'en'))
        } catch {
          setError(err.message)
        }
      } else {
        setError(
          err instanceof ApiError || err instanceof Error ? err.message : String(err),
        )
      }
      await refresh().catch(() => {})
      return false
    } finally {
      setBusy(false)
    }
  }

  if (!keysValid) {
    return (
      <p className="error seat-app-status" role="alert">
        This seat link is invalid: its signing keys are not valid. Open the table from the lobby.
      </p>
    )
  }

  if (configError) {
    return (
      <p className="error seat-app-status" role="alert">
        {configError}
      </p>
    )
  }

  return (
    <PresenceProvider>
      <div className="seat-app">
        {game && playConfig ? (
          <GameProvider
            value={{ config: playConfig.gameConfig, queries: playConfig.queries }}
          >
            <PlayerGameView
              game={game}
              perspectivePower={perspectivePower}
              ownedPowers={ownedPowers}
              busy={busy}
              remoteDraft={remoteDraft}
              ownDraftSync={ownDraftSync}
              onDraftChange={publishDraft}
              onAction={onAction}
            />
          </GameProvider>
        ) : error ? null : (
          <p className="muted seat-app-status">Loading game…</p>
        )}
        <ErrorModal message={error} onClose={() => setError(null)} />
      </div>
    </PresenceProvider>
  )
}

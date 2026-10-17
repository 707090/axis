import {
  createContext,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from 'react'
import { presenceWebSocketUrl } from '../api/lobby'
import { parsePresenceWsMessage } from '../api/presenceWs'

const WS_RECONNECT_MIN_MS = 500
const WS_RECONNECT_MAX_MS = 8000

const PresenceContext = createContext<ReadonlySet<string> | null>(null)

function onlineIdsFromStatuses(statuses: Record<string, string>): Set<string> {
  const online = new Set<string>()
  for (const [playerId, status] of Object.entries(statuses)) {
    if (status === 'online') online.add(playerId)
  }
  return online
}

/** Keep a lobby presence socket open while mounted; expose online player ids. */
export function PresenceProvider({ children }: { children: ReactNode }) {
  const [online, setOnline] = useState<ReadonlySet<string>>(() => new Set())

  useEffect(() => {
    let cancelled = false
    let socket: WebSocket | null = null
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
        connect()
      }, backoffMs)
      backoffMs = Math.min(backoffMs * 2, WS_RECONNECT_MAX_MS)
    }

    const connect = () => {
      if (cancelled) return
      const ws = new WebSocket(presenceWebSocketUrl())
      socket = ws

      ws.onopen = () => {
        backoffMs = WS_RECONNECT_MIN_MS
      }

      ws.onmessage = (event) => {
        if (typeof event.data !== 'string') return
        const message = parsePresenceWsMessage(event.data)
        if (!message) return
        if (message.kind === 'Snapshot') {
          setOnline(onlineIdsFromStatuses(message.statuses))
          return
        }
        setOnline((prev) => {
          const next = new Set(prev)
          if (message.status === 'online') next.add(message.player_id)
          else next.delete(message.player_id)
          return next
        })
      }

      ws.onclose = () => {
        if (socket === ws) socket = null
        if (!cancelled) {
          setOnline(new Set())
          scheduleReconnect()
        }
      }

      ws.onerror = () => {
        ws.close()
      }
    }

    connect()

    return () => {
      cancelled = true
      clearReconnect()
      socket?.close()
      socket = null
    }
  }, [])

  return <PresenceContext.Provider value={online}>{children}</PresenceContext.Provider>
}

/** Online lobby player ids from {@link PresenceProvider}, or empty when absent. */
export function useOnlinePlayerIds(): ReadonlySet<string> {
  return useContext(PresenceContext) ?? EMPTY_ONLINE
}

const EMPTY_ONLINE: ReadonlySet<string> = new Set()

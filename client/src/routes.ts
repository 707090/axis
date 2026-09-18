/** Minimal history-API routing: lobby `/` and `/rooms/:id`, `/admin`, `/editor`, and `/game/:id` table links. */

import { useEffect, useState } from 'react'

export type Route =
  | { kind: 'home' }
  | { kind: 'room'; id: string }
  | { kind: 'admin' }
  | { kind: 'editor' }
  | { kind: 'seat'; gameId: string; keys: string[] }
  | { kind: 'notFound'; path: string }

export function parseRoute(url: URL, base: string = import.meta.env.BASE_URL ?? '/'): Route {
  const normalizedBase = base.replace(/\/+$/, '')
  let path = url.pathname
  if (normalizedBase && (path === normalizedBase || path.startsWith(`${normalizedBase}/`))) {
    path = path.slice(normalizedBase.length)
  }
  path = path.replace(/\/+$/, '') || '/'
  if (path === '/') return { kind: 'home' }
  if (path === '/admin') return { kind: 'admin' }
  if (path === '/editor') return { kind: 'editor' }
  const room = /^\/rooms\/([^/]+)$/.exec(path)
  if (room) return { kind: 'room', id: room[1] }
  const game = /^\/game\/([^/]+)$/.exec(path)
  if (game) {
    const gameId = decodeURIComponent(game[1])
    const keysParam = url.searchParams.get('keys')
    if (gameId && keysParam !== null) {
      const keys = keysParam.split(',')
      if (keys.some((key) => key.length > 0)) {
        return { kind: 'seat', gameId, keys }
      }
    }
  }
  return { kind: 'notFound', path: url.pathname }
}

export function useRoute(): Route {
  const [route, setRoute] = useState(() => parseRoute(new URL(window.location.href)))
  useEffect(() => {
    const onPop = () => setRoute(parseRoute(new URL(window.location.href)))
    window.addEventListener('popstate', onPop)
    return () => window.removeEventListener('popstate', onPop)
  }, [])
  return route
}

export function navigate(path: string): void {
  window.history.pushState(null, '', path)
  window.dispatchEvent(new PopStateEvent('popstate'))
}

/** In-app path under Vite `base` (dev and prod `/editor`). */
export function appPath(suffix: string, base: string = import.meta.env.BASE_URL ?? '/'): string {
  const root = base.endsWith('/') ? base : `${base}/`
  return `${root}${suffix.replace(/^\//, '')}`
}

/** Catalog-indexed private keys; empty/missing slots are powers this player does not own. */
export function denseSeatKeys(
  entries: readonly { power_id: number; private_key: string }[],
  powerCount?: number,
): (string | null)[] {
  let len = powerCount ?? 0
  for (const entry of entries) {
    len = Math.max(len, entry.power_id + 1)
  }
  const keys: (string | null)[] = Array.from({ length: len }, () => null)
  for (const entry of entries) {
    keys[entry.power_id] = entry.private_key
  }
  return keys
}

/** Absolute `/game/:id` URL; private keys travel as a dense comma-separated `keys` query (base64url). */
export function seatUrl(
  gameId: string,
  seatKeys: readonly (string | null | undefined)[],
  origin: string = typeof window !== 'undefined' ? window.location.origin : 'http://localhost',
  base: string = import.meta.env.BASE_URL ?? '/',
): string {
  const root = base.endsWith('/') ? base : `${base}/`
  const url = new URL(`game/${encodeURIComponent(gameId)}`, `${origin}${root}`)
  url.searchParams.set(
    'keys',
    seatKeys.map((key) => (key ? key.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '') : '')).join(','),
  )
  return url.toString()
}

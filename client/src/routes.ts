/** Minimal history-API routing: lobby `/` and `/rooms/:id`, `/editor`, and per-seat `/game` links. */

import { useEffect, useState } from 'react'
import type { PowerId } from './game/api/types'

export type Route =
  | { kind: 'home' }
  | { kind: 'room'; id: string }
  | { kind: 'editor' }
  | { kind: 'seat'; gameId: string; power: PowerId; key: string }
  | { kind: 'notFound'; path: string }

export function parseRoute(url: URL, base: string = import.meta.env.BASE_URL ?? '/'): Route {
  const normalizedBase = base.replace(/\/+$/, '')
  let path = url.pathname
  if (normalizedBase && (path === normalizedBase || path.startsWith(`${normalizedBase}/`))) {
    path = path.slice(normalizedBase.length)
  }
  path = path.replace(/\/+$/, '') || '/'
  if (path === '/') return { kind: 'home' }
  if (path === '/editor' || path === '/admin') return { kind: 'editor' }
  const room = /^\/rooms\/([^/]+)$/.exec(path)
  if (room) return { kind: 'room', id: room[1] }
  if (path === '/game') {
    const gameId = url.searchParams.get('id')
    const power = Number(url.searchParams.get('power'))
    const key = url.searchParams.get('key')
    if (gameId && key && Number.isInteger(power) && power >= 0) {
      return { kind: 'seat', gameId, power: power as PowerId, key }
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

/** Absolute `/game` URL for one seat; the private key travels base64url-encoded. */
export function seatUrl(
  gameId: string,
  power: PowerId,
  privateKeyB64: string,
  origin: string = typeof window !== 'undefined' ? window.location.origin : 'http://localhost',
  base: string = import.meta.env.BASE_URL ?? '/',
): string {
  const root = base.endsWith('/') ? base : `${base}/`
  const url = new URL('game', `${origin}${root}`)
  url.searchParams.set('id', gameId)
  url.searchParams.set('power', String(power))
  url.searchParams.set('key', privateKeyB64.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, ''))
  return url.toString()
}

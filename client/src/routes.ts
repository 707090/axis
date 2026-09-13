/** Minimal history-API routing: lobby, `/editor`, and per-seat `/game` links. */

import { useEffect, useState } from 'react'
import type { PowerId } from './api/types'
import { toBase64Url } from './auth/seatKeys'

export type Route =
  | { kind: 'lobby' }
  | { kind: 'editor' }
  | { kind: 'seat'; gameId: string; power: PowerId; key: string }
  | { kind: 'notFound'; path: string }

export function parseRoute(url: URL): Route {
  const path = url.pathname.replace(/\/+$/, '') || '/'
  if (path === '/') return { kind: 'lobby' }
  if (path === '/editor' || path === '/admin') return { kind: 'editor' }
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

/** Absolute `/game` URL for one seat; the private key travels base64url-encoded. */
export function seatUrl(gameId: string, power: PowerId, privateKeyB64: string): string {
  const url = new URL('/game', window.location.origin)
  url.searchParams.set('id', gameId)
  url.searchParams.set('power', String(power))
  url.searchParams.set('key', toBase64Url(privateKeyB64))
  return url.toString()
}

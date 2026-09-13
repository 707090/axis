import { useEffect, useState } from 'react'

export type Route = { kind: 'home' } | { kind: 'room'; id: string } | { kind: 'notFound'; path: string }

export function parseRoute(url: URL): Route {
  const path = url.pathname.replace(/\/+$/, '') || '/'
  if (path === '/') return { kind: 'home' }
  const room = /^\/rooms\/([^/]+)$/.exec(path)
  if (room) return { kind: 'room', id: room[1] }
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

/** Game SPA seat URL. Dev: Vite 5173 `/game`; prod: same-origin `/play/game`. */
export function gameSeatUrl(gameId: string, powerId: number, privateKeyB64: string): string {
  const key = privateKeyB64.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
  const configured = import.meta.env.VITE_GAME_ORIGIN
  const origin =
    typeof configured === 'string' && configured.length > 0
      ? configured.replace(/\/+$/, '')
      : import.meta.env.DEV
        ? 'http://127.0.0.1:5173'
        : window.location.origin
  const path = import.meta.env.DEV || (typeof configured === 'string' && configured.length > 0) ? '/game' : '/play/game'
  const url = new URL(path, `${origin}/`)
  url.searchParams.set('id', gameId)
  url.searchParams.set('power', String(powerId))
  url.searchParams.set('key', key)
  return url.toString()
}

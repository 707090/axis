/**
 * Game-client routing (no WASM). Run:
 *   npx --yes tsx src/routes.test.ts
 */
import { appPath, parseRoute, seatUrl } from './routes'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const origin = 'http://example.test'

{
  const r = parseRoute(new URL(`${origin}/`), '/')
  assert(r.kind === 'pointer', 'dev / is pointer')
}

{
  const r = parseRoute(new URL(`${origin}/play/`), '/play/')
  assert(r.kind === 'pointer', 'prod /play/ is pointer')
}

{
  const r = parseRoute(new URL(`${origin}/play`), '/play/')
  assert(r.kind === 'pointer', 'prod /play without slash is pointer')
}

{
  const r = parseRoute(new URL(`${origin}/editor`), '/')
  assert(r.kind === 'editor', 'dev /editor')
}

{
  const r = parseRoute(new URL(`${origin}/admin`), '/')
  assert(r.kind === 'editor', 'dev /admin is editor')
}

{
  const r = parseRoute(new URL(`${origin}/play/editor`), '/play/')
  assert(r.kind === 'editor', 'prod /play/editor')
}

{
  const r = parseRoute(new URL(`${origin}/play/game?id=abc&power=0&key=k`), '/play/')
  assert(
    r.kind === 'seat' && r.gameId === 'abc' && r.power === 0 && r.key === 'k',
    'prod seat',
  )
}

{
  const r = parseRoute(new URL(`${origin}/game?id=abc&power=1&key=k`), '/')
  assert(r.kind === 'seat' && r.power === 1, 'dev seat')
}

{
  const r = parseRoute(new URL(`${origin}/play/nope`), '/play/')
  assert(r.kind === 'notFound', 'unknown path under base')
}

{
  const r = parseRoute(new URL(`${origin}/game`), '/')
  assert(r.kind === 'notFound', 'seat missing query is notFound')
}

assert(appPath('/editor', '/') === '/editor', 'dev editor path')
assert(appPath('/editor', '/play/') === '/play/editor', 'prod editor path')
assert(appPath('/game', '/play/') === '/play/game', 'prod game path')
assert(appPath('/', '/play/') === '/play/', 'prod home path')
assert(
  appPath('/geometry/aa_1942.json', '/play/') === '/play/geometry/aa_1942.json',
  'prod geometry path',
)

{
  const url = new URL(seatUrl('gid', 2, 'abc+def/', origin, '/play/'))
  assert(url.pathname === '/play/game', `seat pathname ${url.pathname}`)
  assert(url.searchParams.get('id') === 'gid', 'seat id')
  assert(url.searchParams.get('power') === '2', 'seat power')
  assert(url.searchParams.get('key') === 'abc-def_', 'seat key is base64url')
}

{
  const url = new URL(seatUrl('gid', 0, 'key', origin, '/'))
  assert(url.pathname === '/game', `dev seat pathname ${url.pathname}`)
}

console.log('routes tests ok')

/**
 * Client routing (no WASM). Run:
 *   npx --yes tsx src/routes.test.ts
 */
import { appPath, parseRoute, seatUrl } from './routes'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const origin = 'http://example.test'

{
  const r = parseRoute(new URL(`${origin}/`), '/')
  assert(r.kind === 'home', 'dev / is home')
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
  const r = parseRoute(new URL(`${origin}/rooms/abc-123`), '/')
  assert(r.kind === 'room' && r.id === 'abc-123', 'room id')
}

{
  const r = parseRoute(new URL(`${origin}/game?id=abc&power=1&key=k`), '/')
  assert(r.kind === 'seat' && r.power === 1 && r.gameId === 'abc' && r.key === 'k', 'dev seat')
}

{
  const r = parseRoute(new URL(`${origin}/nope`), '/')
  assert(r.kind === 'notFound', 'unknown path')
}

{
  const r = parseRoute(new URL(`${origin}/game`), '/')
  assert(r.kind === 'notFound', 'seat missing query is notFound')
}

{
  const r = parseRoute(new URL(`${origin}/play/game?id=abc&power=0&key=k`), '/')
  assert(r.kind === 'notFound', '/play is not a prefix')
}

assert(appPath('/editor', '/') === '/editor', 'editor path')
assert(appPath('/game', '/') === '/game', 'game path')
assert(appPath('/', '/') === '/', 'home path')
assert(appPath('/rooms/x', '/') === '/rooms/x', 'room path')
assert(appPath('/geometry/aa_1942.json', '/') === '/geometry/aa_1942.json', 'geometry path')

{
  const url = new URL(seatUrl('gid', 2, 'abc+def/', origin, '/'))
  assert(url.pathname === '/game', `seat pathname ${url.pathname}`)
  assert(url.searchParams.get('id') === 'gid', 'seat id')
  assert(url.searchParams.get('power') === '2', 'seat power')
  assert(url.searchParams.get('key') === 'abc-def_', 'seat key is base64url')
}

console.log('routes tests ok')

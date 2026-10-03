/**
 * Client routing (no WASM). Run:
 *   npx --yes tsx src/routes.test.ts
 */
import { appPath, denseSeatKeys, parseRoute, seatUrl } from './routes'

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
  assert(r.kind === 'notFound', '/admin is notFound')
}

{
  const r = parseRoute(new URL(`${origin}/rooms/abc-123`), '/')
  assert(r.kind === 'room' && r.id === 'abc-123', 'room id')
}

{
  const r = parseRoute(new URL(`${origin}/game/abc`), '/')
  assert(r.kind === 'seat' && r.gameId === 'abc', 'dev seat by path')
}

{
  const r = parseRoute(new URL(`${origin}/game/abc?keys=k0,,k2`), '/')
  assert(r.kind === 'seat' && r.gameId === 'abc', 'legacy keys query is ignored')
}

{
  const r = parseRoute(new URL(`${origin}/nope`), '/')
  assert(r.kind === 'notFound', 'unknown path')
}

{
  const r = parseRoute(new URL(`${origin}/game`), '/')
  assert(r.kind === 'notFound', 'seat missing id is notFound')
}

{
  const r = parseRoute(new URL(`${origin}/game?id=abc&power=1&key=k`), '/')
  assert(r.kind === 'notFound', 'legacy query seat is notFound')
}

{
  const r = parseRoute(new URL(`${origin}/play/game/abc`), '/')
  assert(r.kind === 'notFound', '/play is not a prefix')
}

assert(appPath('/editor', '/') === '/editor', 'editor path')
assert(appPath('/game', '/') === '/game', 'game path')
assert(appPath('/', '/') === '/', 'home path')
assert(appPath('/rooms/x', '/') === '/rooms/x', 'room path')
assert(appPath('/geometry/aa_1942.json', '/') === '/geometry/aa_1942.json', 'geometry path')

{
  const built = denseSeatKeys(
    [
      { power_id: 0, private_key: 'k0' },
      { power_id: 2, private_key: 'abc+def/' },
    ],
    4,
  )
  assert(built.length === 4, 'dense length uses powerCount')
  assert(built[0] === 'k0' && built[1] === null && built[2] === 'abc+def/' && built[3] === null, 'dense holes')

  const url = new URL(seatUrl('gid', origin, '/'))
  assert(url.pathname === '/game/gid', `seat pathname ${url.pathname}`)
  assert(url.search === '', 'no keys query')
  assert(url.searchParams.get('id') === null, 'no id query')

  const parsed = parseRoute(url, '/')
  assert(parsed.kind === 'seat' && parsed.gameId === 'gid', 'seatUrl round-trips through parseRoute')
}

{
  const built = denseSeatKeys([{ power_id: 2, private_key: 'k2' }])
  assert(built.length === 3 && built[0] === null && built[2] === 'k2', 'dense length from max power_id')
}

console.log('routes tests ok')

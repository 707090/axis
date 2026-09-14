/**
 * Seat key helpers (no WASM). Run:
 *   npx --yes tsx src/game/auth/seatKeys.test.ts
 */
import { isSeatKeyValid, toBase64Url } from './seatKeys'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

assert(toBase64Url('abc+def/') === 'abc-def_', 'base64url')

const bytes = new Uint8Array(32)
const binary = String.fromCharCode(...bytes)
const b64 = btoa(binary).replace(/=+$/, '')
assert(isSeatKeyValid(b64), '32-byte key is valid')
assert(isSeatKeyValid(toBase64Url(b64)), 'base64url 32-byte key is valid')
assert(!isSeatKeyValid('nope'), 'garbage key is invalid')
assert(!isSeatKeyValid(''), 'empty key is invalid')

console.log('seatKeys tests ok')

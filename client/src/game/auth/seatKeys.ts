/** Seat signing: validate URL keys and sign playAction payloads. */

import type { GameState, PhaseAction, PowerId } from '../api/types'
import { actionSigningMessage, actingPower, type EngineQueries } from '../engine'

function bytesToB64(bytes: Uint8Array): string {
  let binary = ''
  for (const b of bytes) binary += String.fromCharCode(b)
  return btoa(binary).replace(/=+$/, '')
}

/** Accepts standard or base64url input (URL params carry the latter). */
function b64ToBytes(b64: string): Uint8Array {
  const normalized = b64.replace(/-/g, '+').replace(/_/g, '/').replace(/ /g, '+')
  const padded = normalized + '='.repeat((4 - (normalized.length % 4)) % 4)
  const binary = atob(padded)
  const out = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i++) out[i] = binary.charCodeAt(i)
  return out
}

/** Guards seat links whose key param was truncated or mangled in transit. */
export function isSeatKeyValid(b64: string): boolean {
  try {
    return b64ToBytes(b64).length === 32
  } catch {
    return false
  }
}

export function toBase64Url(b64: string): string {
  return b64.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

async function loadEd() {
  return import('@noble/ed25519')
}

/** Derive acting seat the same way the engine does (via WASM). */
export function actingSeatPower(queries: EngineQueries, state: GameState): PowerId {
  return actingPower(queries, state)
}

export async function signPhaseAction(
  queries: EngineQueries,
  gameId: string,
  historyLen: number,
  action: PhaseAction,
  privateKeyB64: string,
): Promise<string> {
  const ed = await loadEd()
  const message = actionSigningMessage(queries, gameId, historyLen, action)
  const signature = await ed.signAsync(message, b64ToBytes(privateKeyB64))
  return bytesToB64(signature)
}

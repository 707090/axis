/** Hotseat seat keypairs: generate, persist, and sign playAction payloads. */

import type { PhaseAction, PowerId } from '../api/types'
import { actionSigningMessage, actingPower } from '../engine'
import type { GameState } from '../api/types'

const STORAGE_PREFIX = 'axis-seat-keys-v1:'

export type SeatKeypair = {
  publicKey: string
  privateKey: string
}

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

/** Generate one Ed25519 keypair per catalog power (unpadded base64). */
export async function generateSeatKeypairs(powerCount: number): Promise<SeatKeypair[]> {
  const ed = await loadEd()
  const seats: SeatKeypair[] = []
  for (let i = 0; i < powerCount; i++) {
    const privateKey = ed.utils.randomPrivateKey()
    const publicKey = await ed.getPublicKeyAsync(privateKey)
    seats.push({
      publicKey: bytesToB64(publicKey),
      privateKey: bytesToB64(privateKey),
    })
  }
  return seats
}

export function storeSeatKeys(gameId: string, seats: SeatKeypair[]): void {
  localStorage.setItem(STORAGE_PREFIX + gameId, JSON.stringify(seats))
}

export function loadSeatKeys(gameId: string): SeatKeypair[] | null {
  const raw = localStorage.getItem(STORAGE_PREFIX + gameId)
  if (!raw) return null
  try {
    const parsed = JSON.parse(raw) as SeatKeypair[]
    if (!Array.isArray(parsed) || parsed.length === 0) return null
    return parsed
  } catch {
    return null
  }
}

export function removeSeatKeys(gameId: string): void {
  localStorage.removeItem(STORAGE_PREFIX + gameId)
}

/** Derive acting seat the same way the engine does (via WASM). */
export function actingSeatPower(state: GameState): PowerId {
  return actingPower(state)
}

export async function signPhaseAction(
  gameId: string,
  historyLen: number,
  action: PhaseAction,
  privateKeyB64: string,
): Promise<string> {
  const ed = await loadEd()
  const message = actionSigningMessage(gameId, historyLen, action)
  const signature = await ed.signAsync(message, b64ToBytes(privateKeyB64))
  return bytesToB64(signature)
}

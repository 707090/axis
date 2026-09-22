/** Persisted UI scale. `1` is the default root font size. */
export const UI_SCALE_STORAGE_KEY = 'axis-ui-scale'
export const UI_SCALE_MIN = 1
export const UI_SCALE_MAX = 2
export const UI_SCALE_DEFAULT = 1

const listeners = new Set<() => void>()

export function parseUiScale(raw: string | null): number {
  if (raw == null || raw.trim() === '') return UI_SCALE_DEFAULT
  const n = Number(raw)
  if (!Number.isFinite(n)) return UI_SCALE_DEFAULT
  return Math.min(UI_SCALE_MAX, Math.max(UI_SCALE_MIN, n))
}

export function readUiScale(): number {
  try {
    return parseUiScale(localStorage.getItem(UI_SCALE_STORAGE_KEY))
  } catch {
    return UI_SCALE_DEFAULT
  }
}

export function applyUiScale(scale: number): void {
  document.documentElement.style.setProperty('--ui-scale', String(parseUiScale(String(scale))))
}

export function writeUiScale(scale: number): void {
  const next = parseUiScale(String(scale))
  try {
    localStorage.setItem(UI_SCALE_STORAGE_KEY, String(next))
  } catch {
    // Private mode or a full store: still apply for this page.
  }
  applyUiScale(next)
  for (const listener of listeners) listener()
}

export function subscribeUiScale(listener: () => void): () => void {
  listeners.add(listener)
  const onStorage = (event: StorageEvent) => {
    if (event.key !== UI_SCALE_STORAGE_KEY) return
    applyUiScale(readUiScale())
    listener()
  }
  window.addEventListener('storage', onStorage)
  return () => {
    listeners.delete(listener)
    window.removeEventListener('storage', onStorage)
  }
}

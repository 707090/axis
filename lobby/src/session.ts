const STORAGE_KEY = 'axis-lobby-name'

export function loadPlayerName(): string | null {
  try {
    const raw = sessionStorage.getItem(STORAGE_KEY)
    const name = raw?.trim() ?? ''
    return name.length > 0 ? name : null
  } catch {
    return null
  }
}

export function storePlayerName(name: string): void {
  sessionStorage.setItem(STORAGE_KEY, name)
}

export function clearPlayerName(): void {
  sessionStorage.removeItem(STORAGE_KEY)
}

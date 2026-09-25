import type { PowerId } from '../api/types'
import purchaseSvg from './icons/purchase.svg?raw'
import settingsSvg from './icons/settings.svg?raw'
import './headerChrome.css'

export const HEADER_INK = '#243447'
export const HEADER_WHITE = '#ffffff'

const HEADER_ICONS = {
  purchase: purchaseSvg,
  settings: settingsSvg,
} as const

export function HeaderIcon({ kind }: { kind: keyof typeof HEADER_ICONS }) {
  return (
    <span
      className="board-game-header-icon"
      aria-hidden="true"
      dangerouslySetInnerHTML={{ __html: HEADER_ICONS[kind] }}
    />
  )
}

export function powerInk(power: PowerId): string {
  // UK yellow / Japan gold need dark ink on the fill.
  if (power === 2 || power === 3) return HEADER_INK
  return HEADER_WHITE
}

export function OnlineDot({
  online,
  onAccent,
  lightAccent,
}: {
  online: boolean
  onAccent?: boolean
  lightAccent?: boolean
}) {
  const className = [
    'board-game-header-online',
    online ? 'is-online' : '',
    onAccent ? 'on-accent' : '',
    lightAccent ? 'is-light' : '',
  ]
    .filter(Boolean)
    .join(' ')
  return (
    <span
      className={className}
      title={online ? 'Online' : 'Offline'}
      aria-label={online ? 'Online' : 'Offline'}
    />
  )
}

export function YouBadge({ lightAccent }: { lightAccent?: boolean }) {
  return (
    <span
      className={
        lightAccent
          ? 'board-game-header-you on-accent is-light'
          : 'board-game-header-you on-accent'
      }
    >
      YOU
    </span>
  )
}

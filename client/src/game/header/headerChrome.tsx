import type { PowerId } from '../api/types'
import './headerChrome.css'

export const HEADER_INK = '#243447'
export const HEADER_WHITE = '#ffffff'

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

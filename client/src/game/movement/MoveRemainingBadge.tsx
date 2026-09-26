import './MoveRemainingBadge.css'

export type MoveRemainingBadgeProps = {
  left: number
  max: number
}

/** Plain-in-row remaining travel hops (ticks + left/max). No chip chrome. */
export function MoveRemainingBadge({ left, max }: MoveRemainingBadgeProps) {
  if (max <= 0) return null
  const spent = left === 0
  return (
    <span
      className="move-remaining"
      title={`${left} of ${max} movement remaining`}
    >
      <span className="move-remaining-label">Move</span>
      <span className="move-remaining-row">
        <span className="move-remaining-ticks" aria-hidden="true">
          {Array.from({ length: max }, (_, i) => (
            <span
              key={i}
              className={i < left ? 'move-remaining-tick is-left' : 'move-remaining-tick'}
            />
          ))}
        </span>
        <span className={spent ? 'move-remaining-count is-spent' : 'move-remaining-count'}>
          {left}/{max}
        </span>
      </span>
    </span>
  )
}

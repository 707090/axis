import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import type { BoardLayer, TerritoryId, UnitStack } from '../api/types'
import { readUiScale, subscribeUiScale } from '../../uiScale'
import { ChipIcon } from '../ui/ChipIcon'
import '../ui/Chip.css'
import { contrastInk } from './gameConfig'
import { useGame } from '../GameContext'
import type { StackChipMember } from './stackChipGroups'
import './StackGroupPopover.css'
import clsx from 'clsx'

export type ExpandedStackGroup = {
  readonly territoryId: TerritoryId
  readonly groupKey: string
  readonly layer: BoardLayer
  /** Board-space center of the collapsed chip (for anchoring). */
  readonly boardX: number
  readonly boardY: number
  readonly members: readonly StackChipMember[]
}

type StackGroupPopoverProps = {
  expanded: ExpandedStackGroup
  selectedStackIndex: number | null
  /** Members the current player may select (others render disabled). */
  selectableStackIndexes: ReadonlySet<number>
  transform: { zoom: number; pan: { x: number; y: number } }
  viewportWidth: number
  viewportHeight: number
  onSelectMember: (stackIndex: number) => void
  onClose: () => void
}

function contrastInkCss(hex: string): string {
  return `#${contrastInk(hex).toString(16).padStart(6, '0')}`
}

function memberNote(stack: UnitStack): string {
  const parts: string[] = []
  const fuel = stack.abilities.fuel
  if (fuel !== undefined && fuel !== null) parts.push(`fuel ${fuel}`)
  if (stack.abilities.sustain_damage === true) parts.push('damaged')
  const cargo = stack.abilities.cargo
  if (cargo && cargo.length > 0) parts.push(`cargo ${cargo.length}`)
  if (stack.moved === true) parts.push('moved')
  return parts.join(' · ')
}

function MemberChip({
  stack,
  selected,
  selectable,
  onSelect,
}: {
  stack: UnitStack
  selected: boolean
  selectable: boolean
  onSelect: () => void
}) {
  const { config: gameConfig } = useGame()
  const { geometry } = gameConfig
  const fill = geometry.powerColor(stack.power, 'chip_fill')
  const ink = contrastInkCss(fill)
  const name = gameConfig.unitName(stack.unit)
  const abbrev = gameConfig.unitAbbrev(stack.unit)
  const note = memberNote(stack)
  const title = note ? `${name} ×${stack.count} (${note})` : `${name} ×${stack.count}`

  return (
    <button
      type="button"
      className={clsx('stack-group-popover-chip', {
        'is-selected': selected,
        'is-disabled': !selectable,
      })}
      style={{ background: fill, color: ink }}
      title={title}
      disabled={!selectable}
      onClick={onSelect}
    >
      <ChipIcon unitId={stack.unit} fallback={abbrev} />
      <span className="stack-group-popover-qty">{stack.count}</span>
      {note ? <span className="stack-group-popover-note">{note}</span> : null}
    </button>
  )
}

export function StackGroupPopover({
  expanded,
  selectedStackIndex,
  selectableStackIndexes,
  transform,
  viewportWidth,
  viewportHeight,
  onSelectMember,
  onClose,
}: StackGroupPopoverProps) {
  const { config: gameConfig } = useGame()
  const rootRef = useRef<HTMLDivElement>(null)
  const uiScale = useSyncExternalStore(subscribeUiScale, readUiScale, () => 1)
  const [box, setBox] = useState({ width: 0, height: 0 })

  const unitName = gameConfig.unitName(expanded.members[0]?.stack.unit ?? 0)
  const anchorX = transform.pan.x + expanded.boardX * transform.zoom
  const anchorY = transform.pan.y + expanded.boardY * transform.zoom

  useLayoutEffect(() => {
    const el = rootRef.current
    if (!el) return
    setBox({ width: el.offsetWidth, height: el.offsetHeight })
  }, [expanded.groupKey, expanded.members.length, uiScale])

  const edge = 8 * uiScale
  const maxLeft = Math.max(edge, viewportWidth - Math.max(box.width, 120 * uiScale) - edge)
  const maxTop = Math.max(edge, viewportHeight - Math.max(box.height, 80 * uiScale) - edge)
  const left = Math.min(Math.max(edge, anchorX + 10 * uiScale), maxLeft)
  const top = Math.min(Math.max(edge, anchorY + 10 * uiScale), maxTop)

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (event.key !== 'Escape') return
      event.preventDefault()
      onClose()
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [onClose])

  return (
    <div
      ref={rootRef}
      className="stack-group-popover"
      role="dialog"
      aria-label={`${unitName} stacks`}
      style={{ left, top }}
      onPointerDown={(e) => e.stopPropagation()}
      onPointerMove={(e) => e.stopPropagation()}
      onPointerUp={(e) => e.stopPropagation()}
      onWheel={(e) => e.stopPropagation()}
    >
      <div className="stack-group-popover-header">
        <span className="stack-group-popover-title">{unitName}</span>
        <button
          type="button"
          className="stack-group-popover-close"
          aria-label="Close stack group"
          onClick={onClose}
        >
          ×
        </button>
      </div>
      <div className="stack-group-popover-body">
        {expanded.members.map((member) => (
          <MemberChip
            key={`${member.layer}:${member.stackIndex}`}
            stack={member.stack}
            selected={selectedStackIndex === member.stackIndex}
            selectable={selectableStackIndexes.has(member.stackIndex)}
            onSelect={() => onSelectMember(member.stackIndex)}
          />
        ))}
      </div>
    </div>
  )
}

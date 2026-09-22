import { useEffect, useState } from 'react'

export type UseDockExpandOptions = {
  compact: boolean
  /** Mobile expanded — parent (e.g. board tap-to-dismiss) can collapse it. */
  onExpandedChange?: (expanded: boolean) => void
}

export type UseDockExpandResult = {
  expanded: boolean
  setExpanded: (next: boolean) => void
}

/** Single shared expand/collapse boolean for the bottom dock; always expanded once not compact. */
export function useDockExpand({ compact, onExpandedChange }: UseDockExpandOptions): UseDockExpandResult {
  const [expanded, setExpandedState] = useState(!compact)

  useEffect(() => {
    if (!compact) {
      setExpandedState(true)
      onExpandedChange?.(false)
    }
  }, [compact, onExpandedChange])

  function setExpanded(next: boolean) {
    setExpandedState(next)
    onExpandedChange?.(compact && next)
  }

  return { expanded, setExpanded }
}

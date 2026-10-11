import { useEffect, useState } from 'react'

/** Used for mobile view. A shared state for expand/collapse state which automatically gets set to expanded if no longer using mobile view. */
export function useDockExpand(useMobileView: boolean, onExpandedChange?: (expanded: boolean) => void): { expanded: boolean, setExpanded: (next: boolean) => void } {
  const [expanded, setExpandedState] = useState(!useMobileView)

  useEffect(() => {
    if (!useMobileView) {
      setExpandedState(true)
      onExpandedChange?.(false)
    }
  }, [useMobileView, onExpandedChange])

  function setExpanded(next: boolean) {
    setExpandedState(next)
    onExpandedChange?.(useMobileView && next)
  }

  return { expanded, setExpanded }
}

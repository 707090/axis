import { useEffect, useState } from 'react'

/** Shared expand/collapse state; desktop is always expanded. */
export function useDockExpand(useMobileView: boolean): {
  expanded: boolean
  setExpanded: (next: boolean) => void
} {
  const [expanded, setExpanded] = useState(!useMobileView)

  useEffect(() => {
    if (!useMobileView) {
      setExpanded(true)
    }
  }, [useMobileView])

  return { expanded, setExpanded }
}

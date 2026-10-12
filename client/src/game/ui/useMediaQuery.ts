import { useEffect, useState } from 'react'

const COMPACT_MQ = '(max-width: 900px), (max-height: 560px)'
const PORTRAIT_MQ = '(orientation: portrait)'

/** Subscribe to a CSS media query; updates when the match changes. */
export function useMediaQuery(query: string, ssrDefault = false): boolean {
  const [matches, setMatches] = useState(() =>
    typeof window !== 'undefined' ? window.matchMedia(query).matches : ssrDefault,
  )
  useEffect(() => {
    const mq = window.matchMedia(query)
    const onChange = () => setMatches(mq.matches)
    onChange()
    mq.addEventListener('change', onChange)
    return () => mq.removeEventListener('change', onChange)
  }, [query])
  return matches
}

/** Narrow / short viewport — purchase & mobilization docks collapse. */
export function useMobileControls(): boolean {
  return useMediaQuery(COMPACT_MQ, false)
}

/** Portrait orientation — UnitTransfer tray stacking when compact. */
export function usePortraitLayout(): boolean {
  return useMediaQuery(PORTRAIT_MQ, true)
}

import { useEffect, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import { getMicMuted } from '../../lib/tauri'

/**
 * Whether the default microphone is muted or silent. Follows changes made
 * from Talkey's tray and from outside, such as a Stream Deck button.
 */
export function useMicMuted(): boolean {
  const [muted, setMuted] = useState(false)

  useEffect(() => {
    let cancelled = false
    let unlisten: (() => void) | null = null
    // Promise.resolve keeps a missing backend (tests, a stale build) from
    // throwing inside the effect.
    Promise.resolve()
      .then(() => getMicMuted())
      .then((value) => {
        if (!cancelled) setMuted(value)
      })
      .catch(() => {})
    Promise.resolve()
      .then(() => listen<boolean>('mic:muted', (e) => setMuted(e.payload)))
      .then((fn) => {
        if (cancelled) fn()
        else unlisten = fn
      })
      .catch(() => {})
    return () => {
      cancelled = true
      unlisten?.()
    }
  }, [])

  return muted
}

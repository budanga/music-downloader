import { useEffect, useRef } from 'react'
import { useLocation } from 'react-router-dom'
import { useToast } from '../components/ui/Toast'
import type { Song } from '../../../shared/types'

/** Wait this long without another finished download before showing the toast... */
const QUIET_MS = 1500
/** ...but never longer than this while downloads keep finishing */
const MAX_WAIT_MS = 6000

/** Toast text for a batch of finished downloads */
export function downloadToastMessage(titles: string[]): string {
  if (titles.length === 1) return `«${titles[0]}» ya está en tu archivo`
  return `${titles.length} canciones ya están en tu archivo`
}

/**
 * "Avisos al terminar una descarga": a toast when downloads finish. Kept out of the way:
 * downloads that finish close together (a playlist) give a single toast, and none is shown
 * on the Downloads page, which already shows each one finishing.
 */
export function useDownloadToasts(): void {
  const { show } = useToast()
  const { pathname } = useLocation()
  const pathRef = useRef(pathname)
  useEffect(() => {
    pathRef.current = pathname
  }, [pathname])

  useEffect(() => {
    let titles: string[] = []
    let firstAt = 0
    let timer: ReturnType<typeof setTimeout> | null = null

    const flush = async () => {
      timer = null
      const batch = titles
      titles = []
      if (!batch.length || pathRef.current.startsWith('/downloads')) return
      const enabled = await window.api.settings.get('showNotifications').catch(() => true)
      if (enabled !== false) show(downloadToastMessage(batch), 'success')
    }

    const unsubscribe = window.api.on.downloadCompleted(({ song }) => {
      const now = Date.now()
      if (!titles.length) firstAt = now
      titles.push((song as Song).title)
      if (timer) clearTimeout(timer)
      const wait = Math.min(QUIET_MS, Math.max(0, firstAt + MAX_WAIT_MS - now))
      timer = setTimeout(flush, wait)
    })

    return () => {
      unsubscribe()
      if (timer) clearTimeout(timer)
    }
  }, [show])
}

import { useEffect, useCallback, useState, useRef } from 'react'
import { getStatus } from '../shared/ipc/host'
import { checkBoundary } from '../shared/ipc/window'
import type { HostStatus } from '../shared/ipc/bindings'

export function useSession() {
  const [host, setHost] = useState<HostStatus | null>(null)
  const [loading, setLoading] = useState(true)
  const [events, setEvents] = useState<{ time: Date; message: string }[]>([])
  const [diagnostic, setDiagnostic] = useState<'idle' | 'checking' | 'blocked' | 'failed'>('idle')
  const busy = useRef(false)
  const record = useCallback((message: string) => {
    const item = { time: new Date(), message }
    setEvents((old) => [item, ...old].slice(0, 50))
  }, [])
  const refresh = useCallback(async () => {
    if (busy.current) return
    busy.current = true
    setLoading(true)
    try {
      setHost(await getStatus())
      record('Desktop status received')
    } catch {
      setHost(null)
      record('Desktop host unavailable')
    } finally {
      setLoading(false)
      busy.current = false
    }
  }, [record])
  useEffect(() => {
    void refresh()
  }, [refresh])
  async function verify() {
    setDiagnostic('checking')
    const blocked = await checkBoundary()
    setDiagnostic(blocked ? 'blocked' : 'failed')
    record(blocked ? 'Window title read blocked by policy' : 'Could not verify window policy')
  }
  return { host, loading, events, refresh, record, diagnostic, verify }
}
export type Session = ReturnType<typeof useSession>

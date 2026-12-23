import { useCallback, useEffect, useRef, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { subscribeMetrics, type MetricsSubscription } from '../../shared/ipc/monitor'
import type { MetricsSample } from '../../shared/ipc/bindings'

const MAX_HISTORY = 60

export function useMetrics(enabled: boolean) {
  const [history, setHistory] = useState<MetricsSample[]>([])
  const [status, setStatus] = useState<'idle' | 'connecting' | 'live' | 'error'>('idle')
  const [nowMs, setNowMs] = useState(() => Date.now())
  const [attempt, setAttempt] = useState(0)
  const subRef = useRef<MetricsSubscription | null>(null)

  const retry = useCallback(() => setAttempt((n) => n + 1), [])

  useEffect(() => {
    if (!enabled || !isTauri()) {
      setStatus('idle')
      return
    }
    let cancelled = false
    setStatus('connecting')

    void subscribeMetrics((sample) => {
      if (cancelled) return
      setNowMs(Date.now())
      setHistory((prev) => [...prev, sample].slice(-MAX_HISTORY))
    })
      .then((sub) => {
        if (cancelled) {
          void sub.unsubscribe()
          return
        }
        subRef.current = sub
        setNowMs(Date.now())
        setHistory(sub.snapshot.history.slice(-MAX_HISTORY))
        setStatus('live')
      })
      .catch(() => {
        if (!cancelled) setStatus('error')
      })

    return () => {
      cancelled = true
      const current = subRef.current
      subRef.current = null
      if (current) void current.unsubscribe()
    }
  }, [enabled, attempt])

  useEffect(() => {
    if (status !== 'live') return
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [status])

  const latest = history.at(-1) ?? null
  return { history, latest, status, nowMs, retry }
}

export type MetricsState = ReturnType<typeof useMetrics>

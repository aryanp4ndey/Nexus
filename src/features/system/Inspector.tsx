import { Activity, Cpu, HardDrive, Layers, MonitorCheck, Network, RefreshCw, X } from 'lucide-react'
import type { Session } from '../../app/useSession'
import type { FieldStatus, GpuMetrics, MetricsSample } from '../../shared/ipc/bindings'
import type { MetricsState } from './useMetrics'

function formatBytes(bytes: number): string {
  const gib = 1024 ** 3
  const mib = 1024 ** 2
  if (bytes >= gib) return `${(bytes / gib).toFixed(1)} GiB`
  if (bytes >= mib) return `${(bytes / mib).toFixed(0)} MiB`
  return `${(bytes / 1024).toFixed(0)} KiB`
}

function formatRate(bytesPerSec: number): string {
  const mib = 1024 ** 2
  if (bytesPerSec >= mib) return `${(bytesPerSec / mib).toFixed(1)} MiB/s`
  if (bytesPerSec >= 1024) return `${(bytesPerSec / 1024).toFixed(1)} KiB/s`
  return `${bytesPerSec} B/s`
}

function formatAge(sampledAtUtc: string, nowMs: number): { label: string; isStale: boolean } {
  const parsed = Date.parse(sampledAtUtc)
  if (Number.isNaN(parsed)) return { label: 'Unknown age', isStale: false }
  const ageSec = Math.max(0, Math.floor((nowMs - parsed) / 1000))
  return {
    label: ageSec <= 1 ? 'Just now' : `${ageSec}s ago`,
    isStale: ageSec > 3,
  }
}

function statusLabel(status: FieldStatus, staleOverride: boolean): string | null {
  if (status === 'warming_up') return 'Warming up'
  if (status === 'stale' || (status === 'ok' && staleOverride)) return 'Stale'
  if (status === 'unavailable') return 'Unavailable'
  return null
}

function Sparkline({ values, label }: { values: (number | null)[]; label: string }) {
  const points = values
    .map((v, i) => {
      if (v === null) return null
      const x = values.length > 1 ? (i / (values.length - 1)) * 100 : 100
      const y = 24 - (Math.max(0, Math.min(100, v)) / 100) * 20
      return `${x.toFixed(1)},${y.toFixed(1)}`
    })
    .filter((p): p is string => p !== null)

  return (
    <svg
      className="sparkline"
      viewBox="0 0 100 26"
      preserveAspectRatio="none"
      role="img"
      aria-label={label}
    >
      {points.length >= 2 && (
        <polyline
          fill="none"
          stroke="currentColor"
          strokeWidth="1.6"
          strokeLinecap="round"
          strokeLinejoin="round"
          points={points.join(' ')}
        />
      )}
    </svg>
  )
}

function gpuFallbackText(gpu: GpuMetrics): string {
  switch (gpu.support) {
    case 'unsupported_hardware':
      return 'NVIDIA NVML only (AMD/Intel not monitored)'
    case 'driver_unavailable':
      return 'NVIDIA driver / NVML unavailable'
    case 'temporarily_unavailable':
      return 'Temporarily unavailable'
    case 'available':
      return 'Unavailable'
  }
}

function LiveMetrics({
  metrics,
  history,
  latest,
  nowMs,
  onRetry,
}: {
  metrics: MetricsState['status']
  history: MetricsSample[]
  latest: MetricsSample | null
  nowMs: number
  onRetry: () => void
}) {
  if (metrics === 'error') {
    return (
      <section>
        <h3>
          <Activity />
          Live metrics
        </h3>
        <p className="mt-3">
          Could not subscribe to system metrics.{' '}
          <button className="underline" onClick={onRetry}>
            Retry
          </button>
        </p>
      </section>
    )
  }

  if (!latest) {
    return (
      <section>
        <h3>
          <Activity />
          Live metrics
        </h3>
        <p className="mt-3">Warming up system counters…</p>
      </section>
    )
  }

  const age = formatAge(latest.sampledAtUtc, nowMs)
  const cpuBadge = statusLabel(latest.cpu.status, age.isStale)
  const memBadge = statusLabel(latest.memory.status, age.isStale)
  const netBadge = statusLabel(latest.network.status, age.isStale)
  const gpuBadge = statusLabel(latest.gpu.status, age.isStale)

  const memPct =
    latest.memory.usedBytes !== null &&
    latest.memory.totalBytes !== null &&
    latest.memory.totalBytes > 0
      ? (latest.memory.usedBytes / latest.memory.totalBytes) * 100
      : null

  return (
    <>
      <section>
        <h3>
          <Activity />
          Live load
          <span className="ml-auto text-[10px] font-normal tracking-normal normal-case text-(--color-muted)">
            {age.isStale ? `Stale · ${age.label}` : age.label}
          </span>
        </h3>
        <dl>
          <dt>CPU</dt>
          <dd>
            {latest.cpu.status === 'ok' && latest.cpu.usagePercent !== null
              ? `${latest.cpu.usagePercent.toFixed(1)}%`
              : (cpuBadge ?? 'Unavailable')}
          </dd>
        </dl>
        <Sparkline
          values={history.map((s) => (s.cpu.status === 'ok' ? s.cpu.usagePercent : null))}
          label="CPU utilization history"
        />
        <dl>
          <dt>Memory</dt>
          <dd>
            {latest.memory.status === 'ok' &&
            latest.memory.usedBytes !== null &&
            latest.memory.totalBytes !== null
              ? `${formatBytes(latest.memory.usedBytes)} / ${formatBytes(latest.memory.totalBytes)}`
              : (memBadge ?? 'Unavailable')}
          </dd>
        </dl>
        <Sparkline
          values={history.map((s) =>
            s.memory.status === 'ok' &&
            s.memory.usedBytes !== null &&
            s.memory.totalBytes !== null &&
            s.memory.totalBytes > 0
              ? (s.memory.usedBytes / s.memory.totalBytes) * 100
              : null,
          )}
          label={`Memory utilization history${memPct !== null ? `: ${memPct.toFixed(0)}%` : ''}`}
        />
      </section>

      <section>
        <h3>
          <MonitorCheck />
          GPU
        </h3>
        <dl>
          <dt>Status</dt>
          <dd>
            {latest.gpu.status === 'ok' && latest.gpu.utilizationPercent !== null
              ? `${latest.gpu.utilizationPercent}%`
              : latest.gpu.support === 'available'
                ? (gpuBadge ?? 'Unavailable')
                : gpuFallbackText(latest.gpu)}
          </dd>
          {latest.gpu.name && (
            <>
              <dt>Device</dt>
              <dd>{latest.gpu.name}</dd>
            </>
          )}
          {latest.gpu.status === 'ok' &&
            latest.gpu.vramUsedBytes !== null &&
            latest.gpu.vramTotalBytes !== null && (
              <>
                <dt>VRAM</dt>
                <dd>
                  {formatBytes(latest.gpu.vramUsedBytes)} / {formatBytes(latest.gpu.vramTotalBytes)}
                </dd>
              </>
            )}
        </dl>
      </section>

      <section>
        <h3>
          <Network />
          Network
        </h3>
        <dl>
          <dt>Adapter</dt>
          <dd>{latest.network.adapter ?? 'None'}</dd>
          <dt>Down / Up</dt>
          <dd>
            {latest.network.status === 'ok' &&
            latest.network.rxBytesPerSec !== null &&
            latest.network.txBytesPerSec !== null
              ? `${formatRate(latest.network.rxBytesPerSec)} / ${formatRate(latest.network.txBytesPerSec)}`
              : (netBadge ?? 'Unavailable')}
          </dd>
        </dl>
      </section>

      <section>
        <h3>
          <HardDrive />
          Storage
        </h3>
        <dl>
          {latest.storage.volumes.length > 0 ? (
            latest.storage.volumes.map((v) => (
              <div className="contents" key={v.name}>
                <dt>{v.name}</dt>
                <dd>
                  {formatBytes(v.availableBytes)} free / {formatBytes(v.totalBytes)}
                </dd>
              </div>
            ))
          ) : (
            <>
              <dt>Volumes</dt>
              <dd>{statusLabel(latest.storage.status, false) ?? 'Unavailable'}</dd>
            </>
          )}
        </dl>
      </section>
    </>
  )
}

export function Inspector({
  session,
  metrics,
  dismiss,
}: {
  session: Session
  metrics: MetricsState
  dismiss: (() => void) | null
}) {
  const { host, loading, refresh } = session
  return (
    <aside id="inspector" aria-label="System inspector">
      <header className="bar">
        <h2>System inspector</h2>
        <button
          aria-label="Refresh status"
          title="Refresh status"
          disabled={loading}
          onClick={() => void refresh()}
          className="icon ml-auto"
        >
          <RefreshCw size={15} className={loading ? 'spin' : ''} />
        </button>
        {dismiss && (
          <button className="icon" aria-label="Close inspector" onClick={dismiss}>
            <X size={16} />
          </button>
        )}
      </header>
      {host ? (
        <div className="details">
          <LiveMetrics
            metrics={metrics.status}
            history={metrics.history}
            latest={metrics.latest}
            nowMs={metrics.nowMs}
            onRetry={metrics.retry}
          />
          <section>
            <h3>
              <Cpu />
              Host
            </h3>
            <dl>
              <dt>Platform</dt>
              <dd>{host.platform === 'windows' ? 'Windows' : host.platform}</dd>
              <dt>Architecture</dt>
              <dd>{host.architecture}</dd>
              <dt>Available threads</dt>
              <dd>{host.parallelism ?? 'Unknown'}</dd>
            </dl>
          </section>
          <section>
            <h3>
              <Layers />
              Runtime
            </h3>
            <dl>
              <dt>Version</dt>
              <dd>v{host.version}</dd>
              <dt>Build</dt>
              <dd>{host.debug ? 'Debug' : 'Release'}</dd>
              <dt>Process ID</dt>
              <dd>{host.processId}</dd>
              <dt>IPC protocol</dt>
              <dd>v{host.protocol}</dd>
            </dl>
          </section>
        </div>
      ) : (
        <p className="p-5">
          {loading
            ? 'Reading host status…'
            : 'Open the desktop app to inspect your system. Use Refresh to retry.'}
        </p>
      )}
    </aside>
  )
}

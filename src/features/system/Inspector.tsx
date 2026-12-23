import { Cpu, Layers, RefreshCw, CircleHelp, X } from 'lucide-react'
import type { Session } from '../../app/useSession'

export function Inspector({
  session,
  dismiss,
}: {
  session: Session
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
          <p className="flex items-start gap-2">
            <CircleHelp size={15} className="shrink-0 mt-0.5" />
            Live resource monitoring is unavailable in this build.
          </p>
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

import { useState } from 'react'
import { Database, ListChecks, ShieldCheck, SlidersHorizontal } from 'lucide-react'
import type { Session } from '../../app/useSession'
import { ShortcutEditor } from './ShortcutEditor'
import { createBackup } from '../../shared/ipc/storage'
import type { AuditEventRecord, ShortcutStatus, StorageStatus } from '../../shared/ipc/bindings'

export function Activity({
  events,
  audit = [],
}: Pick<Session, 'events'> & { audit?: AuditEventRecord[] }) {
  return (
    <section className="page">
      <h1>Session activity</h1>
      <p>Up to 50 recent desktop checks. Cleared when NEXUS closes.</p>
      <ol>
        {events.map(({ message, time }, i) => (
          <li className="row" key={events.length - i}>
            <ListChecks size={16} />
            {message}
            <time className="ml-auto" dateTime={time.toISOString()}>
              {time.toLocaleTimeString()}
            </time>
          </li>
        ))}
      </ol>
      <h3>
        <Database />
        Persisted audit trail
      </h3>
      {audit.length > 0 ? (
        <ol>
          {audit.map((ev) => (
            <li className="row" key={ev.id}>
              <ShieldCheck size={16} />
              <span>
                {ev.action} · {ev.stage} ({ev.resultCode})
              </span>
              <time className="ml-auto" dateTime={ev.createdAtUtc}>
                {new Date(ev.createdAtUtc).toLocaleTimeString()}
              </time>
            </li>
          ))}
        </ol>
      ) : (
        <p>No persisted audit events recorded yet.</p>
      )}
    </section>
  )
}

export function Settings({
  session,
  reduced,
  toggle,
  prefStatus = 'idle',
  storage = null,
  onReloadStorage,
  shortcut,
  update,
}: {
  session: Session
  reduced: boolean
  toggle: () => void
  prefStatus?: 'idle' | 'saved' | 'error'
  storage?: StorageStatus | null
  onReloadStorage?: () => void
  shortcut: ShortcutStatus | undefined
  update: (status: ShortcutStatus) => void
}) {
  const { diagnostic, verify, host } = session
  const [backupMessage, setBackupMessage] = useState('')
  const [backingUp, setBackingUp] = useState(false)

  async function runBackup() {
    setBackingUp(true)
    setBackupMessage('')
    try {
      const summary = await createBackup()
      setBackupMessage(`Backup created: ${summary.name}`)
    } catch {
      setBackupMessage('Backup failed. Check local storage permissions and disk space.')
    } finally {
      setBackingUp(false)
    }
  }

  return (
    <section className="page">
      <h1>Settings</h1>
      {shortcut && <ShortcutEditor status={shortcut} update={update} />}
      <h3>
        <SlidersHorizontal />
        Appearance
      </h3>
      <div className="row">
        <span>Always reduce motion</span>
        <button
          className="switch ml-auto"
          aria-label="Always reduce motion"
          role="switch"
          aria-checked={reduced}
          onClick={toggle}
        >
          <span />
        </button>
      </div>
      <p role="status">
        {prefStatus === 'error'
          ? 'Could not save preference to local database. Retry or check storage.'
          : prefStatus === 'saved'
            ? 'Saved locally. When off, NEXUS follows Windows motion preferences.'
            : storage?.health === 'healthy'
              ? 'Stored locally in SQLite. When off, NEXUS follows Windows motion preferences.'
              : 'This session only. When off, NEXUS follows Windows motion preferences.'}
      </p>
      <h3>
        <Database />
        Local storage
      </h3>
      <div className="row">
        <span>
          {storage
            ? storage.health === 'healthy'
              ? `SQLite healthy (schema v${storage.schemaVersion})`
              : `Storage ${storage.health.replace('_', ' ')}`
            : 'Checking local storage…'}
        </span>
        {storage?.health === 'healthy' ? (
          <button
            className="secondary ml-auto"
            disabled={backingUp}
            onClick={() => void runBackup()}
          >
            {backingUp ? 'Backing up…' : 'Create backup'}
          </button>
        ) : (
          onReloadStorage && (
            <button className="secondary ml-auto" onClick={onReloadStorage}>
              Retry
            </button>
          )
        )}
      </div>
      <p role="status">
        {backupMessage ||
          storage?.detail ||
          'Stored unencrypted in your local Windows user profile. Backups use SQLite online backup.'}
      </p>
      <h3>
        <ShieldCheck />
        Permissions
      </h3>
      <div className="row">
        <span>Window access check</span>
        <button
          className="secondary ml-auto"
          disabled={!host || diagnostic === 'checking'}
          onClick={() => void verify()}
        >
          Run check
        </button>
      </div>
      <p role="status">
        {
          {
            idle: 'Tests whether the desktop blocks a restricted window title read.',
            checking: 'Checking window permissions…',
            blocked: 'Passed. Window title access was denied.',
            failed: 'Could not confirm that window title access is blocked.',
          }[diagnostic]
        }
      </p>
    </section>
  )
}

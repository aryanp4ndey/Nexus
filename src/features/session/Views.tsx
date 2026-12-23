import { useEffect, useState } from 'react'
import { AppWindow, Database, ListChecks, ShieldCheck, SlidersHorizontal } from 'lucide-react'
import { isTauri } from '@tauri-apps/api/core'
import type { Session } from '../../app/useSession'
import { ShortcutEditor } from './ShortcutEditor'
import { createBackup } from '../../shared/ipc/storage'
import { listApps, setAppPolicy } from '../../shared/ipc/actions'
import type {
  AppEntry,
  AppPolicyValue,
  AuditEventRecord,
  ShortcutStatus,
  StorageStatus,
} from '../../shared/ipc/bindings'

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
  const [apps, setApps] = useState<AppEntry[]>([])
  const [policyMsg, setPolicyMsg] = useState('')

  useEffect(() => {
    if (!isTauri() || storage?.health !== 'healthy') return
    void listApps()
      .then(setApps)
      .catch(() => {})
  }, [storage?.health])

  async function changePolicy(entry: AppEntry, policy: AppPolicyValue) {
    setPolicyMsg('')
    try {
      const updated = await setAppPolicy(entry.id, policy)
      setApps(updated)
      setPolicyMsg(`${entry.name} set to ${policy === 'ask' ? 'Ask every time' : 'Disabled'}.`)
      onReloadStorage?.()
    } catch {
      setPolicyMsg(`Could not update ${entry.name} policy.`)
    }
  }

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
        <AppWindow />
        Application policies
      </h3>
      {apps.length > 0 ? (
        <>
          {apps.map((app) => (
            <div className="row" key={app.id}>
              <span>
                {app.name}
                {!app.available && ' (Unavailable)'}
              </span>
              <select
                className="ml-auto"
                aria-label={`${app.name} policy`}
                value={app.policy}
                onChange={(e) => void changePolicy(app, e.target.value as AppPolicyValue)}
              >
                <option value="ask">Ask every time</option>
                <option value="disabled">Disabled</option>
              </select>
            </div>
          ))}
          {policyMsg && <p role="status">{policyMsg}</p>}
        </>
      ) : (
        <p>Application catalog unavailable while storage is offline.</p>
      )}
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

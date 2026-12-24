import { useEffect, useState } from 'react'
import { AppWindow, Database, ListChecks, Mic, ShieldCheck, SlidersHorizontal } from 'lucide-react'
import { isTauri } from '@tauri-apps/api/core'
import type { Session } from '../../app/useSession'
import { ShortcutEditor } from './ShortcutEditor'
import { createBackup } from '../../shared/ipc/storage'
import { listApps, setAppPolicy } from '../../shared/ipc/actions'
import {
  getVoiceStatus,
  listAudioDevices,
  listVoices,
  playVoiceTest,
  setSpeechSettings,
  setVoiceDevices,
  stopVoice,
  testTtsVoice,
} from '../../shared/ipc/voice'
import type {
  AppEntry,
  AppPolicyValue,
  AuditEventRecord,
  ShortcutStatus,
  StorageStatus,
  VoiceDeviceList,
  VoiceInfo,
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
  const [audioDevices, setAudioDevices] = useState<VoiceDeviceList | null>(null)
  const [audioMsg, setAudioMsg] = useState('')
  const [voices, setVoices] = useState<VoiceInfo[]>([])
  const [ttsEnabled, setTtsEnabled] = useState(false)
  const [voiceId, setVoiceId] = useState('bm_george')
  const [speechRate, setSpeechRate] = useState(1.0)
  const [volume, setVolume] = useState(0.9)
  const [ttsMsg, setTtsMsg] = useState('')

  useEffect(() => {
    if (!isTauri() || storage?.health !== 'healthy') return
    void listAudioDevices()
      .then((res) => {
        if (res && Array.isArray(res.inputs) && Array.isArray(res.outputs)) {
          setAudioDevices(res)
        }
      })
      .catch(() => {})
    void listVoices()
      .then((v) => {
        if (Array.isArray(v)) setVoices(v)
      })
      .catch(() => {})
    void getVoiceStatus()
      .then((st) => {
        if (st && typeof st.ttsEnabled === 'boolean') {
          setTtsEnabled(st.ttsEnabled)
          setVoiceId(st.voiceId)
          setSpeechRate(st.speechRate)
          setVolume(st.volume)
        }
      })
      .catch(() => {})
  }, [storage?.health])

  async function applySpeech(
    nextEnabled: boolean,
    nextVoice: string,
    nextRate: number,
    nextVol: number,
  ) {
    setTtsEnabled(nextEnabled)
    setVoiceId(nextVoice)
    setSpeechRate(nextRate)
    setVolume(nextVol)
    setTtsMsg('')
    try {
      await setSpeechSettings(nextEnabled, nextVoice, nextRate, nextVol)
      setTtsMsg(nextEnabled ? 'Voice output enabled.' : 'Voice output disabled.')
    } catch {
      setTtsMsg('Could not update voice output settings.')
    }
  }

  async function selectAudio(inputId: string | null, outputId: string | null) {
    setAudioMsg('')
    try {
      const st = await setVoiceDevices(inputId, outputId)
      setAudioDevices((prev) =>
        prev
          ? {
              ...prev,
              selectedInputId: st.selectedInputId,
              selectedOutputId: st.selectedOutputId,
            }
          : prev,
      )
      setAudioMsg('Audio device preference updated for this session.')
    } catch {
      setAudioMsg('Could not update audio device while recording is active.')
    }
  }

  async function testOutput() {
    setAudioMsg('')
    try {
      await playVoiceTest()
      setAudioMsg('Played verification chime on selected output.')
    } catch {
      setAudioMsg('Output device unavailable.')
    }
  }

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
        <Mic />
        Audio devices
      </h3>
      {audioDevices ? (
        <>
          <div className="row">
            <span>Microphone input</span>
            <select
              className="ml-auto"
              aria-label="Microphone input"
              value={audioDevices.selectedInputId ?? ''}
              onChange={(e) =>
                void selectAudio(e.target.value || null, audioDevices.selectedOutputId)
              }
            >
              <option value="">System default</option>
              {audioDevices.inputs.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                  {d.isDefault ? ' (Default)' : ''}
                </option>
              ))}
            </select>
          </div>
          <div className="row">
            <span>Speaker output</span>
            <select
              className="ml-auto"
              aria-label="Speaker output"
              value={audioDevices.selectedOutputId ?? ''}
              onChange={(e) =>
                void selectAudio(audioDevices.selectedInputId, e.target.value || null)
              }
            >
              <option value="">System default</option>
              {audioDevices.outputs.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                  {d.isDefault ? ' (Default)' : ''}
                </option>
              ))}
            </select>
            <button className="secondary" onClick={() => void testOutput()}>
              Test output
            </button>
          </div>
          <p role="status">
            {audioMsg ||
              'Microphone capture opens only during active Push-to-Talk and releases immediately when stopped.'}
          </p>
          <div className="row">
            <span>Speak assistant responses</span>
            <button
              className="switch ml-auto"
              aria-label="Speak assistant responses"
              role="switch"
              aria-checked={ttsEnabled}
              onClick={() => void applySpeech(!ttsEnabled, voiceId, speechRate, volume)}
            >
              <span />
            </button>
          </div>
          {voices.length > 0 && (
            <>
              <div className="row">
                <span>Voice identity</span>
                <select
                  className="ml-auto"
                  aria-label="Voice identity"
                  value={voiceId}
                  onChange={(e) => void applySpeech(ttsEnabled, e.target.value, speechRate, volume)}
                >
                  {voices.map((v) => (
                    <option key={v.id} value={v.id} disabled={!v.available}>
                      {v.name}
                      {!v.available ? ' (Missing)' : ''}
                    </option>
                  ))}
                </select>
              </div>
              <div className="row">
                <span>Speech rate ({speechRate.toFixed(2)}×)</span>
                <input
                  className="ml-auto"
                  type="range"
                  aria-label="Speech rate"
                  min={0.7}
                  max={1.5}
                  step={0.05}
                  value={speechRate}
                  onChange={(e) =>
                    void applySpeech(ttsEnabled, voiceId, Number(e.target.value), volume)
                  }
                />
              </div>
              <div className="row">
                <span>Voice volume ({Math.round(volume * 100)}%)</span>
                <input
                  className="ml-auto"
                  type="range"
                  aria-label="Voice volume"
                  min={0}
                  max={1}
                  step={0.05}
                  value={volume}
                  onChange={(e) =>
                    void applySpeech(ttsEnabled, voiceId, speechRate, Number(e.target.value))
                  }
                />
              </div>
              <div className="row">
                <button
                  className="secondary"
                  onClick={() =>
                    void testTtsVoice()
                      .then(() => setTtsMsg('Playing sample voice output.'))
                      .catch(() => setTtsMsg('Voice synthesis unavailable.'))
                  }
                >
                  Test voice
                </button>
                <button
                  className="secondary ml-auto"
                  onClick={() =>
                    void stopVoice()
                      .then(() => setTtsMsg('Stopped voice playback.'))
                      .catch(() => {})
                  }
                >
                  Stop speaking
                </button>
              </div>
            </>
          )}
          {ttsMsg && <p role="status">{ttsMsg}</p>}
        </>
      ) : (
        <p>Audio devices available in desktop runtime.</p>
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

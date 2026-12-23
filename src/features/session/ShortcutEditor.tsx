import { Keyboard } from 'lucide-react'
import { useState } from 'react'
import { setShortcut } from '../../shared/ipc/desktop'
import type { ShortcutStatus, DesktopError } from '../../shared/ipc/bindings'

const modifiers = ['Ctrl+Alt', 'Ctrl+Shift', 'Alt+Shift']
const keys = ['Space', ...'ABCDEFGHIJKLMNOPQRSTUVWXYZ']
const errors: Partial<Record<DesktopError, string>> = {
  in_use: 'Another app owns that shortcut. Choose a different one or release it and retry.',
  registration_failed: 'Windows could not register that shortcut. Try a different combination.',
  busy: 'A change is already in progress. Retry shortly.',
  invalid_shortcut: 'Choose a supported shortcut.',
  not_saved: 'Active for this session only. Could not save the preference.',
}

export function ShortcutEditor({
  status,
  update,
}: {
  status: ShortcutStatus
  update: (s: ShortcutStatus) => void
}) {
  const [key, setKey] = useState(status.chord.split('+').at(-1))
  const [combo, setCombo] = useState(status.chord.slice(0, status.chord.lastIndexOf('+')))
  const [message, setMessage] = useState(status.issue ? errors[status.issue] : '')
  const [busy, setBusy] = useState(false)
  async function apply() {
    setBusy(true)
    try {
      const result = await setShortcut(combo + '+' + key)
      update(result)
      setMessage(result.issue ? errors[result.issue] : 'Shortcut saved.')
    } catch (e) {
      setMessage(errors[String(e) as DesktopError] ?? 'Shortcut update failed. Please retry.')
    } finally {
      setBusy(false)
    }
  }
  return (
    <>
      <h3>
        <Keyboard />
        Command palette
      </h3>
      <div className="row flex-wrap">
        <select
          id="modifiers"
          aria-label="Shortcut modifiers"
          value={combo}
          disabled={busy}
          onChange={(e) => {
            setCombo(e.target.value)
            setMessage('')
          }}
        >
          {modifiers.map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
        <select
          aria-label="Shortcut key"
          value={key}
          disabled={busy}
          onChange={(e) => {
            setKey(e.target.value)
            setMessage('')
          }}
        >
          {keys.map((k) => (
            <option key={k}>{k}</option>
          ))}
        </select>
        <button className="secondary ml-auto" disabled={busy} onClick={() => void apply()}>
          {busy
            ? 'Applying…'
            : !status.active && status.chord === combo + '+' + key
              ? 'Retry'
              : 'Apply'}
        </button>
      </div>
      <p role="status">
        {status.active ? 'Active · ' + status.chord : 'No active shortcut.'}{' '}
        <span className="ml-1">{message || 'Changes are saved on this PC.'}</span>
      </p>
    </>
  )
}

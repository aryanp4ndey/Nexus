import { Activity, Copy, RefreshCw, Send, Square, X } from 'lucide-react'
import type { KeepAliveOption, OllamaStatus, SnapshotPreview } from '../../shared/ipc/bindings'
import { RECOMMENDED_MODEL } from './useChat'

const KEEP_ALIVE_LABELS: Record<KeepAliveOption, string> = {
  unload: 'Unload after reply',
  one_minute: 'Keep 1 min',
  five_minutes: 'Keep 5 min',
  fifteen_minutes: 'Keep 15 min',
}

export function Composer({
  draft,
  onEdit,
  onSend,
  onStop,
  generating,
  storageHealthy,
  ollama,
  loadingModels,
  selectedModel,
  onSelectModel,
  onRefreshModels,
  keepAlive,
  onSelectKeepAlive,
  snapshot,
  onAttachSnapshot,
  onClearSnapshot,
}: {
  draft: string
  onEdit: (v: string) => void
  onSend: () => void
  onStop: () => void
  generating: boolean
  storageHealthy: boolean
  ollama: OllamaStatus | null
  loadingModels: boolean
  selectedModel: string
  onSelectModel: (m: string) => void
  onRefreshModels: () => void
  keepAlive: KeepAliveOption
  onSelectKeepAlive: (k: KeepAliveOption) => void
  snapshot: SnapshotPreview | null
  onAttachSnapshot: () => void
  onClearSnapshot: () => void
}) {
  const models = ollama?.models ?? []
  const savedMissing =
    !!selectedModel && ollama?.available && !models.some((m) => m.name === selectedModel)
  const canSend =
    !!draft.trim() &&
    !generating &&
    storageHealthy &&
    !!ollama?.available &&
    !savedMissing &&
    !!selectedModel

  return (
    <section className="composer-bar">
      {snapshot && (
        <div className="snapshot-preview" role="region" aria-label="Attached system snapshot">
          <div className="snapshot-head">
            <Activity size={13} />
            <span>Attached snapshot ({new Date(snapshot.sampledAtUtc).toLocaleTimeString()})</span>
            {snapshot.hasStaleOrUnavailable && (
              <span className="snapshot-warn">Some metrics unavailable/stale</span>
            )}
            <button
              type="button"
              className="icon ml-auto"
              aria-label="Remove snapshot"
              onClick={onClearSnapshot}
            >
              <X size={13} />
            </button>
          </div>
          <pre className="snapshot-text">{snapshot.summary}</pre>
          <p className="snapshot-note">
            Ephemeral for this turn only. Assistant replies mentioning these values may be saved in
            history.
          </p>
        </div>
      )}
      <div className="composer">
        <textarea
          id="draft"
          maxLength={12000}
          value={draft}
          onChange={(e) => onEdit(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return
            if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault()
              if (canSend) onSend()
            }
          }}
          aria-label="Message NEXUS"
          placeholder="Ask NEXUS in English, हिंदी, or Hinglish… (Shift+Enter for newline)"
          spellCheck={false}
        />
        <div className="composer-controls">
          <select
            aria-label="Local model"
            value={selectedModel}
            disabled={generating || !ollama?.available}
            onChange={(e) => onSelectModel(e.target.value)}
          >
            {savedMissing && <option value={selectedModel}>{selectedModel} (Missing)</option>}
            {models.map((m) => (
              <option key={m.name} value={m.name}>
                {m.name}
                {m.name === RECOMMENDED_MODEL ? ' (Recommended)' : ''}
              </option>
            ))}
            {!models.length && !savedMissing && <option value="">No local models</option>}
          </select>
          <button
            type="button"
            className="icon"
            aria-label="Refresh models"
            title="Refresh local Ollama models"
            disabled={loadingModels}
            onClick={onRefreshModels}
          >
            <RefreshCw size={13} className={loadingModels ? 'spin' : ''} />
          </button>
          <select
            aria-label="Model residency"
            value={keepAlive}
            disabled={generating}
            onChange={(e) => onSelectKeepAlive(e.target.value as KeepAliveOption)}
          >
            {(Object.keys(KEEP_ALIVE_LABELS) as KeepAliveOption[]).map((k) => (
              <option key={k} value={k}>
                {KEEP_ALIVE_LABELS[k]}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="secondary"
            disabled={generating}
            onClick={onAttachSnapshot}
          >
            <Activity size={13} />
            Attach snapshot
          </button>
          <span className="ml-auto tabular-nums text-[11px]">
            {draft.length > 0 && `${draft.length.toLocaleString()} / 12,000`}
          </span>
          <button
            type="button"
            className="icon"
            aria-label="Copy draft"
            title="Copy draft"
            disabled={!draft.trim()}
            onClick={() => void navigator.clipboard?.writeText(draft).catch(() => {})}
          >
            <Copy size={13} />
          </button>
          {generating ? (
            <button type="button" className="copy stop-btn" onClick={onStop}>
              <Square size={13} />
              Stop
            </button>
          ) : (
            <button type="button" className="copy" disabled={!canSend} onClick={onSend}>
              <Send size={13} />
              Send
            </button>
          )}
        </div>
      </div>
    </section>
  )
}

import { useEffect, useRef, useState } from 'react'
import { ArrowDown, Check, Copy, ShieldAlert } from 'lucide-react'
import type { MessageRecord } from '../../shared/ipc/bindings'
import type { ActiveGeneration, UiProposal } from './useChat'
import { MarkdownContent } from './MarkdownContent'

function CopyMessageButton({ text }: { text: string }) {
  const [copied, setCopied] = useState(false)
  async function copy() {
    try {
      await navigator.clipboard.writeText(text)
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1500)
    } catch {
      setCopied(false)
    }
  }
  return (
    <button
      type="button"
      className="msg-copy"
      aria-label="Copy message"
      onClick={() => void copy()}
    >
      {copied ? <Check size={12} /> : <Copy size={12} />}
    </button>
  )
}

function ProposalCard({
  p,
  onApprove,
  onDeny,
}: {
  p: UiProposal
  onApprove?: ((p: UiProposal) => void) | undefined
  onDeny?: ((p: UiProposal) => void) | undefined
}) {
  return (
    <article className="action-card" aria-label={p.actionLabel}>
      <div className="action-card-head">
        <ShieldAlert size={15} />
        <strong>{p.actionLabel}</strong>
        <span className={`msg-badge status-${p.status}`}>{p.status.replace('_', ' ')}</span>
      </div>
      <p className="action-card-desc">
        Requires explicit Windows confirmation before launching {p.appName}.
      </p>
      {p.status === 'pending' && (
        <div className="action-card-controls">
          <button type="button" className="copy" onClick={() => onApprove?.(p)}>
            Review &amp; approve
          </button>
          <button type="button" className="secondary" onClick={() => onDeny?.(p)}>
            Deny
          </button>
        </div>
      )}
    </article>
  )
}

export function MessageList({
  messages,
  proposals = [],
  activeGen,
  isCurrentThreadGenerating,
  onApproveProposal,
  onDenyProposal,
}: {
  messages: MessageRecord[]
  proposals?: UiProposal[]
  activeGen: ActiveGeneration | null
  isCurrentThreadGenerating: boolean
  onApproveProposal?: (p: UiProposal) => void
  onDenyProposal?: (p: UiProposal) => void
}) {
  const containerRef = useRef<HTMLDivElement>(null)
  const [pinned, setPinned] = useState(true)

  useEffect(() => {
    const el = containerRef.current
    if (!el || !pinned) return
    el.scrollTop = el.scrollHeight
  }, [messages.length, activeGen?.text, proposals.length, pinned])

  function handleScroll() {
    const el = containerRef.current
    if (!el) return
    const distance = el.scrollHeight - el.scrollTop - el.clientHeight
    setPinned(distance < 48)
  }

  return (
    <div className="messages-wrap">
      <div
        ref={containerRef}
        className="messages"
        onScroll={handleScroll}
        role="log"
        aria-live="off"
      >
        {activeGen && activeGen.truncatedTurns > 0 && isCurrentThreadGenerating && (
          <div className="notice" role="status">
            Older conversation turns ({activeGen.truncatedTurns}) were omitted to fit the context
            window.
          </div>
        )}
        {messages.map((m) => (
          <div key={m.id} className="msg-turn">
            <article className={`msg msg-${m.role}`}>
              <header className="msg-meta">
                <span className="msg-role">{m.role === 'user' ? 'You' : 'NEXUS'}</span>
                {m.model && <span className="msg-model">{m.model}</span>}
                {m.status !== 'completed' && (
                  <span className={`msg-badge status-${m.status}`}>{m.status}</span>
                )}
                <CopyMessageButton text={m.content} />
              </header>
              {m.role === 'assistant' ? (
                <MarkdownContent text={m.content} />
              ) : (
                <p className="msg-plain">{m.content}</p>
              )}
            </article>
            {proposals
              .filter((p) => p.messageId === m.id)
              .map((p) => (
                <ProposalCard
                  key={p.proposalId}
                  p={p}
                  onApprove={onApproveProposal}
                  onDeny={onDenyProposal}
                />
              ))}
          </div>
        ))}
        {isCurrentThreadGenerating && activeGen && (
          <div className="msg-turn">
            <article className="msg msg-assistant" aria-live="polite">
              <header className="msg-meta">
                <span className="msg-role">NEXUS</span>
                <span className="msg-badge status-streaming">
                  {activeGen.phase === 'waiting' ? 'Waiting for model…' : 'Streaming'}
                </span>
              </header>
              {activeGen.text ? (
                <MarkdownContent text={activeGen.text} />
              ) : (
                <p className="msg-waiting">Loading or preparing local response…</p>
              )}
            </article>
            {proposals
              .filter((p) => p.messageId === activeGen.assistantMessageId || !p.messageId)
              .map((p) => (
                <ProposalCard
                  key={p.proposalId}
                  p={p}
                  onApprove={onApproveProposal}
                  onDeny={onDenyProposal}
                />
              ))}
          </div>
        )}
      </div>
      {!pinned && (
        <button
          type="button"
          className="jump-latest"
          onClick={() => {
            setPinned(true)
            const el = containerRef.current
            if (el) el.scrollTop = el.scrollHeight
          }}
        >
          <ArrowDown size={13} />
          Jump to latest
        </button>
      )}
    </div>
  )
}

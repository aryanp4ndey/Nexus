import { useState } from 'react'
import { Check, Copy, FilePenLine, ShieldCheck } from 'lucide-react'
import { Core } from './Core'

export function Assistant({ text, edit }: { text: string; edit: (value: string) => void }) {
  const [copy, setCopy] = useState<'idle' | 'done' | 'failed'>('idle')
  async function copyDraft() {
    try {
      await navigator.clipboard.writeText(text)
      setCopy('done')
    } catch {
      setCopy('failed')
    }
  }
  return (
    <div className="assistant flex flex-col items-center">
      <Core />
      <h1>What’s on your mind?</h1>
      <p className="subtitle">
        Draft a prompt locally. AI replies are unavailable in this preview.
      </p>
      <section className="composer">
        <textarea
          id="draft"
          maxLength={12000}
          value={text}
          onChange={(event) => {
            edit(event.target.value)
            setCopy('idle')
          }}
          aria-label="Prompt draft"
          placeholder="Write a prompt…"
          spellCheck={false}
        />
        <div className="flex items-center gap-2.5">
          <FilePenLine size={15} />
          Draft only
          <span className="ml-auto tabular-nums">
            {text.length > 0 && text.length.toLocaleString() + ' / 12,000'}
          </span>
          <button className="copy" disabled={!text.trim()} onClick={() => void copyDraft()}>
            {copy === 'done' ? <Check /> : <Copy />}
            {copy === 'done' ? 'Copied' : 'Copy draft'}
          </button>
        </div>
      </section>
      <div role="status" className="privacy flex items-center gap-1.5">
        <ShieldCheck size={14} />
        {copy === 'failed'
          ? 'Copy failed. Select the text and press Ctrl+C.'
          : 'Drafts stay in memory until you quit NEXUS.'}
      </div>
    </div>
  )
}

import { useState } from 'react'
import { Check, MessageSquarePlus, Pencil, Trash2, X } from 'lucide-react'
import type { ThreadSummary } from '../../shared/ipc/bindings'

export function ThreadList({
  threads,
  activeThreadId,
  generatingThreadId,
  onSelect,
  onNew,
  onRename,
  onDelete,
}: {
  threads: ThreadSummary[]
  activeThreadId: string | null
  generatingThreadId: string | null
  onSelect: (id: string) => void
  onNew: () => void
  onRename: (id: string, title: string) => Promise<void>
  onDelete: (id: string) => Promise<void>
}) {
  const [editingId, setEditingId] = useState<string | null>(null)
  const [editTitle, setEditTitle] = useState('')
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null)

  async function submitRename(id: string) {
    const trimmed = editTitle.trim()
    if (!trimmed) return
    await onRename(id, trimmed)
    setEditingId(null)
  }

  return (
    <section className="threads" aria-label="Conversations">
      <div className="threads-header">
        <span className="eyebrow m-0">Threads</span>
        <button
          type="button"
          className="secondary ml-auto"
          aria-label="New conversation"
          onClick={onNew}
        >
          <MessageSquarePlus size={14} />
          New
        </button>
      </div>
      <ul className="thread-items">
        {threads.map((t) => {
          const isGenerating = generatingThreadId === t.id
          const isActive = activeThreadId === t.id
          return (
            <li key={t.id} className={isActive ? 'thread-item active' : 'thread-item'}>
              {editingId === t.id ? (
                <div className="thread-edit">
                  <input
                    aria-label="Rename conversation"
                    value={editTitle}
                    maxLength={200}
                    onChange={(e) => setEditTitle(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') void submitRename(t.id)
                      if (e.key === 'Escape') setEditingId(null)
                    }}
                  />
                  <button
                    type="button"
                    className="icon"
                    aria-label="Save title"
                    onClick={() => void submitRename(t.id)}
                  >
                    <Check size={13} />
                  </button>
                  <button
                    type="button"
                    className="icon"
                    aria-label="Cancel rename"
                    onClick={() => setEditingId(null)}
                  >
                    <X size={13} />
                  </button>
                </div>
              ) : confirmDeleteId === t.id ? (
                <div className="thread-confirm">
                  <span>Delete?</span>
                  <button
                    type="button"
                    className="secondary"
                    onClick={() => {
                      void onDelete(t.id)
                      setConfirmDeleteId(null)
                    }}
                  >
                    Confirm
                  </button>
                  <button
                    type="button"
                    className="icon"
                    aria-label="Cancel delete"
                    onClick={() => setConfirmDeleteId(null)}
                  >
                    <X size={13} />
                  </button>
                </div>
              ) : (
                <>
                  <button
                    type="button"
                    className="thread-select"
                    aria-current={isActive ? 'true' : undefined}
                    onClick={() => onSelect(t.id)}
                  >
                    <span className="truncate">{t.title}</span>
                    {isGenerating && <span className="gen-dot" title="Generating" />}
                  </button>
                  <button
                    type="button"
                    className="icon thread-action"
                    aria-label={`Rename ${t.title}`}
                    onClick={() => {
                      setEditingId(t.id)
                      setEditTitle(t.title)
                      setConfirmDeleteId(null)
                    }}
                  >
                    <Pencil size={12} />
                  </button>
                  <button
                    type="button"
                    className="icon thread-action"
                    disabled={isGenerating}
                    aria-label={`Delete ${t.title}`}
                    title={isGenerating ? 'Stop generation before deleting' : 'Delete conversation'}
                    onClick={() => setConfirmDeleteId(t.id)}
                  >
                    <Trash2 size={12} />
                  </button>
                </>
              )}
            </li>
          )
        })}
      </ul>
    </section>
  )
}

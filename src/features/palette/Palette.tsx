import { useEffect, useRef, useState } from 'react'
import { ArrowDown, ArrowUp, CornerDownLeft, Search, SearchX } from 'lucide-react'
import { sendAction } from '../../shared/ipc/desktop'
import type { PaletteAction } from '../../shared/ipc/bindings'
import { search } from './registry'
import './palette.css'

export function Palette() {
  const input = useRef<HTMLInputElement>(null)
  const [query, setQuery] = useState('')
  const [index, select] = useState(0)
  const [error, setError] = useState(false)
  const pending = useRef(false)
  const matches = search(query)
  const count = matches.filter((m) => m.command.available).length
  const current = matches[index]?.command
  const activeId = current?.available ? 'choice-' + current.id : undefined

  useEffect(() => {
    const reset = () => {
      select(0)
      setQuery('')
      setError(false)
      pending.current = false
      const list = document.getElementById('results')
      if (list) list.scrollTop = 0
    }
    const focus = () => {
      reset()
      input.current?.focus()
    }
    focus()
    window.addEventListener('focus', focus)
    window.addEventListener('blur', reset)
    return () => {
      window.removeEventListener('focus', focus)
      window.removeEventListener('blur', reset)
    }
  }, [])
  useEffect(() => {
    if (activeId) document.getElementById(activeId)?.scrollIntoView?.({ block: 'nearest' })
  }, [activeId, query])

  async function choose(action: PaletteAction) {
    if (pending.current) return
    pending.current = true
    try {
      await sendAction(action)
    } catch {
      setError(true)
    } finally {
      pending.current = false
    }
  }
  return (
    <div
      className="palette"
      onMouseDown={(event) => {
        // Clicking headings or empty space must not strand keyboard focus on the document.
        if (event.target !== input.current) event.preventDefault()
      }}
      onKeyDown={(e) => {
        if (e.nativeEvent.isComposing) return
        if (e.key === 'Escape') {
          e.preventDefault()
          void choose('dismiss')
          return
        }
        if (e.target !== input.current) return
        if (!count) return
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault()
          select((old) => (old + (e.key === 'ArrowUp' ? -1 : 1) + count) % count)
        } else if (e.key === 'Enter' && !e.repeat && current?.available) {
          e.preventDefault()
          void choose(current.id)
        }
      }}
    >
      <div className="query">
        <Search size={21} />
        <input
          ref={input}
          role="combobox"
          autoComplete="off"
          autoCapitalize="off"
          spellCheck={false}
          aria-label="Search NEXUS commands"
          aria-autocomplete="list"
          aria-controls="results"
          aria-expanded="true"
          aria-activedescendant={activeId}
          maxLength={100}
          value={query}
          placeholder="Search commands…"
          onChange={(e) => {
            setQuery(e.target.value)
            select(0)
            setError(false)
          }}
        />
        <button onClick={() => void choose('dismiss')} aria-label="Dismiss palette">
          <kbd>Esc</kbd>
        </button>
      </div>
      <div className="list-label">
        <span>{query.trim() ? 'Results' : 'Commands'}</span>
        <span aria-live="polite">{count} available</span>
      </div>
      <div role="listbox" aria-label="Commands" id="results">
        {matches.map(({ command, indices }, i) => {
          const Icon = command.icon
          return (
            <div
              role="option"
              aria-selected={command.available && index === i}
              aria-disabled={!command.available}
              aria-label={command.title}
              key={command.id}
              id={'choice-' + command.id}
              onClick={() => {
                if (command.available) void choose(command.id)
              }}
            >
              <Icon size={17} />
              <span className="command-title">
                {Array.from(command.title, (c, j) =>
                  indices.includes(j) ? <mark key={j}>{c}</mark> : c,
                )}
              </span>
              <span className="command-category">
                {command.available ? command.category : 'Unavailable'}
              </span>
            </div>
          )
        })}
        {!matches.length && (
          <div className="empty" role="status">
            <SearchX size={27} />
            <strong>No matching commands</strong>
            <span>Try “settings” or “activity”.</span>
          </div>
        )}
      </div>
      <div className="command-hints">
        <img width="19" src="/nexus.svg" alt="NEXUS" draggable="false" />
        {error ? (
          <span role="status">Command failed. Try again.</span>
        ) : !count ? (
          <span className="ml-auto">Esc to dismiss</span>
        ) : (
          <>
            <span className="ml-auto">Navigate</span>
            <kbd>
              <ArrowUp />
            </kbd>
            <kbd>
              <ArrowDown />
            </kbd>
            <span className="ml-3">Run</span>
            <kbd>
              <CornerDownLeft />
            </kbd>
          </>
        )}
      </div>
    </div>
  )
}

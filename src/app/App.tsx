import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { motion, MotionConfig } from 'motion/react'
import {
  Activity as Wave,
  PanelLeft,
  PanelRight,
  Settings2,
  Orbit,
  ShieldCheck,
  X,
  Search,
} from 'lucide-react'
import { TitleBar } from './TitleBar'
import { useSession } from './useSession'
import { Inspector } from '../features/system/Inspector'
import { useMetrics } from '../features/system/useMetrics'
import { Settings, Activity } from '../features/session/Views'
import { ChatWorkspace } from '../features/chat/ChatWorkspace'
import { useChat } from '../features/chat/useChat'
import { desktopWindow } from '../shared/ipc/window'
import { connectWorkspace, openPalette } from '../shared/ipc/desktop'
import { getPreferences, getStorageStatus, listAudit, setPreference } from '../shared/ipc/storage'
import type {
  AuditEventRecord,
  DesktopStatus,
  PaletteAction,
  StorageStatus,
} from '../shared/ipc/bindings'

const pages = { Assistant: Orbit, Activity: Wave, Settings: Settings2 }
type Page = keyof typeof pages
const compact = window.matchMedia('(max-width: 960px)')
function observe(listener: () => void) {
  compact.addEventListener('change', listener)
  return () => compact.removeEventListener('change', listener)
}
export function App() {
  const small = useSyncExternalStore(observe, () => compact.matches)
  const [nav, setNav] = useState(true)
  const [inspector, setInspector] = useState(true)
  const [overlay, setOverlay] = useState<'nav' | 'system' | null>(null)
  const [page, setPage] = useState<Page>('Assistant')
  const [reduced, setReduced] = useState(false)
  const [storage, setStorage] = useState<StorageStatus | null>(null)
  const [savedModel, setSavedModel] = useState<string | null>(null)
  const [prefStatus, setPrefStatus] = useState<'idle' | 'saved' | 'error'>('idle')
  const [auditEvents, setAuditEvents] = useState<AuditEventRecord[]>([])
  const trigger = useRef<HTMLButtonElement | null>(null)
  useEffect(() => {
    if (!small && overlay) setOverlay(null)
    if (overlay && small) {
      document
        .querySelector<HTMLButtonElement>(
          overlay === 'nav' ? '#nav button' : '#inspector button:enabled',
        )
        ?.focus()
    } else {
      trigger.current?.focus()
      trigger.current = null
    }
  }, [small, overlay])
  const [error, setError] = useState(false)
  const onError = useCallback(() => setError(true), [])
  const session = useSession()
  const { refresh } = session
  const mainReady = !!session.host && desktopWindow?.label === 'main'
  const metrics = useMetrics(mainReady)
  const loadStorage = useCallback(() => {
    if (desktopWindow?.label !== 'main') return
    void getStorageStatus()
      .then((s) => {
        setStorage(s)
        if (s.health === 'healthy') {
          void getPreferences()
            .then((prefs) => {
              setReduced(prefs.reducedMotion)
              setSavedModel(prefs.selectedModel)
            })
            .catch(() => {})
          void listAudit(50, 0)
            .then((p) => setAuditEvents(p.events))
            .catch(() => {})
        }
      })
      .catch(() => {
        setStorage({
          health: 'degraded',
          schemaVersion: 0,
          detail: 'Could not reach local database.',
        })
      })
  }, [])
  const chat = useChat({
    hostReady: mainReady,
    storageHealth: storage?.health ?? null,
    savedModel,
    onAuditChanged: loadStorage,
  })
  const [desktop, setDesktop] = useState<DesktopStatus>()
  const dispatch = useRef<(action: PaletteAction) => void>(() => {})
  useEffect(() => {
    dispatch.current = (action) => {
      if (action !== 'navigation') setOverlay(null)
      switch (action) {
        case 'activity':
          setPage('Activity')
          break
        case 'settings':
          setPage('Settings')
          break
        case 'assistant':
        case 'shortcut':
          setPage(action === 'assistant' ? 'Assistant' : 'Settings')
          requestAnimationFrame(() =>
            document.getElementById(action === 'assistant' ? 'draft' : 'modifiers')?.focus(),
          )
          break
        case 'navigation':
          if (small) setOverlay((old) => (old === 'nav' ? null : 'nav'))
          else setNav((old) => !old)
          break
        case 'refresh':
        case 'inspector':
        case 'monitor':
          if (small) setOverlay('system')
          else setInspector(true)
          if (action === 'refresh') void refresh()
          break
      }
    }
  }, [small, refresh])
  useEffect(() => {
    if (desktopWindow?.label !== 'main') return
    void connectWorkspace((action) => dispatch.current(action))
      .then(setDesktop)
      .catch(onError)
    loadStorage()
  }, [onError, loadStorage])
  async function toggleReduced() {
    const next = !reduced
    setReduced(next)
    if (storage?.health === 'healthy') {
      try {
        const updated = await setPreference('reduced_motion', JSON.stringify(next))
        setReduced(updated.reducedMotion)
        setPrefStatus('saved')
      } catch {
        setPrefStatus('error')
      }
    } else {
      setPrefStatus('idle')
    }
  }
  const showNav = small ? overlay === 'nav' : nav
  const showSystem = small ? overlay === 'system' : inspector
  function open(target: 'nav' | 'system') {
    if (small) {
      trigger.current = document.activeElement as HTMLButtonElement
      setOverlay(target)
    } else if (target === 'nav') setNav(!nav)
    else setInspector(!inspector)
  }
  return (
    <MotionConfig reducedMotion={reduced ? 'always' : 'user'}>
      <div
        className={'shell' + (reduced ? ' still' : '')}
        onKeyDown={(e) => {
          if (e.key === 'Escape') setOverlay(null)
        }}
      >
        <TitleBar onError={onError} tray={!!desktop?.tray} />
        {desktop && !desktop.shortcut.active && (
          <div role="alert">
            Shortcut unavailable.{' '}
            <button className="underline" onClick={() => dispatch.current('shortcut')}>
              Choose a shortcut or retry
            </button>
          </div>
        )}
        {storage && storage.health !== 'healthy' && (
          <div role="alert">
            Storage {storage.health.replace('_', ' ')}:{' '}
            {storage.detail ?? 'Persisted history and settings are unavailable.'}{' '}
            <button className="underline" onClick={loadStorage}>
              Retry
            </button>
          </div>
        )}
        {error && (
          <div role="alert">
            Window operation failed.
            <button aria-label="Dismiss" onClick={() => setError(false)}>
              <X size={15} />
            </button>
          </div>
        )}
        <div className="body flex flex-1 min-h-0">
          {small && overlay && (
            <button aria-label="Dismiss panel" className="scrim" onClick={() => setOverlay(null)} />
          )}
          <nav
            aria-label="Workspace"
            id="nav"
            className={showNav ? '' : 'collapsed'}
            hidden={small && !showNav}
          >
            <div className="eyebrow">Workspace</div>
            {(Object.keys(pages) as Page[]).map((name) => {
              const Icon = pages[name]
              return (
                <button
                  key={name}
                  aria-label={name}
                  title={name}
                  aria-current={page === name ? 'page' : undefined}
                  className={name === 'Settings' ? 'mt-auto' : ''}
                  onClick={() => {
                    setPage(name)
                    setOverlay(null)
                  }}
                >
                  <Icon size={18} />
                  <span>{name}</span>
                </button>
              )
            })}
          </nav>
          <main className="flex flex-col flex-1 min-w-0" inert={small && !!overlay}>
            <header className="bar">
              <button
                className="icon"
                aria-controls="nav"
                aria-label="Toggle navigation"
                title="Toggle navigation"
                aria-expanded={showNav}
                onClick={() => open('nav')}
              >
                <PanelLeft size={17} />
              </button>
              <span className="divider" />
              <h2>{page}</h2>
              {desktop && (
                <button
                  className="summon"
                  aria-label="Open command palette"
                  title="Open command palette"
                  onClick={() => void openPalette().catch(onError)}
                >
                  <Search size={14} />
                  <span>Commands</span>
                  {desktop.shortcut.active && (
                    <kbd className="keycap">{desktop.shortcut.chord}</kbd>
                  )}
                </button>
              )}
              <button
                className="icon ml-auto"
                aria-label="Toggle inspector"
                title="Toggle inspector"
                aria-expanded={showSystem}
                onClick={() => open('system')}
              >
                <PanelRight size={17} />
              </button>
            </header>
            <motion.div
              className="view"
              key={page}
              initial={reduced ? false : { opacity: 0, y: 4 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.16 }}
            >
              {page === 'Assistant' ? (
                <ChatWorkspace chat={chat} storageHealthy={storage?.health === 'healthy'} />
              ) : page === 'Activity' ? (
                <Activity events={session.events} audit={auditEvents} />
              ) : (
                <Settings
                  session={session}
                  reduced={reduced}
                  toggle={() => void toggleReduced()}
                  prefStatus={prefStatus}
                  storage={storage}
                  onReloadStorage={loadStorage}
                  shortcut={desktop?.shortcut}
                  update={(shortcut) => setDesktop((old) => old && { ...old, shortcut })}
                />
              )}
            </motion.div>
          </main>
          {showSystem && (
            <Inspector
              session={session}
              metrics={metrics}
              dismiss={small ? () => setOverlay(null) : null}
            />
          )}
        </div>
        <footer className="flex items-center">
          <span role="status" className="flex items-center gap-2">
            <i className={session.loading ? 'wait' : session.host ? 'ok' : 'off'} />
            {session.loading
              ? 'Checking host'
              : session.host
                ? 'Host connected'
                : 'Host unavailable'}
          </span>
          <span className="ml-auto flex items-center gap-1.5">
            {desktop?.tray && <span className="mr-3">Close hides to tray</span>}
            <ShieldCheck size={13} />
            Local session
          </span>
        </footer>
      </div>
    </MotionConfig>
  )
}

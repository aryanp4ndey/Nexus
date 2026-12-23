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
} from 'lucide-react'
import { TitleBar } from './TitleBar'
import { useSession } from './useSession'
import { Inspector } from '../features/system/Inspector'
import { Settings, Activity } from '../features/session/Views'
import { Assistant } from '../features/assistant/Assistant'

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
  const [draft, setDraft] = useState('')
  const [reduced, setReduced] = useState(false)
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
        <TitleBar onError={onError} />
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
                <Assistant text={draft} edit={setDraft} />
              ) : page === 'Activity' ? (
                <Activity events={session.events} />
              ) : (
                <Settings session={session} reduced={reduced} toggle={() => setReduced(!reduced)} />
              )}
            </motion.div>
          </main>
          {showSystem && (
            <Inspector session={session} dismiss={small ? () => setOverlay(null) : null} />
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
            <ShieldCheck size={13} />
            Local session
          </span>
        </footer>
      </div>
    </MotionConfig>
  )
}

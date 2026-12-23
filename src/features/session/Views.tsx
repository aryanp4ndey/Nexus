import { ListChecks, ShieldCheck, SlidersHorizontal } from 'lucide-react'
import type { Session } from '../../app/useSession'

export function Activity({ events }: Pick<Session, 'events'>) {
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
    </section>
  )
}

export function Settings({
  session,
  reduced,
  toggle,
}: {
  session: Session
  reduced: boolean
  toggle: () => void
}) {
  const { diagnostic, verify, host } = session
  return (
    <section className="page">
      <h1>Settings</h1>
      <p>Preferences apply to this session.</p>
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
      <p>When off, NEXUS follows Windows motion preferences.</p>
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

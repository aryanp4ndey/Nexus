import { afterEach, expect, it, vi } from 'vitest'
import { cleanup, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { Activity, Settings } from './Views'
import type { Session } from '../../app/useSession'
import { createBackup } from '../../shared/ipc/storage'

vi.mock('../../shared/ipc/storage', () => ({
  createBackup: vi.fn(),
}))

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

const session: Session = {
  host: {
    protocol: 1,
    version: '0.4.0',
    platform: 'windows',
    architecture: 'x86_64',
    parallelism: 28,
    processId: 1234,
    debug: false,
  },
  loading: false,
  events: [{ time: new Date('2026-12-23T09:00:00Z'), message: 'Desktop status received' }],
  refresh: vi.fn(async () => {}),
  record: vi.fn(),
  diagnostic: 'idle',
  verify: vi.fn(async () => {}),
}

it('never falsely reports a preference as saved when database write fails', () => {
  render(
    <Settings
      session={session}
      reduced={true}
      toggle={vi.fn()}
      prefStatus="error"
      storage={{ health: 'healthy', schemaVersion: 1, detail: null }}
      shortcut={undefined}
      update={vi.fn()}
    />,
  )
  expect(screen.getByText(/Could not save preference to local database/)).toBeDefined()
})

it('shows degraded storage retry without breaking Settings or Activity audit rendering', async () => {
  const onReload = vi.fn()
  const { rerender } = render(
    <Settings
      session={session}
      reduced={false}
      toggle={vi.fn()}
      storage={{ health: 'corrupted', schemaVersion: 0, detail: 'Original file was preserved.' }}
      onReloadStorage={onReload}
      shortcut={undefined}
      update={vi.fn()}
    />,
  )
  expect(screen.getByText(/Original file was preserved/)).toBeDefined()
  await userEvent.click(screen.getByRole('button', { name: 'Retry' }))
  expect(onReload).toHaveBeenCalledOnce()

  vi.mocked(createBackup).mockResolvedValueOnce({
    name: 'nexus-backup-2026.db',
    createdAtUtc: '2026-12-23T09:00:00Z',
    schemaVersion: 1,
  })
  rerender(
    <Settings
      session={session}
      reduced={false}
      toggle={vi.fn()}
      storage={{ health: 'healthy', schemaVersion: 1, detail: null }}
      shortcut={undefined}
      update={vi.fn()}
    />,
  )
  await userEvent.click(screen.getByRole('button', { name: 'Create backup' }))
  await screen.findByText(/Backup created: nexus-backup-2026\.db/)

  render(
    <Activity
      events={session.events}
      audit={[
        {
          id: 'e1',
          requestId: 'r1',
          createdAtUtc: '2026-12-23T09:00:00Z',
          source: 'settings',
          action: 'policy_update',
          catalogId: 'notepad',
          stage: 'committed',
          resultCode: 'ok',
        },
      ]}
    />,
  )
  expect(screen.getByText(/policy_update · committed \(ok\)/)).toBeDefined()
})

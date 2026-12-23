import { afterEach, expect, it, vi } from 'vitest'
import { cleanup, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { setShortcut } from '../../shared/ipc/desktop'
import { ShortcutEditor } from './ShortcutEditor'
vi.mock('../../shared/ipc/desktop', () => ({ setShortcut: vi.fn() }))
afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

it('surfaces a startup collision and retries the same shortcut', async () => {
  const update = vi.fn()
  const status = { active: true, chord: 'Ctrl+Alt+Space', issue: null }
  vi.mocked(setShortcut).mockResolvedValueOnce(status)
  render(<ShortcutEditor status={{ ...status, active: false, issue: 'in_use' }} update={update} />)
  expect(screen.getByText(/Another app/)).toBeDefined()
  await userEvent.click(screen.getByRole('button', { name: 'Retry' }))
  expect(update).toHaveBeenCalledWith(status)
})
it('keeps the working shortcut after a conflict and permits another choice', async () => {
  const user = userEvent.setup()
  const update = vi.fn()
  const status = { active: true, chord: 'Ctrl+Alt+Space', issue: null }
  vi.mocked(setShortcut)
    .mockRejectedValueOnce('in_use')
    .mockResolvedValueOnce({ ...status, chord: 'Ctrl+Shift+K' })
  render(<ShortcutEditor status={status} update={update} />)
  await user.selectOptions(screen.getByLabelText('Shortcut key'), 'K')
  await user.click(screen.getByRole('button', { name: 'Apply' }))
  expect(screen.getByText(/Active · Ctrl\+Alt\+Space/)).toBeDefined()
  expect(update).not.toHaveBeenCalled()
  await user.selectOptions(screen.getByLabelText('Shortcut modifiers'), 'Ctrl+Shift')
  await user.click(screen.getByRole('button', { name: 'Apply' }))
  expect(setShortcut).toHaveBeenLastCalledWith('Ctrl+Shift+K')
  expect(update).toHaveBeenCalledOnce()
})

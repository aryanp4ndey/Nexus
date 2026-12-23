import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { cleanup, render, screen, act } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type { HostStatus } from '../shared/ipc/bindings'
import { App } from './App'

const media = vi.hoisted(() => {
  const query = Object.assign(new EventTarget(), {
    matches: false,
    addListener: vi.fn(),
    removeListener: vi.fn(),
  })
  vi.stubGlobal('matchMedia', () => query)
  return query
})
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), isTauri: vi.fn(() => true) }))
vi.mock('@tauri-apps/api/window', () => {
  const win = {
    isMaximized: vi.fn(async () => false),
    title: vi.fn(),
    minimize: vi.fn(async () => {}),
    toggleMaximize: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
  }
  return { getCurrentWindow: () => win }
})
const fixture: HostStatus = {
  protocol: 1,
  platform: 'windows',
  architecture: 'x86_64',
  debug: true,
  processId: 1234,
  parallelism: 8,
  version: '0.1.0',
}
const button = (name: string) => screen.getByRole('button', { name })
beforeEach(() => {
  vi.mocked(invoke).mockResolvedValue(fixture)
  vi.mocked(isTauri).mockReturnValue(true)
})
afterEach(() => {
  cleanup()
  media.matches = false
  vi.clearAllMocks()
})

it('reads host status using the v1 envelope and records a refresh', async () => {
  const user = userEvent.setup()
  render(<App />)
  await screen.findByText('1234')
  expect(invoke).toHaveBeenCalledWith('get_status', { request: { protocol: 1 } })
  await user.click(button('Refresh status'))
  await user.click(button('Activity'))
  expect(screen.getAllByText('Desktop status received')).toHaveLength(2)
})
it('keeps the draft in memory across views and never sends it to IPC', async () => {
  const user = userEvent.setup()
  render(<App />)
  const input = screen.getByRole('textbox')
  await user.type(input, 'synthetic draft')
  await user.click(button('Copy draft'))
  expect(await navigator.clipboard.readText()).toBe('synthetic draft')
  await user.click(button('Settings'))
  await user.click(screen.getByRole('switch'))
  expect(screen.getByRole('switch').getAttribute('aria-checked')).toBe('true')
  await user.click(button('Assistant'))
  expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('synthetic draft')
  expect(invoke).toHaveBeenCalledTimes(1)
})
it('does not show synthetic host data when the host is missing', async () => {
  vi.mocked(isTauri).mockReturnValue(false)
  render(<App />)
  await screen.findByText('Host unavailable')
  expect(invoke).not.toHaveBeenCalled()
  expect(screen.queryByText('Process ID')).toBeNull()
})
it('rejects version drift and recovers on refresh', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ ...fixture, protocol: 2 })
  render(<App />)
  await screen.findByText('Host unavailable')
  await userEvent.click(button('Refresh status'))
  await screen.findByText('Host connected')
})
it('collapses panels and restores keyboard focus after narrow overlay dismissal', async () => {
  const user = userEvent.setup()
  render(<App />)
  await screen.findByText('Host connected')
  await user.click(button('Toggle inspector'))
  expect(screen.queryByRole('complementary')).toBeNull()
  await user.click(button('Toggle navigation'))
  expect(button('Toggle navigation').getAttribute('aria-expanded')).toBe('false')
  act(() => {
    media.matches = true
    media.dispatchEvent(new Event('change'))
  })
  await user.click(button('Toggle inspector'))
  expect(document.activeElement).toBe(button('Refresh status'))
  await user.keyboard('{Escape}')
  expect(document.activeElement).toBe(button('Toggle inspector'))
})
it('requires an explicit denial for the permissions diagnostic', async () => {
  const user = userEvent.setup()
  vi.mocked(getCurrentWindow().title)
    .mockRejectedValueOnce('transport failed')
    .mockRejectedValueOnce('Command window title not allowed by ACL')
  render(<App />)
  await screen.findByText('Host connected')
  await user.click(button('Settings'))
  await user.click(button('Run check'))
  await screen.findByText(/Could not confirm/)
  await user.click(button('Run check'))
  await screen.findByText(/access was denied/)
})
it('routes title bar actions to the current window', async () => {
  const user = userEvent.setup()
  render(<App />)
  for (const name of ['Minimize', 'Maximize', 'Close']) await user.click(button(name))
  const win = getCurrentWindow()
  for (const method of [win.minimize, win.toggleMaximize, win.close])
    expect(method).toHaveBeenCalledTimes(1)
})

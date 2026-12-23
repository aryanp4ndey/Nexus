import { afterEach, expect, it, vi } from 'vitest'
import { cleanup, render, screen, fireEvent } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { sendAction } from '../../shared/ipc/desktop'
import { registry, search } from './registry'
import { Palette } from './Palette'

vi.mock('../../shared/ipc/desktop', () => ({ sendAction: vi.fn(async () => {}) }))
afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})
it('ranks exact, prefix, substring, then fuzzy and preserves declaration order on ties', () => {
  const titles = ['X log', 'L o g', 'Log', 'Log one', 'Log two']
  const commands = titles.map((title) => ({ ...registry[0]!, title, keywords: [] }))
  expect(search('  LoG ', commands).map((m) => m.command.title)).toEqual([
    'Log',
    'Log one',
    'Log two',
    'X log',
    'L o g',
  ])
  expect(search('').map((m) => m.command)).toEqual(registry)
  expect(new Set(registry.map((c) => c.id)).size).toBe(registry.length)
})
it('finds categories and aliases and maps fuzzy highlights back to the original label', () => {
  expect(search('hotkey')[0]?.command.id).toBe('shortcut')
  expect(search('preferences').map((m) => m.command.id)).toContain('settings')
  const hit = search('stng')[0]!
  expect(hit.command.id).toBe('settings')
  expect(hit.indices.map((i) => hit.command.title[i]).join('')).toBe('stng')
  expect(search('xyzxyz')).toEqual([])
})
it('opens focused, wraps over available commands and sends only the chosen id', async () => {
  const user = userEvent.setup()
  render(<Palette />)
  const input = screen.getByRole('combobox')
  expect(document.activeElement).toBe(input)
  await user.keyboard('{ArrowUp}')
  expect(input.getAttribute('aria-activedescendant')).toBe('choice-shortcut')
  await user.keyboard('{ArrowDown}{ArrowDown}{Enter}')
  expect(sendAction).toHaveBeenCalledWith('activity')
  await user.keyboard('stng')
  expect(input.getAttribute('aria-activedescendant')).toBe('choice-settings')
  expect(document.querySelectorAll('mark').length).toBeGreaterThanOrEqual(4)
  await user.keyboard('{Enter}')
  expect(sendAction).toHaveBeenLastCalledWith('settings')
})
it('does not dispatch empty, future, or IME composition results', async () => {
  const user = userEvent.setup()
  render(<Palette />)
  const input = screen.getByRole('combobox')
  fireEvent.keyDown(input, { key: 'Enter', isComposing: true })
  await user.keyboard('xyzxyz{Enter}')
  expect(screen.getByText('No matching commands')).toBeDefined()
  await user.clear(input)
  await user.keyboard('ollama{ArrowDown}{Enter}')
  const unavailable = screen.getByRole('option', { name: 'Ask local AI' })
  expect(unavailable.getAttribute('aria-disabled')).toBe('true')
  await user.click(unavailable)
  expect(sendAction).not.toHaveBeenCalled()
  await user.keyboard('{Escape}')
  expect(sendAction).toHaveBeenCalledWith('dismiss')
})
it('resets on focus loss and supports mouse dispatch', async () => {
  const user = userEvent.setup()
  render(<Palette />)
  await user.keyboard('settings')
  fireEvent.blur(window)
  fireEvent.focus(window)
  expect((screen.getByRole('combobox') as HTMLInputElement).value).toBe('')
  await user.click(screen.getByRole('option', { name: 'Refresh host status' }))
  expect(sendAction).toHaveBeenCalledWith('refresh')
})
it('allows retry after a failed dispatch', async () => {
  vi.mocked(sendAction).mockRejectedValueOnce(new Error())
  const user = userEvent.setup()
  render(<Palette />)
  await user.keyboard('{Enter}')
  await screen.findByText(/Command failed/)
  await user.keyboard('{Enter}')
  expect(sendAction).toHaveBeenCalledTimes(2)
})

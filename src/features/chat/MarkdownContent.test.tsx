import { afterEach, expect, it, vi } from 'vitest'
import { cleanup, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MarkdownContent } from './MarkdownContent'

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

it('blocks raw HTML, remote images, and javascript links while rendering code blocks with Copy', async () => {
  const md = [
    '<script>window.pwned = true</script>',
    '![remote](https://evil.example/pixel.png)',
    '[click](javascript:alert(1))',
    '',
    '```rust',
    'fn ok() -> i32 { 1 }',
    '```',
  ].join('\n')

  const user = userEvent.setup()
  const { container } = render(<MarkdownContent text={md} />)
  expect(container.querySelector('script')).toBeNull()
  expect(container.querySelector('img')).toBeNull()
  expect(container.querySelector('a')).toBeNull()
  expect(screen.getByText('[image blocked: remote]')).toBeDefined()
  expect(screen.getByText('click')).toBeDefined()

  await user.click(screen.getByRole('button', { name: /Copy/ }))
  expect(await navigator.clipboard.readText()).toBe('fn ok() -> i32 { 1 }\n')
})

it('handles incomplete streaming markdown safely', () => {
  render(<MarkdownContent text={'```rust\nlet x = "unclosed'} />)
  expect(screen.getByText(/unclosed/)).toBeDefined()
})

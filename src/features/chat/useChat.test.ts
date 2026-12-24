import { act, cleanup, renderHook } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { startChat, cancelChat } from '../../shared/ipc/chat'
import { useChat } from './useChat'

vi.mock('../../shared/ipc/chat', () => ({
  startChat: vi.fn(),
  cancelChat: vi.fn(async () => undefined),
}))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.clearAllMocks()
})

it('shows the first token immediately, batches the rest and discards late events on Stop', async () => {
  vi.useFakeTimers()
  const { result } = renderHook(() =>
    useChat({ hostReady: false, storageHealth: 'healthy', savedModel: 'test' }),
  )
  vi.mocked(startChat).mockImplementation(async (_, receive) => {
    receive({ type: 'delta', requestId: 'one', seq: 1, text: 'Hi' })
    return { requestId: 'one' }
  })
  act(() => result.current.editDraft('hello'))
  await act(() => result.current.send())
  const receive = vi.mocked(startChat).mock.calls[0]![1]
  const delta = (seq: number) => receive({ type: 'delta', requestId: 'one', seq, text: '!' })
  expect(result.current.activeGen?.text).toBe('Hi')
  act(() => {
    delta(2)
    delta(2)
    delta(3)
  })
  expect(result.current.activeGen?.text).toBe('Hi')
  act(() => {
    vi.advanceTimersByTime(32)
  })
  expect(result.current.activeGen?.text).toBe('Hi!!')
  act(() => delta(4))
  await act(() => result.current.stop())
  expect(cancelChat).toHaveBeenCalledWith('one')
  act(() => {
    receive({ type: 'cancelled', requestId: 'one', persisted: true })
    delta(5)
    vi.advanceTimersByTime(64)
  })
  expect(result.current.activeGen).toBeNull()
})

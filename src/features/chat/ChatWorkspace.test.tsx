import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { ChatWorkspace } from './ChatWorkspace'
import { useChat } from './useChat'
import { cancelChat, listModels, previewSnapshot, startChat } from '../../shared/ipc/chat'
import { denyProposal, requestLaunch } from '../../shared/ipc/actions'
import { deleteThread, listThreads, readThread, renameThread } from '../../shared/ipc/storage'
import type { ChatEvent } from '../../shared/ipc/bindings'

vi.mock('@tauri-apps/api/core', () => ({ isTauri: () => true }))
vi.mock('../../shared/ipc/chat', () => ({
  listModels: vi.fn(),
  previewSnapshot: vi.fn(),
  startChat: vi.fn(),
  cancelChat: vi.fn(async () => {}),
}))
vi.mock('../../shared/ipc/actions', () => ({
  requestLaunch: vi.fn(),
  denyProposal: vi.fn(),
}))
vi.mock('../../shared/ipc/voice', () => ({
  getVoiceStatus: vi.fn(async () => ({
    state: 'idle',
    threadId: null,
    inputLevel: 0,
    elapsedMs: 0,
    maxDurationMs: 30000,
    bufferedSamples: 0,
    speechDetected: false,
    selectedInputId: null,
    selectedOutputId: null,
    ttsEnabled: false,
    voiceId: 'bm_george',
    speechRate: 1.0,
    volume: 0.9,
    error: null,
  })),
  startVoiceRecording: vi.fn(),
  stopVoice: vi.fn(),
  transcribeVoice: vi.fn(),
}))
vi.mock('../../shared/ipc/storage', () => ({
  listThreads: vi.fn(),
  readThread: vi.fn(),
  deleteThread: vi.fn(async () => true),
  renameThread: vi.fn(),
  setPreference: vi.fn(async () => ({
    reducedMotion: false,
    selectedModel: 'gemma4:12b',
    preferredLanguage: null,
  })),
}))

beforeEach(() => {
  vi.mocked(listModels).mockResolvedValue({
    available: true,
    version: '0.40.25',
    models: [
      {
        name: 'gemma4:12b',
        sizeBytes: 8_054_133_226,
        family: 'gemma4',
        parameterSize: '11.9B',
        quantization: 'Q4_K_M',
        supportsThinking: true,
        supportsTools: true,
      },
    ],
    error: null,
    detail: null,
  })
  vi.mocked(listThreads).mockResolvedValue({
    threads: [
      {
        id: 't1',
        title: 'Existing Thread',
        createdAtUtc: '2026-12-23T09:00:00Z',
        updatedAtUtc: '2026-12-23T09:00:00Z',
      },
    ],
    hasMore: false,
  })
  vi.mocked(readThread).mockResolvedValue({
    thread: {
      id: 't1',
      title: 'Existing Thread',
      createdAtUtc: '2026-12-23T09:00:00Z',
      updatedAtUtc: '2026-12-23T09:00:00Z',
    },
    messages: [],
  })
})

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

function Harness({ storageHealthy = true }: { storageHealthy?: boolean }) {
  const chat = useChat({
    hostReady: true,
    storageHealth: storageHealthy ? 'healthy' : 'corrupted',
    savedModel: null,
  })
  return <ChatWorkspace chat={chat} storageHealthy={storageHealthy} />
}

it('buffers pre-resolution events, ignores stale events, supports stop, and protects active thread deletion', async () => {
  let emit: (ev: ChatEvent) => void = () => {}
  vi.mocked(startChat).mockImplementationOnce(async (_params, onEvent) => {
    emit = onEvent
    // Simulate an event arriving before startChat promise resolves.
    onEvent({
      type: 'started',
      requestId: 'req-1',
      threadId: 't1',
      userMessageId: 'u1',
      assistantMessageId: 'a1',
      truncatedTurns: 0,
    })
    return { requestId: 'req-1' }
  })

  const user = userEvent.setup()
  render(<Harness />)
  await screen.findByText('Existing Thread')
  await user.click(screen.getByText('Existing Thread'))

  const input = screen.getByLabelText('Message NEXUS')
  // IME composition Enter must not send.
  await user.type(input, 'नमस्ते')
  fireEvent.keyDown(input, { key: 'Enter', isComposing: true })
  expect(startChat).not.toHaveBeenCalled()

  await user.click(screen.getByRole('button', { name: 'Send' }))
  expect(startChat).toHaveBeenCalledTimes(1)

  // Stale requestId must be ignored; valid delta updates UI.
  emit({ type: 'delta', requestId: 'stale-99', seq: 1, text: 'BAD' })
  emit({ type: 'delta', requestId: 'req-1', seq: 1, text: 'नमस्ते! ' })
  await screen.findByText(/नमस्ते!/)
  expect(screen.queryByText('BAD')).toBeNull()

  // Active thread delete button is disabled while generating.
  const delBtn = screen.getByLabelText('Delete Existing Thread') as HTMLButtonElement
  expect(delBtn.disabled).toBe(true)
  expect(deleteThread).not.toHaveBeenCalled()

  await user.click(screen.getByRole('button', { name: 'Stop' }))
  expect(cancelChat).toHaveBeenCalledWith('req-1')
})

it('preserves drafts on thread switch, previews exact snapshot, and supports rename/delete', async () => {
  vi.mocked(previewSnapshot).mockResolvedValueOnce({
    snapshotId: 'snap-7',
    sampledAtUtc: '2026-12-23T09:05:00Z',
    summary: 'CPU: 14.0% (28 logical cores)',
    hasStaleOrUnavailable: false,
  })
  vi.mocked(renameThread).mockResolvedValueOnce({
    id: 't1',
    title: 'Renamed Thread',
    createdAtUtc: '2026-12-23T09:00:00Z',
    updatedAtUtc: '2026-12-23T09:06:00Z',
  })

  const user = userEvent.setup()
  render(<Harness />)
  await screen.findByText('Existing Thread')

  const input = screen.getByLabelText('Message NEXUS') as HTMLTextAreaElement
  await user.type(input, 'unsent new draft')
  await user.click(screen.getByText('Existing Thread'))
  expect(input.value).toBe('')
  await user.click(screen.getByRole('button', { name: 'New conversation' }))
  expect(input.value).toBe('unsent new draft')

  await user.click(screen.getByRole('button', { name: /Attach snapshot/ }))
  await screen.findByText(/CPU: 14\.0%/)

  await user.click(screen.getByLabelText('Rename Existing Thread'))
  const renameBox = screen.getByLabelText('Rename conversation')
  await user.clear(renameBox)
  await user.type(renameBox, 'Renamed Thread{Enter}')
  await screen.findByText('Renamed Thread')

  await user.click(screen.getByLabelText('Delete Renamed Thread'))
  await user.click(screen.getByRole('button', { name: 'Confirm' }))
  expect(deleteThread).toHaveBeenCalledWith('t1')
})

it('keeps generation in original thread on switch and blocks sends when storage is degraded', async () => {
  vi.mocked(startChat).mockImplementationOnce(async (_params, onEvent) => {
    onEvent({
      type: 'started',
      requestId: 'req-2',
      threadId: 't1',
      userMessageId: 'u2',
      assistantMessageId: 'a2',
      truncatedTurns: 0,
    })
    onEvent({ type: 'delta', requestId: 'req-2', seq: 1, text: 'Secret stream A' })
    return { requestId: 'req-2' }
  })

  const user = userEvent.setup()
  const { unmount } = render(<Harness storageHealthy={true} />)
  await screen.findByText('Existing Thread')
  await user.click(screen.getByText('Existing Thread'))
  await user.type(screen.getByLabelText('Message NEXUS'), 'hello')
  await user.click(screen.getByRole('button', { name: 'Send' }))
  await screen.findByText(/Secret stream A/)

  // Switch to a new conversation while t1 is still generating: A's stream must not leak.
  await user.click(screen.getByRole('button', { name: 'New conversation' }))
  expect(screen.queryByText(/Secret stream A/)).toBeNull()

  // Degraded storage disables Send on a fresh mount.
  unmount()
  render(<Harness storageHealthy={false} />)
  await screen.findByText('gemma4:12b (Recommended)')
  await user.type(screen.getByLabelText('Message NEXUS'), 'hello')
  const sendBtn = screen.getByRole('button', { name: 'Send' }) as HTMLButtonElement
  expect(sendBtn.disabled).toBe(true)
})

it('renders inline action proposal cards and dispatches Review & approve or Deny explicitly', async () => {
  vi.mocked(startChat).mockImplementationOnce(async (_params, onEvent) => {
    onEvent({
      type: 'started',
      requestId: 'req-act-1',
      threadId: 't1',
      userMessageId: 'u-act-1',
      assistantMessageId: 'a-act-1',
      truncatedTurns: 0,
    })
    onEvent({
      type: 'action_proposal',
      requestId: 'req-act-1',
      proposal: {
        proposalId: 'prop-1',
        catalogId: 'calculator',
        appName: 'Calculator',
        actionLabel: 'Launch Calculator',
        threadId: 't1',
        requestId: 'req-act-1',
        createdAtUtc: '2026-12-23T11:00:00Z',
        expiresAtUtc: '2026-12-23T11:00:30Z',
        status: 'pending',
      },
    })
    return { requestId: 'req-act-1' }
  })
  vi.mocked(requestLaunch).mockResolvedValueOnce({
    proposalId: 'prop-1',
    status: 'dispatched',
    message: 'Launch dispatched for Calculator.',
  })

  const user = userEvent.setup()
  render(<Harness />)
  await screen.findByText('Existing Thread')
  await user.click(screen.getByText('Existing Thread'))
  await user.type(screen.getByLabelText('Message NEXUS'), 'Open Calculator')
  await user.click(screen.getByRole('button', { name: 'Send' }))

  await screen.findByText('Launch Calculator')
  expect(requestLaunch).not.toHaveBeenCalled()
  await user.click(screen.getByRole('button', { name: /Review & approve/ }))
  expect(requestLaunch).toHaveBeenCalledWith('prop-1')
  await screen.findByText('dispatched')
  expect(denyProposal).not.toHaveBeenCalled()
})

it('shows visible recording indicator and memory-only disclosure when voice is recording', async () => {
  const { Composer } = await import('./Composer')
  render(
    <Composer
      draft=""
      onEdit={() => {}}
      onSend={() => {}}
      onStop={() => {}}
      generating={false}
      storageHealthy={true}
      ollama={null}
      loadingModels={false}
      selectedModel="gemma4:12b"
      onSelectModel={() => {}}
      onRefreshModels={() => {}}
      keepAlive="five_minutes"
      onSelectKeepAlive={() => {}}
      snapshot={null}
      onAttachSnapshot={() => {}}
      onClearSnapshot={() => {}}
      voice={{
        state: 'recording',
        threadId: 't1',
        inputLevel: 0.25,
        elapsedMs: 3000,
        maxDurationMs: 30000,
        bufferedSamples: 48000,
        speechDetected: true,
        selectedInputId: null,
        selectedOutputId: null,
        ttsEnabled: false,
        voiceId: 'bm_george',
        speechRate: 1.0,
        volume: 0.9,
        error: null,
      }}
      onToggleVoice={() => {}}
    />,
  )
  expect(screen.getByRole('status').textContent).toContain('Recording (3s / 30s)')
  expect(screen.getByRole('status').textContent).toContain('Speech detected')
  expect(screen.getByRole('status').textContent).toContain('Raw audio stays in memory only')
  expect(screen.getByRole('button', { name: 'Stop voice capture' })).toBeTruthy()
})

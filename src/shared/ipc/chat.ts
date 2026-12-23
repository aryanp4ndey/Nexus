import { Channel, invoke, isTauri } from '@tauri-apps/api/core'
import type {
  CancelChatRequest,
  ChatEvent,
  OllamaStatus,
  SnapshotPreview,
  StartChatRequest,
  StartChatResponse,
  StatusRequest,
} from './bindings'

const PROTOCOL = 1

export function listModels() {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  const request: StatusRequest = { protocol: PROTOCOL }
  return invoke<OllamaStatus>('list_models', { request })
}

export function previewSnapshot() {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  const request: StatusRequest = { protocol: PROTOCOL }
  return invoke<SnapshotPreview>('preview_snapshot', { request })
}

export function startChat(
  params: Omit<StartChatRequest, 'protocol'>,
  onEvent: (event: ChatEvent) => void,
) {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  const request: StartChatRequest = { protocol: PROTOCOL, ...params }
  const stream = new Channel<ChatEvent>(onEvent)
  return invoke<StartChatResponse>('start_chat', { request, stream })
}

export function cancelChat(requestId: string) {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  const request: CancelChatRequest = { protocol: PROTOCOL, requestId }
  return invoke<void>('cancel_chat', { request })
}

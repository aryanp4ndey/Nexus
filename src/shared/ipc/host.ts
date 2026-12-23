import { invoke, isTauri } from '@tauri-apps/api/core'
import type { HostStatus, StatusRequest } from './bindings'

export async function getStatus(): Promise<HostStatus> {
  if (!isTauri()) throw new Error('Desktop host unavailable')
  const request: StatusRequest = { protocol: 1 }
  const status = await invoke<HostStatus>('get_status', { request })
  if (status.protocol !== request.protocol) throw new Error('Incompatible desktop host')
  return status
}

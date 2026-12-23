import { Channel, invoke, isTauri } from '@tauri-apps/api/core'
import type {
  MetricsSample,
  MetricsSnapshot,
  StatusRequest,
  SubscriptionResponse,
  UnsubscribeRequest,
} from './bindings'

const PROTOCOL = 1

export type MetricsSubscription = {
  subscriptionId: string
  snapshot: MetricsSnapshot
  unsubscribe: () => Promise<void>
}

export async function subscribeMetrics(
  onSample: (sample: MetricsSample) => void,
): Promise<MetricsSubscription> {
  if (!isTauri()) throw new Error('Desktop host unavailable')
  const request: StatusRequest = { protocol: PROTOCOL }
  const stream = new Channel<MetricsSample>(onSample)
  const response = await invoke<SubscriptionResponse>('subscribe_metrics', { request, stream })
  let closed = false
  return {
    subscriptionId: response.subscriptionId,
    snapshot: response.snapshot,
    unsubscribe: async () => {
      if (closed) return
      closed = true
      const payload: UnsubscribeRequest = {
        protocol: PROTOCOL,
        subscriptionId: response.subscriptionId,
      }
      await invoke<void>('unsubscribe_metrics', { request: payload }).catch(() => {})
    },
  }
}

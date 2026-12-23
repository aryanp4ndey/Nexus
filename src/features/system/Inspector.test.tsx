import { afterEach, expect, it, vi } from 'vitest'
import { cleanup, render, screen } from '@testing-library/react'
import { Inspector } from './Inspector'
import type { Session } from '../../app/useSession'
import type { MetricsSample } from '../../shared/ipc/bindings'
import type { MetricsState } from './useMetrics'

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

const baseSession: Session = {
  host: {
    protocol: 1,
    version: '0.3.0',
    platform: 'windows',
    architecture: 'x86_64',
    parallelism: 28,
    processId: 1234,
    debug: false,
  },
  loading: false,
  events: [],
  refresh: vi.fn(async () => {}),
  record: vi.fn(),
  diagnostic: 'idle',
  verify: vi.fn(async () => {}),
}

function makeSample(overrides: Partial<MetricsSample> = {}): MetricsSample {
  const nowUtc = new Date().toISOString()
  return {
    sequence: 1,
    sampledAtUtc: nowUtc,
    cpu: {
      status: 'ok',
      usagePercent: 12.5,
      logicalCores: 28,
      sampledAtUtc: nowUtc,
    },
    memory: {
      status: 'ok',
      usedBytes: 8 * 1024 ** 3,
      totalBytes: 32 * 1024 ** 3,
      sampledAtUtc: nowUtc,
    },
    storage: {
      status: 'ok',
      volumes: [{ name: 'C:\\', availableBytes: 50 * 1024 ** 3, totalBytes: 500 * 1024 ** 3 }],
      sampledAtUtc: nowUtc,
    },
    network: {
      status: 'ok',
      adapter: 'Ethernet',
      rxBytesPerSec: 2048,
      txBytesPerSec: 1024,
      sampledAtUtc: nowUtc,
    },
    gpu: {
      status: 'ok',
      support: 'available',
      name: 'NVIDIA GeForce RTX 5060 Ti',
      utilizationPercent: 34,
      vramUsedBytes: 2 * 1024 ** 3,
      vramTotalBytes: 16 * 1024 ** 3,
      sampledAtUtc: nowUtc,
    },
    ...overrides,
  }
}

it('renders live CPU, memory, GPU, network, and storage readings', () => {
  const sample = makeSample()
  const metrics: MetricsState = {
    history: [sample],
    latest: sample,
    status: 'live',
    nowMs: Date.now(),
    retry: vi.fn(),
  }
  render(<Inspector session={baseSession} metrics={metrics} dismiss={null} />)
  expect(screen.getByText('12.5%')).toBeDefined()
  expect(screen.getByText('8.0 GiB / 32.0 GiB')).toBeDefined()
  expect(screen.getByText('34%')).toBeDefined()
  expect(screen.getByText('2.0 GiB / 16.0 GiB')).toBeDefined()
  expect(screen.getByText('2.0 KiB/s / 1.0 KiB/s')).toBeDefined()
  expect(screen.getByText('50.0 GiB free / 500.0 GiB')).toBeDefined()
})

it('shows distinct GPU unsupported hardware and warming-up states without zero fallback', () => {
  const sample = makeSample({
    cpu: {
      status: 'warming_up',
      usagePercent: null,
      logicalCores: 28,
      sampledAtUtc: new Date().toISOString(),
    },
    gpu: {
      status: 'unavailable',
      support: 'unsupported_hardware',
      name: null,
      utilizationPercent: null,
      vramUsedBytes: null,
      vramTotalBytes: null,
      sampledAtUtc: new Date().toISOString(),
    },
  })
  const metrics: MetricsState = {
    history: [sample],
    latest: sample,
    status: 'live',
    nowMs: Date.now(),
    retry: vi.fn(),
  }
  render(<Inspector session={baseSession} metrics={metrics} dismiss={null} />)
  expect(screen.getByText('Warming up')).toBeDefined()
  expect(screen.getByText(/AMD\/Intel not monitored/)).toBeDefined()
})

it('surfaces stale readings dynamically when sample age exceeds 3 seconds', () => {
  const old = new Date(Date.now() - 5000).toISOString()
  const sample = makeSample({ sampledAtUtc: old })
  const metrics: MetricsState = {
    history: [sample],
    latest: sample,
    status: 'live',
    nowMs: Date.now(),
    retry: vi.fn(),
  }
  render(<Inspector session={baseSession} metrics={metrics} dismiss={null} />)
  expect(screen.getByText(/Stale · 5s ago/)).toBeDefined()
})

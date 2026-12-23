use super::types::{
    CpuMetrics, FieldStatus, GpuMetrics, GpuSupportState, MemoryMetrics, MetricsSample,
    NetworkMetrics, StorageMetrics, StorageVolume,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SLEEP_JUMP_THRESHOLD: Duration = Duration::from_secs(5);
const FAST_STALE_THRESHOLD: Duration = Duration::from_secs(3);
const STORAGE_REFRESH_INTERVAL: Duration = Duration::from_secs(30);
const STORAGE_STALE_THRESHOLD: Duration = Duration::from_secs(90);

pub trait Clock {
    fn now(&self) -> Instant;
    fn utc_now(&self) -> String;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn utc_now(&self) -> String {
        format_utc(SystemTime::now())
    }
}

pub fn format_utc(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    // Civil date from days since 1970-01-01 (Howard Hinnant algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

#[derive(Clone, Debug)]
pub struct RawNetworkAdapter {
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Clone, Debug)]
pub enum RawGpuReading {
    Available {
        name: String,
        utilization_percent: u32,
        vram_used_bytes: u64,
        vram_total_bytes: u64,
    },
    UnsupportedHardware,
    DriverUnavailable,
    TemporarilyUnavailable {
        name: Option<String>,
    },
}

#[derive(Clone, Debug)]
pub struct RawSample {
    pub cpu_percent: Option<f32>,
    pub logical_cores: u32,
    pub memory: Option<(u64, u64)>,
    pub storage: Option<Vec<StorageVolume>>,
    pub network: Option<RawNetworkAdapter>,
    pub gpu: RawGpuReading,
}

pub trait HardwareSource {
    fn read(&mut self, refresh_storage: bool) -> RawSample;
}

struct NetworkBaseline {
    adapter: String,
    rx_bytes: u64,
    tx_bytes: u64,
    at: Instant,
}

pub struct SamplerState {
    sequence: u64,
    last_fast_at: Option<Instant>,
    cpu_warmed_up: bool,
    net_baseline: Option<NetworkBaseline>,
    last_storage_refresh_at: Option<Instant>,
    cached_storage: Option<StorageMetrics>,
    last_cpu: Option<(CpuMetrics, Instant)>,
    last_memory: Option<(MemoryMetrics, Instant)>,
    last_network: Option<(NetworkMetrics, Instant)>,
    last_gpu: Option<(GpuMetrics, Instant)>,
    last_storage_valid_at: Option<Instant>,
}

impl SamplerState {
    pub fn new() -> Self {
        Self {
            sequence: 0,
            last_fast_at: None,
            cpu_warmed_up: false,
            net_baseline: None,
            last_storage_refresh_at: None,
            cached_storage: None,
            last_cpu: None,
            last_memory: None,
            last_network: None,
            last_gpu: None,
            last_storage_valid_at: None,
        }
    }

    pub fn reset_baselines(&mut self) {
        self.cpu_warmed_up = false;
        self.net_baseline = None;
        self.last_fast_at = None;
    }

    pub fn tick(&mut self, hw: &mut impl HardwareSource, clock: &impl Clock) -> MetricsSample {
        let now = clock.now();
        let utc = clock.utc_now();
        self.sequence = self.sequence.saturating_add(1);

        let sleep_jump = self
            .last_fast_at
            .is_some_and(|prev| now.saturating_duration_since(prev) > SLEEP_JUMP_THRESHOLD);
        if sleep_jump {
            self.cpu_warmed_up = false;
            self.net_baseline = None;
        }
        self.last_fast_at = Some(now);

        let refresh_storage = self
            .last_storage_refresh_at
            .is_none_or(|prev| now.saturating_duration_since(prev) >= STORAGE_REFRESH_INTERVAL);
        let raw = hw.read(refresh_storage);
        if refresh_storage {
            self.last_storage_refresh_at = Some(now);
        }

        let cpu = self.evaluate_cpu(raw.cpu_percent, raw.logical_cores, now, &utc);
        let memory = self.evaluate_memory(raw.memory, now, &utc);
        let storage = self.evaluate_storage(raw.storage, now, &utc);
        let network = self.evaluate_network(raw.network, now, &utc);
        let gpu = self.evaluate_gpu(raw.gpu, now, &utc);

        MetricsSample {
            sequence: self.sequence,
            sampled_at_utc: utc,
            cpu,
            memory,
            storage,
            network,
            gpu,
        }
    }

    fn evaluate_cpu(
        &mut self,
        cpu_percent: Option<f32>,
        logical_cores: u32,
        now: Instant,
        utc: &str,
    ) -> CpuMetrics {
        if !self.cpu_warmed_up {
            if cpu_percent.is_some() {
                self.cpu_warmed_up = true;
            }
            return CpuMetrics {
                status: FieldStatus::WarmingUp,
                usage_percent: None,
                logical_cores,
                sampled_at_utc: utc.to_owned(),
            };
        }

        if let Some(pct) = cpu_percent.filter(|v| v.is_finite()) {
            let clamped = pct.clamp(0.0, 100.0);
            let metric = CpuMetrics {
                status: FieldStatus::Ok,
                usage_percent: Some(clamped),
                logical_cores,
                sampled_at_utc: utc.to_owned(),
            };
            self.last_cpu = Some((metric.clone(), now));
            return metric;
        }

        if let Some((prev, prev_at)) = &self.last_cpu {
            if now.saturating_duration_since(*prev_at) > FAST_STALE_THRESHOLD {
                let mut stale = prev.clone();
                stale.status = FieldStatus::Stale;
                return stale;
            }
        }

        CpuMetrics {
            status: FieldStatus::Unavailable,
            usage_percent: None,
            logical_cores,
            sampled_at_utc: utc.to_owned(),
        }
    }

    fn evaluate_memory(
        &mut self,
        mem: Option<(u64, u64)>,
        now: Instant,
        utc: &str,
    ) -> MemoryMetrics {
        if let Some((used, total)) = mem.filter(|(_, t)| *t > 0) {
            let metric = MemoryMetrics {
                status: FieldStatus::Ok,
                used_bytes: Some(used.min(total)),
                total_bytes: Some(total),
                sampled_at_utc: utc.to_owned(),
            };
            self.last_memory = Some((metric.clone(), now));
            return metric;
        }

        if let Some((prev, prev_at)) = &self.last_memory {
            if now.saturating_duration_since(*prev_at) > FAST_STALE_THRESHOLD {
                let mut stale = prev.clone();
                stale.status = FieldStatus::Stale;
                return stale;
            }
        }

        MemoryMetrics {
            status: FieldStatus::Unavailable,
            used_bytes: None,
            total_bytes: None,
            sampled_at_utc: utc.to_owned(),
        }
    }

    fn evaluate_storage(
        &mut self,
        volumes: Option<Vec<StorageVolume>>,
        now: Instant,
        utc: &str,
    ) -> StorageMetrics {
        if let Some(vols) = volumes {
            let metric = StorageMetrics {
                status: FieldStatus::Ok,
                volumes: vols,
                sampled_at_utc: utc.to_owned(),
            };
            self.cached_storage = Some(metric.clone());
            self.last_storage_valid_at = Some(now);
            return metric;
        }

        if let (Some(cached), Some(valid_at)) = (&self.cached_storage, self.last_storage_valid_at) {
            let mut metric = cached.clone();
            if now.saturating_duration_since(valid_at) > STORAGE_STALE_THRESHOLD {
                metric.status = FieldStatus::Stale;
            }
            return metric;
        }

        StorageMetrics {
            status: FieldStatus::Unavailable,
            volumes: Vec::new(),
            sampled_at_utc: utc.to_owned(),
        }
    }

    fn evaluate_network(
        &mut self,
        adapter: Option<RawNetworkAdapter>,
        now: Instant,
        utc: &str,
    ) -> NetworkMetrics {
        let Some(current) = adapter else {
            self.net_baseline = None;
            if let Some((prev, prev_at)) = &self.last_network {
                if now.saturating_duration_since(*prev_at) > FAST_STALE_THRESHOLD {
                    let mut stale = prev.clone();
                    stale.status = FieldStatus::Stale;
                    return stale;
                }
            }
            return NetworkMetrics {
                status: FieldStatus::Unavailable,
                adapter: None,
                rx_bytes_per_sec: None,
                tx_bytes_per_sec: None,
                sampled_at_utc: utc.to_owned(),
            };
        };

        let rate = self.net_baseline.as_ref().and_then(|prev| {
            if prev.adapter != current.name {
                return None;
            }
            let elapsed = now.saturating_duration_since(prev.at);
            let nanos = elapsed.as_nanos();
            if nanos == 0 {
                return None;
            }
            let rx_delta = current.rx_bytes.checked_sub(prev.rx_bytes)?;
            let tx_delta = current.tx_bytes.checked_sub(prev.tx_bytes)?;
            let rx_rate = ((u128::from(rx_delta) * 1_000_000_000) / nanos)
                .try_into()
                .unwrap_or(u64::MAX);
            let tx_rate = ((u128::from(tx_delta) * 1_000_000_000) / nanos)
                .try_into()
                .unwrap_or(u64::MAX);
            Some((rx_rate, tx_rate))
        });

        self.net_baseline = Some(NetworkBaseline {
            adapter: current.name.clone(),
            rx_bytes: current.rx_bytes,
            tx_bytes: current.tx_bytes,
            at: now,
        });

        if let Some((rx, tx)) = rate {
            let metric = NetworkMetrics {
                status: FieldStatus::Ok,
                adapter: Some(current.name),
                rx_bytes_per_sec: Some(rx),
                tx_bytes_per_sec: Some(tx),
                sampled_at_utc: utc.to_owned(),
            };
            self.last_network = Some((metric.clone(), now));
            metric
        } else {
            NetworkMetrics {
                status: FieldStatus::WarmingUp,
                adapter: Some(current.name),
                rx_bytes_per_sec: None,
                tx_bytes_per_sec: None,
                sampled_at_utc: utc.to_owned(),
            }
        }
    }

    fn evaluate_gpu(&mut self, gpu: RawGpuReading, now: Instant, utc: &str) -> GpuMetrics {
        match gpu {
            RawGpuReading::Available {
                name,
                utilization_percent,
                vram_used_bytes,
                vram_total_bytes,
            } => {
                let metric = GpuMetrics {
                    status: FieldStatus::Ok,
                    support: GpuSupportState::Available,
                    name: Some(name),
                    utilization_percent: Some(utilization_percent.min(100)),
                    vram_used_bytes: Some(vram_used_bytes.min(vram_total_bytes)),
                    vram_total_bytes: Some(vram_total_bytes),
                    sampled_at_utc: utc.to_owned(),
                };
                self.last_gpu = Some((metric.clone(), now));
                metric
            }
            RawGpuReading::UnsupportedHardware => GpuMetrics {
                status: FieldStatus::Unavailable,
                support: GpuSupportState::UnsupportedHardware,
                name: None,
                utilization_percent: None,
                vram_used_bytes: None,
                vram_total_bytes: None,
                sampled_at_utc: utc.to_owned(),
            },
            RawGpuReading::DriverUnavailable => GpuMetrics {
                status: FieldStatus::Unavailable,
                support: GpuSupportState::DriverUnavailable,
                name: None,
                utilization_percent: None,
                vram_used_bytes: None,
                vram_total_bytes: None,
                sampled_at_utc: utc.to_owned(),
            },
            RawGpuReading::TemporarilyUnavailable { name } => {
                if let Some((prev, prev_at)) = &self.last_gpu {
                    if now.saturating_duration_since(*prev_at) > FAST_STALE_THRESHOLD {
                        let mut stale = prev.clone();
                        stale.status = FieldStatus::Stale;
                        stale.support = GpuSupportState::TemporarilyUnavailable;
                        return stale;
                    }
                }
                GpuMetrics {
                    status: FieldStatus::Unavailable,
                    support: GpuSupportState::TemporarilyUnavailable,
                    name,
                    utilization_percent: None,
                    vram_used_bytes: None,
                    vram_total_bytes: None,
                    sampled_at_utc: utc.to_owned(),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeClock {
        now: Instant,
    }

    impl FakeClock {
        fn new() -> Self {
            Self {
                now: Instant::now(),
            }
        }

        fn advance(&mut self, dur: Duration) {
            self.now += dur;
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> Instant {
            self.now
        }

        fn utc_now(&self) -> String {
            "2026-12-23T09:00:00Z".into()
        }
    }

    struct FakeHardware {
        sample: RawSample,
        storage_refreshes: usize,
    }

    impl FakeHardware {
        fn standard() -> Self {
            Self {
                sample: RawSample {
                    cpu_percent: Some(0.0),
                    logical_cores: 20,
                    memory: Some((8 * 1024 * 1024 * 1024, 32 * 1024 * 1024 * 1024)),
                    storage: Some(vec![StorageVolume {
                        name: "C:\\".into(),
                        available_bytes: 50_000_000_000,
                        total_bytes: 500_000_000_000,
                    }]),
                    network: Some(RawNetworkAdapter {
                        name: "Ethernet".into(),
                        rx_bytes: 1_000,
                        tx_bytes: 500,
                    }),
                    gpu: RawGpuReading::Available {
                        name: "NVIDIA GeForce RTX 5060 Ti".into(),
                        utilization_percent: 120,
                        vram_used_bytes: 2_000,
                        vram_total_bytes: 16_000,
                    },
                },
                storage_refreshes: 0,
            }
        }
    }

    impl HardwareSource for FakeHardware {
        fn read(&mut self, refresh_storage: bool) -> RawSample {
            let mut out = self.sample.clone();
            if refresh_storage {
                self.storage_refreshes += 1;
            } else {
                out.storage = None;
            }
            out
        }
    }

    #[test]
    fn warming_up_zero_clamping_and_rates() {
        let mut clock = FakeClock::new();
        let mut hw = FakeHardware::standard();
        let mut sampler = SamplerState::new();

        // First reading: CPU and network are warming_up, storage refreshes once.
        let s1 = sampler.tick(&mut hw, &clock);
        assert_eq!(s1.cpu.status, FieldStatus::WarmingUp);
        assert_eq!(s1.network.status, FieldStatus::WarmingUp);
        assert_eq!(s1.memory.status, FieldStatus::Ok);
        assert_eq!(s1.storage.status, FieldStatus::Ok);
        assert_eq!(s1.gpu.status, FieldStatus::Ok);
        assert_eq!(s1.gpu.utilization_percent, Some(100)); // clamped
        assert_eq!(hw.storage_refreshes, 1);

        // Second reading after 1s: CPU 0% is legitimate Ok(0.0), network computes exact rate.
        clock.advance(Duration::from_secs(1));
        hw.sample.network = Some(RawNetworkAdapter {
            name: "Ethernet".into(),
            rx_bytes: 3_000,
            tx_bytes: 1_500,
        });
        let s2 = sampler.tick(&mut hw, &clock);
        assert_eq!(s2.cpu.status, FieldStatus::Ok);
        assert_eq!(s2.cpu.usage_percent, Some(0.0));
        assert_eq!(s2.network.status, FieldStatus::Ok);
        assert_eq!(s2.network.rx_bytes_per_sec, Some(2_000));
        assert_eq!(s2.network.tx_bytes_per_sec, Some(1_000));
        assert_eq!(hw.storage_refreshes, 1); // 30s cadence not elapsed
    }

    #[test]
    fn handles_counter_rollback_zero_interval_adapter_change_and_sleep() {
        let mut clock = FakeClock::new();
        let mut hw = FakeHardware::standard();
        let mut sampler = SamplerState::new();
        sampler.tick(&mut hw, &clock);

        // Zero elapsed interval -> network resets to warming_up without divide-by-zero.
        let s_zero = sampler.tick(&mut hw, &clock);
        assert_eq!(s_zero.network.status, FieldStatus::WarmingUp);

        // Counter rollback -> warming_up instead of underflow.
        clock.advance(Duration::from_secs(1));
        hw.sample.network = Some(RawNetworkAdapter {
            name: "Ethernet".into(),
            rx_bytes: 100,
            tx_bytes: 50,
        });
        let s_wrap = sampler.tick(&mut hw, &clock);
        assert_eq!(s_wrap.network.status, FieldStatus::WarmingUp);

        // Adapter change -> warming_up.
        clock.advance(Duration::from_secs(1));
        hw.sample.network = Some(RawNetworkAdapter {
            name: "Wi-Fi".into(),
            rx_bytes: 500,
            tx_bytes: 200,
        });
        let s_adapter = sampler.tick(&mut hw, &clock);
        assert_eq!(s_adapter.network.status, FieldStatus::WarmingUp);
        assert_eq!(s_adapter.network.adapter.as_deref(), Some("Wi-Fi"));

        // Sleep jump (>5s) -> both CPU and network reset to warming_up.
        clock.advance(Duration::from_secs(10));
        hw.sample.cpu_percent = Some(55.0);
        let s_sleep = sampler.tick(&mut hw, &clock);
        assert_eq!(s_sleep.cpu.status, FieldStatus::WarmingUp);
        assert_eq!(s_sleep.network.status, FieldStatus::WarmingUp);
    }

    #[test]
    fn tracks_stale_and_gpu_fallback_states_independently() {
        let mut clock = FakeClock::new();
        let mut hw = FakeHardware::standard();
        let mut sampler = SamplerState::new();
        sampler.tick(&mut hw, &clock);
        clock.advance(Duration::from_secs(1));
        sampler.tick(&mut hw, &clock);

        // Fast metrics become unavailable -> stale after 3s; storage stays Ok until 90s.
        clock.advance(Duration::from_secs(4));
        hw.sample.cpu_percent = None;
        hw.sample.memory = None;
        hw.sample.gpu = RawGpuReading::UnsupportedHardware;
        let s_stale = sampler.tick(&mut hw, &clock);
        assert_eq!(s_stale.cpu.status, FieldStatus::Stale);
        assert_eq!(s_stale.memory.status, FieldStatus::Stale);
        assert_eq!(s_stale.storage.status, FieldStatus::Ok);
        assert_eq!(s_stale.gpu.status, FieldStatus::Unavailable);
        assert_eq!(s_stale.gpu.support, GpuSupportState::UnsupportedHardware);

        // Storage refreshes at >=30s.
        clock.advance(Duration::from_secs(30));
        let s_storage = sampler.tick(&mut hw, &clock);
        assert_eq!(s_storage.storage.status, FieldStatus::Ok);
        assert_eq!(hw.storage_refreshes, 2);
    }
}

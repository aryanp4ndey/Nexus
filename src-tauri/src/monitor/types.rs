use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum FieldStatus {
    Ok,
    WarmingUp,
    Stale,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum GpuSupportState {
    Available,
    UnsupportedHardware,
    DriverUnavailable,
    TemporarilyUnavailable,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CpuMetrics {
    pub status: FieldStatus,
    pub usage_percent: Option<f32>,
    pub logical_cores: u32,
    pub sampled_at_utc: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MemoryMetrics {
    pub status: FieldStatus,
    #[cfg_attr(test, ts(type = "number | null"))]
    pub used_bytes: Option<u64>,
    #[cfg_attr(test, ts(type = "number | null"))]
    pub total_bytes: Option<u64>,
    pub sampled_at_utc: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StorageVolume {
    pub name: String,
    #[cfg_attr(test, ts(type = "number"))]
    pub available_bytes: u64,
    #[cfg_attr(test, ts(type = "number"))]
    pub total_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StorageMetrics {
    pub status: FieldStatus,
    pub volumes: Vec<StorageVolume>,
    pub sampled_at_utc: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NetworkMetrics {
    pub status: FieldStatus,
    pub adapter: Option<String>,
    #[cfg_attr(test, ts(type = "number | null"))]
    pub rx_bytes_per_sec: Option<u64>,
    #[cfg_attr(test, ts(type = "number | null"))]
    pub tx_bytes_per_sec: Option<u64>,
    pub sampled_at_utc: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GpuMetrics {
    pub status: FieldStatus,
    pub support: GpuSupportState,
    pub name: Option<String>,
    pub utilization_percent: Option<u32>,
    #[cfg_attr(test, ts(type = "number | null"))]
    pub vram_used_bytes: Option<u64>,
    #[cfg_attr(test, ts(type = "number | null"))]
    pub vram_total_bytes: Option<u64>,
    pub sampled_at_utc: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MetricsSample {
    #[cfg_attr(test, ts(type = "number"))]
    pub sequence: u64,
    pub sampled_at_utc: String,
    pub cpu: CpuMetrics,
    pub memory: MemoryMetrics,
    pub storage: StorageMetrics,
    pub network: NetworkMetrics,
    pub gpu: GpuMetrics,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MetricsSnapshot {
    pub history: Vec<MetricsSample>,
    pub latest: Option<MetricsSample>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionResponse {
    pub subscription_id: String,
    pub snapshot: MetricsSnapshot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MonitorError {
    UnsupportedProtocol,
    Busy,
    Unavailable,
}

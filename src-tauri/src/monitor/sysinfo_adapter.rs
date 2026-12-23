use super::{
    nvml_adapter::NvmlAdapter,
    sampler::{HardwareSource, RawGpuReading, RawNetworkAdapter, RawSample},
    types::StorageVolume,
};
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, Networks, RefreshKind, System};

pub struct SysinfoSource {
    system: Option<System>,
    networks: Option<Networks>,
    disks: Option<Disks>,
    nvml: Option<NvmlAdapter>,
}

impl SysinfoSource {
    pub fn new() -> Self {
        let system = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        )
        .ok();
        let networks = Networks::new_with_refreshed_list().ok();
        let disks = Disks::new_with_refreshed_list().ok();
        let nvml = NvmlAdapter::try_load().ok();
        Self {
            system,
            networks,
            disks,
            nvml,
        }
    }
}

impl HardwareSource for SysinfoSource {
    fn read(&mut self, refresh_storage: bool) -> RawSample {
        let (cpu_percent, logical_cores, memory) = match &mut self.system {
            Some(system) => {
                system.refresh_cpu_usage();
                system.refresh_memory();
                let total_mem = system.total_memory();
                let used_mem = system.used_memory();
                (
                    Some(system.global_cpu_usage()),
                    system.cpus().len() as u32,
                    (total_mem > 0).then_some((used_mem, total_mem)),
                )
            }
            None => (None, 0, None),
        };

        let storage = if refresh_storage {
            self.disks.as_mut().map(|disks| {
                disks.refresh(true);
                disks
                    .iter()
                    .filter(|d| !d.is_removable() && d.total_space() > 0)
                    .map(|d| StorageVolume {
                        name: d.mount_point().to_string_lossy().into_owned(),
                        available_bytes: d.available_space(),
                        total_bytes: d.total_space(),
                    })
                    .collect()
            })
        } else {
            None
        };

        let network = self.networks.as_mut().and_then(|networks| {
            networks.refresh(true);
            networks
                .iter()
                .filter_map(|(name, data)| {
                    let label = name.to_string_lossy();
                    let lower = label.to_ascii_lowercase();
                    (!lower.contains("loopback") && lower != "lo")
                        .then(|| (label.into_owned(), data))
                })
                .max_by_key(|(_, data)| {
                    data.total_received()
                        .saturating_add(data.total_transmitted())
                })
                .map(|(name, data)| RawNetworkAdapter {
                    name,
                    rx_bytes: data.total_received(),
                    tx_bytes: data.total_transmitted(),
                })
        });

        let gpu = match &self.nvml {
            Some(nvml) => nvml.read(),
            None => RawGpuReading::DriverUnavailable,
        };

        RawSample {
            cpu_percent,
            logical_cores,
            memory,
            storage,
            network,
            gpu,
        }
    }
}

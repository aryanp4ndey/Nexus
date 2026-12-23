use serde::Serialize;
use std::{env::consts, process, thread};

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostStatus {
    pub protocol: u8,
    pub version: String,
    pub platform: String,
    pub architecture: String,
    pub parallelism: Option<u32>,
    pub process_id: u32,
    pub debug: bool,
}

pub(crate) fn read_status(protocol: u8) -> HostStatus {
    HostStatus {
        protocol,
        version: env!("CARGO_PKG_VERSION").into(),
        platform: consts::OS.into(),
        architecture: consts::ARCH.into(),
        parallelism: thread::available_parallelism()
            .ok()
            .and_then(|value| value.get().try_into().ok()),
        process_id: process::id(),
        debug: cfg!(debug_assertions),
    }
}

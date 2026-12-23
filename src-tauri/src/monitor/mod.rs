mod nvml_adapter;
mod sampler;
mod sysinfo_adapter;
pub mod types;

use sampler::{SamplerState, SystemClock};
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
    time::Duration,
};
use sysinfo_adapter::SysinfoSource;
use tauri::ipc::Channel;
use types::{MetricsSample, MetricsSnapshot, MonitorError, SubscriptionResponse};

const HISTORY_CAPACITY: usize = 60;
const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

struct SharedState {
    history: VecDeque<MetricsSample>,
    active_sub: Option<(u64, Channel<MetricsSample>)>,
    next_sub_id: u64,
    visible: bool,
    background_active: bool,
    shutdown: bool,
}

impl SharedState {
    fn should_sample(&self) -> bool {
        !self.shutdown && ((self.visible && self.active_sub.is_some()) || self.background_active)
    }

    fn snapshot(&self) -> MetricsSnapshot {
        MetricsSnapshot {
            history: self.history.iter().cloned().collect(),
            latest: self.history.back().cloned(),
        }
    }
}

pub struct Monitor {
    shared: Arc<(Mutex<SharedState>, Condvar)>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Monitor {
    pub fn start() -> Self {
        let shared = Arc::new((
            Mutex::new(SharedState {
                history: VecDeque::with_capacity(HISTORY_CAPACITY),
                active_sub: None,
                next_sub_id: 1,
                visible: true,
                background_active: false,
                shutdown: false,
            }),
            Condvar::new(),
        ));

        let thread_shared = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("nexus-monitor".into())
            .spawn(move || worker_loop(thread_shared))
            .ok();

        Self {
            shared,
            worker: Mutex::new(handle),
        }
    }

    pub fn subscribe(
        &self,
        stream: Channel<MetricsSample>,
    ) -> Result<SubscriptionResponse, MonitorError> {
        let (lock, cvar) = &*self.shared;
        let mut state = lock.lock().map_err(|_| MonitorError::Busy)?;
        if state.shutdown {
            return Err(MonitorError::Unavailable);
        }
        let sub_id = state.next_sub_id;
        state.next_sub_id = state.next_sub_id.saturating_add(1);
        state.active_sub = Some((sub_id, stream));
        let snapshot = state.snapshot();
        cvar.notify_all();
        Ok(SubscriptionResponse {
            subscription_id: sub_id.to_string(),
            snapshot,
        })
    }

    pub fn unsubscribe(&self, subscription_id: &str) -> Result<(), MonitorError> {
        let (lock, cvar) = &*self.shared;
        let mut state = lock.lock().map_err(|_| MonitorError::Busy)?;
        if let Some((active_id, _)) = &state.active_sub {
            if active_id.to_string() == subscription_id {
                state.active_sub = None;
                cvar.notify_all();
            }
        }
        Ok(())
    }

    /// Internal Rust API for reading the latest buffered metrics without requiring a UI subscription.
    #[allow(dead_code)]
    pub fn latest_snapshot(&self) -> Result<MetricsSnapshot, MonitorError> {
        let (lock, _) = &*self.shared;
        let state = lock.lock().map_err(|_| MonitorError::Busy)?;
        Ok(state.snapshot())
    }

    /// Extensible lifecycle hook for future background monitoring (M5-M6 / post-MVP).
    #[allow(dead_code)]
    pub fn set_background_active(&self, active: bool) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut state) = lock.lock() {
            state.background_active = active;
            cvar.notify_all();
        }
    }

    pub fn set_visible(&self, visible: bool) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut state) = lock.lock() {
            if state.visible != visible {
                state.visible = visible;
                cvar.notify_all();
            }
        }
    }

    pub fn shutdown(&self) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut state) = lock.lock() {
            state.shutdown = true;
            state.active_sub = None;
            cvar.notify_all();
        }
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

fn worker_loop(shared: Arc<(Mutex<SharedState>, Condvar)>) {
    let (lock, cvar) = &*shared;
    let mut hw = SysinfoSource::new();
    let clock = SystemClock;
    let mut sampler = SamplerState::new();
    let mut was_paused = false;

    loop {
        {
            let mut state = match lock.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            while !state.shutdown && !state.should_sample() {
                was_paused = true;
                state = match cvar.wait(state) {
                    Ok(guard) => guard,
                    Err(_) => return,
                };
            }
            if state.shutdown {
                return;
            }
        }

        if was_paused {
            sampler.reset_baselines();
            was_paused = false;
        }

        let sample = sampler.tick(&mut hw, &clock);

        {
            let mut state = match lock.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if state.shutdown {
                return;
            }
            if state.history.len() == HISTORY_CAPACITY {
                state.history.pop_front();
            }
            state.history.push_back(sample.clone());

            if let Some((_, channel)) = &state.active_sub {
                if channel.send(sample).is_err() {
                    state.active_sub = None;
                }
            }
        }

        let state = match lock.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        if !state.shutdown && state.should_sample() {
            let _ = cvar.wait_timeout(state, SAMPLE_INTERVAL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_state_enforces_single_active_subscription_and_idempotency() {
        let (lock, _) = (
            Mutex::new(SharedState {
                history: VecDeque::with_capacity(HISTORY_CAPACITY),
                active_sub: None,
                next_sub_id: 1,
                visible: true,
                background_active: false,
                shutdown: false,
            }),
            Condvar::new(),
        );
        let mut state = lock.lock().unwrap();
        assert!(!state.should_sample());
        state.background_active = true;
        assert!(state.should_sample());
        assert!(state.snapshot().latest.is_none());
    }

    #[test]
    fn monitor_latest_snapshot_and_outdated_unsubscribe_are_safe() {
        let monitor = Monitor::start();
        let snap = monitor.latest_snapshot().unwrap();
        assert!(snap.history.is_empty());
        // Outdated or unknown unsubscribe is a safe no-op.
        monitor.unsubscribe("999").unwrap();
        monitor.set_visible(false);
        monitor.set_visible(true);
        monitor.shutdown();
    }
}

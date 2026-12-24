pub mod catalog;
pub mod confirm;
pub mod launcher;
pub mod types;

use crate::storage::{
    types::{AppPolicyValue, AuditEventRecord},
    Storage,
};
use catalog::{TargetResolver, WindowsSystemResolver};
use confirm::{
    close_active_dialog, ConfirmAdapter, ConfirmOutcome, ConfirmPrompt, NativeConfirmDialog,
};
use launcher::{LaunchAdapter, WindowsLauncher};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use types::{
    ActionError, ActionExecutionResult, ActionProposal, AppEntry, CatalogId, ProposalStatus,
};
use windows_sys::Win32::Security::Cryptography::{
    BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};

const APPROVAL_TTL: Duration = Duration::from_secs(30);
const PROMPT_RATE_LIMIT: Duration = Duration::from_secs(2);
const MAX_STORED_PROPOSALS: usize = 32;

fn opaque_id(prefix: &str) -> String {
    let mut bytes = [0u8; 16];
    // SAFETY: BCryptGenRandom fills the 16-byte stack buffer using the OS CSPRNG.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        return format!("{prefix}-{nanos:x}");
    }
    let mut hex = String::with_capacity(prefix.len() + 1 + 32);
    hex.push_str(prefix);
    hex.push('-');
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn utc_string(offset_secs: u64) -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .saturating_add(offset_secs);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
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

struct StoredProposal {
    record: ActionProposal,
    created_at: Instant,
}

struct BrokerState {
    proposals: HashMap<String, StoredProposal>,
    pending_prompt: Option<String>,
    last_prompt_at: Option<Instant>,
}

pub struct ActionBroker {
    resolver: Arc<dyn TargetResolver>,
    launcher: Arc<dyn LaunchAdapter>,
    confirmer: Arc<dyn ConfirmAdapter>,
    state: Mutex<BrokerState>,
    idle_cvar: Condvar,
    active_dialog: Arc<AtomicIsize>,
    audit_blocked: AtomicBool,
    shutting_down: Arc<AtomicBool>,
}

// Keep the slot until the last audit write returns, including early error paths.
struct PromptLease<'a>(&'a ActionBroker);

impl Drop for PromptLease<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.state.lock() {
            state.pending_prompt = None;
            self.0.idle_cvar.notify_all();
        }
    }
}

impl ActionBroker {
    pub fn new() -> Self {
        Self::with_adapters(
            Arc::new(WindowsSystemResolver),
            Arc::new(WindowsLauncher),
            Arc::new(NativeConfirmDialog),
        )
    }

    pub fn with_adapters(
        resolver: Arc<dyn TargetResolver>,
        launcher: Arc<dyn LaunchAdapter>,
        confirmer: Arc<dyn ConfirmAdapter>,
    ) -> Self {
        Self {
            resolver,
            launcher,
            confirmer,
            state: Mutex::new(BrokerState {
                proposals: HashMap::new(),
                pending_prompt: None,
                last_prompt_at: None,
            }),
            idle_cvar: Condvar::new(),
            active_dialog: Arc::new(AtomicIsize::new(0)),
            audit_blocked: AtomicBool::new(false),
            shutting_down: Arc::default(),
        }
    }

    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.state.lock().ok().is_some_and(|g| {
            g.pending_prompt.is_some()
                || g.proposals
                    .values()
                    .any(|p| p.record.status == ProposalStatus::Executing)
        })
    }

    pub fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::Release);
        close_active_dialog(&self.active_dialog);
        if let Ok(mut guard) = self.state.lock() {
            let pending = guard.pending_prompt.clone();
            for (id, entry) in &mut guard.proposals {
                if Some(id) == pending.as_ref() {
                    continue;
                }
                if entry.record.status == ProposalStatus::Pending {
                    entry.record.status = ProposalStatus::Expired;
                }
            }
        }
    }

    pub fn wait_in_flight(&self, deadline: Duration) -> bool {
        self.begin_shutdown();
        let Ok(guard) = self.state.lock() else {
            return false;
        };
        let (guard, timeout) = self
            .idle_cvar
            .wait_timeout_while(guard, deadline, |g| {
                g.pending_prompt.is_some()
                    || g.proposals
                        .values()
                        .any(|p| p.record.status == ProposalStatus::Executing)
            })
            .unwrap_or_else(|e| e.into_inner());
        guard.pending_prompt.is_none() && !timeout.timed_out()
    }

    pub fn list_apps(&self, storage: &Storage) -> Result<Vec<AppEntry>, ActionError> {
        let mut out = Vec::with_capacity(CatalogId::ALL.len());
        for id in CatalogId::ALL {
            let policy = storage
                .get_app_policy(id.as_str())
                .map_err(|_| ActionError::StorageFailed)?;
            let available = self.resolver.resolve(id).is_ok();
            out.push(AppEntry {
                id,
                name: id.display_name().into(),
                description: id.description().into(),
                policy,
                available,
            });
        }
        Ok(out)
    }

    pub fn set_policy(
        &self,
        storage: &Storage,
        id: CatalogId,
        policy: AppPolicyValue,
        owner_hwnd: isize,
    ) -> Result<Vec<AppEntry>, ActionError> {
        let _workflow = storage.workflow().map_err(|_| ActionError::Busy)?;
        let lease;
        let mut guard = self.state.lock().map_err(|_| ActionError::Busy)?;
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(ActionError::Busy);
        }
        let req_id = opaque_id("pol");
        if policy == AppPolicyValue::Ask {
            if guard.pending_prompt.is_some() {
                return Err(ActionError::Busy);
            }
            if guard
                .last_prompt_at
                .is_some_and(|t| t.elapsed() < PROMPT_RATE_LIMIT)
            {
                return Err(ActionError::RateLimited);
            }
            let started = Instant::now();
            guard.pending_prompt = Some(req_id.clone());
            guard.last_prompt_at = Some(started);
            lease = Some(PromptLease(self));
            drop(guard);
            let result = self.confirmer.confirm(ConfirmPrompt {
                catalog_id: id,
                app_name: id.display_name().into(),
                resolved_path: String::new(),
                reenable: true,
                owner_hwnd,
                timeout_ms: 30_000,
                active_dialog: self.active_dialog.clone(),
                shutting_down: self.shutting_down.clone(),
            });
            guard = self.state.lock().map_err(|_| ActionError::Busy)?;
            if result != ConfirmOutcome::Approved
                || started.elapsed() >= APPROVAL_TTL
                || self.shutting_down.load(Ordering::Acquire)
            {
                return Err(ActionError::Denied);
            }
        } else {
            lease = None;
        }
        storage
            .set_app_policy(
                id.as_str(),
                policy,
                AuditEventRecord {
                    id: opaque_id("aud"),
                    request_id: req_id,
                    created_at_utc: utc_string(0),
                    source: "settings".into(),
                    action: "policy_update".into(),
                    catalog_id: Some(id.as_str().into()),
                    stage: "committed".into(),
                    result_code: policy.as_str().into(),
                },
            )
            .map_err(|_| ActionError::StorageFailed)?;
        drop(guard);
        drop(lease);
        self.list_apps(storage)
    }

    pub fn register_proposal(
        &self,
        storage: &Storage,
        id: CatalogId,
        thread_id: &str,
        request_id: &str,
        source: &str,
    ) -> Result<ActionProposal, ActionError> {
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(ActionError::Busy);
        }
        let created_at = Instant::now();
        let proposal_id = opaque_id("prop");
        let record = ActionProposal {
            proposal_id: proposal_id.clone(),
            catalog_id: id,
            app_name: id.display_name().into(),
            action_label: format!("Launch {}", id.display_name()),
            thread_id: thread_id.to_owned(),
            request_id: request_id.to_owned(),
            created_at_utc: utc_string(0),
            expires_at_utc: utc_string(APPROVAL_TTL.as_secs()),
            status: ProposalStatus::Pending,
        };

        storage
            .append_audit(AuditEventRecord {
                id: opaque_id("aud"),
                request_id: proposal_id.clone(),
                created_at_utc: record.created_at_utc.clone(),
                source: source.to_owned(),
                action: "launch_app".into(),
                catalog_id: Some(id.as_str().into()),
                stage: "proposed".into(),
                result_code: "pending".into(),
            })
            .map_err(|_| ActionError::StorageFailed)?;

        let mut guard = self.state.lock().map_err(|_| ActionError::Busy)?;
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(ActionError::Busy);
        }
        if guard.proposals.len() >= MAX_STORED_PROPOSALS {
            let pending = guard.pending_prompt.clone();
            let expired_keys: Vec<String> = guard
                .proposals
                .iter()
                .filter(|(key, _)| Some(*key) != pending.as_ref())
                .filter(|(_, p)| {
                    p.record.status != ProposalStatus::Pending
                        || p.created_at.elapsed() > APPROVAL_TTL
                })
                .map(|(k, _)| k.clone())
                .collect();
            for k in expired_keys {
                guard.proposals.remove(&k);
            }
            if guard.proposals.len() >= MAX_STORED_PROPOSALS {
                if let Some(oldest) = guard
                    .proposals
                    .keys()
                    .find(|key| Some(*key) != pending.as_ref())
                    .cloned()
                {
                    guard.proposals.remove(&oldest);
                }
            }
        }
        guard.proposals.insert(
            proposal_id,
            StoredProposal {
                record: record.clone(),
                created_at,
            },
        );
        Ok(record)
    }

    pub fn deny_proposal(
        &self,
        storage: &Storage,
        proposal_id: &str,
    ) -> Result<ActionExecutionResult, ActionError> {
        let _workflow = storage.workflow().map_err(|_| ActionError::Busy)?;
        let mut guard = self.state.lock().map_err(|_| ActionError::Busy)?;
        let entry = guard
            .proposals
            .get_mut(proposal_id)
            .ok_or(ActionError::ProposalNotFound)?;
        if entry.record.status != ProposalStatus::Pending {
            return Err(ActionError::ProposalNotFound);
        }
        entry.record.status = ProposalStatus::Denied;
        let catalog_id = entry.record.catalog_id;
        drop(guard);

        storage
            .append_audit(AuditEventRecord {
                id: opaque_id("aud"),
                request_id: proposal_id.to_owned(),
                created_at_utc: utc_string(0),
                source: "workspace".into(),
                action: "launch_app".into(),
                catalog_id: Some(catalog_id.as_str().into()),
                stage: "denied".into(),
                result_code: "user_denied".into(),
            })
            .map_err(|_| ActionError::StorageFailed)?;

        Ok(ActionExecutionResult {
            proposal_id: proposal_id.to_owned(),
            status: ProposalStatus::Denied,
            message: format!("Denied launching {}.", catalog_id.display_name()),
        })
    }

    pub fn request_launch(
        &self,
        storage: &Storage,
        proposal_id: &str,
        owner_hwnd: isize,
    ) -> Result<ActionExecutionResult, ActionError> {
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(ActionError::Busy);
        }
        let _workflow = storage.workflow().map_err(|_| ActionError::Busy)?;
        if self.audit_blocked.load(Ordering::Acquire) {
            return Err(ActionError::AuditUncertain);
        }

        let _lease;
        let (catalog_id, resolved_initial, timeout_ms) = {
            let mut guard = self.state.lock().map_err(|_| ActionError::Busy)?;
            if guard.pending_prompt.is_some() || self.shutting_down.load(Ordering::Acquire) {
                return Err(ActionError::Busy);
            }

            if self.audit_blocked.load(Ordering::Acquire) {
                return Err(ActionError::AuditUncertain);
            }
            guard.pending_prompt = Some(proposal_id.to_owned());
            _lease = PromptLease(self);
            let rate_limited = guard
                .last_prompt_at
                .is_some_and(|t| t.elapsed() < PROMPT_RATE_LIMIT);
            let entry = guard
                .proposals
                .get_mut(proposal_id)
                .ok_or(ActionError::ProposalNotFound)?;
            if entry.record.status != ProposalStatus::Pending {
                return Err(ActionError::ProposalNotFound);
            }
            let elapsed = entry.created_at.elapsed();
            if elapsed >= APPROVAL_TTL {
                entry.record.status = ProposalStatus::Expired;
                let cid = entry.record.catalog_id;
                drop(guard);
                storage
                    .append_audit(AuditEventRecord {
                        id: opaque_id("aud"),
                        request_id: proposal_id.to_owned(),
                        created_at_utc: utc_string(0),
                        source: "workspace".into(),
                        action: "launch_app".into(),
                        catalog_id: Some(cid.as_str().into()),
                        stage: "expired".into(),
                        result_code: "ttl_elapsed".into(),
                    })
                    .map_err(|_| ActionError::StorageFailed)?;
                return Err(ActionError::ProposalExpired);
            }

            let cid = entry.record.catalog_id;
            let policy = storage
                .get_app_policy(cid.as_str())
                .map_err(|_| ActionError::StorageFailed)?;
            if policy == AppPolicyValue::Disabled {
                entry.record.status = ProposalStatus::Denied;
                drop(guard);
                storage
                    .append_audit(AuditEventRecord {
                        id: opaque_id("aud"),
                        request_id: proposal_id.to_owned(),
                        created_at_utc: utc_string(0),
                        source: "workspace".into(),
                        action: "launch_app".into(),
                        catalog_id: Some(cid.as_str().into()),
                        stage: "denied".into(),
                        result_code: "policy_disabled".into(),
                    })
                    .map_err(|_| ActionError::StorageFailed)?;
                return Err(ActionError::Disabled);
            }

            if rate_limited {
                return Err(ActionError::RateLimited);
            }

            let created_at = entry.created_at;
            let resolved = match self.resolver.resolve(cid) {
                Ok(r) => r,
                Err(e) => {
                    entry.record.status = ProposalStatus::Failed;
                    drop(guard);
                    storage
                        .append_audit(AuditEventRecord {
                            id: opaque_id("aud"),
                            request_id: proposal_id.to_owned(),
                            created_at_utc: utc_string(0),
                            source: "workspace".into(),
                            action: "launch_app".into(),
                            catalog_id: Some(cid.as_str().into()),
                            stage: "failed".into(),
                            result_code: "target_unavailable".into(),
                        })
                        .map_err(|_| ActionError::StorageFailed)?;
                    return Err(e);
                }
            };

            guard.last_prompt_at = Some(Instant::now());
            let entry_elapsed = created_at.elapsed();
            let rem_ms = APPROVAL_TTL
                .saturating_sub(entry_elapsed)
                .as_millis()
                .clamp(1, 30_000) as u32;
            (cid, resolved, rem_ms)
        };

        // Native confirmation outside mutex and outside any SQLite transaction.
        let outcome = self.confirmer.confirm(ConfirmPrompt {
            catalog_id,
            app_name: catalog_id.display_name().into(),
            reenable: false,
            resolved_path: resolved_initial.path.display().to_string(),
            owner_hwnd,
            timeout_ms,
            shutting_down: self.shutting_down.clone(),
            active_dialog: Arc::clone(&self.active_dialog),
        });

        // Reacquire lock to revalidate expiry, policy, and target atomically before dispatch.
        let mut guard = self.state.lock().map_err(|_| ActionError::Busy)?;
        let outcome = if self.shutting_down.load(Ordering::Acquire) {
            ConfirmOutcome::OwnerUnavailable
        } else {
            outcome
        };

        let entry = guard
            .proposals
            .get_mut(proposal_id)
            .ok_or(ActionError::ProposalNotFound)?;
        if entry.record.status != ProposalStatus::Pending {
            return Err(ActionError::ProposalNotFound);
        }

        if outcome != ConfirmOutcome::Approved {
            let (status, stage, code, err) = match outcome {
                ConfirmOutcome::Expired => (
                    ProposalStatus::Expired,
                    "expired",
                    "dialog_expired",
                    ActionError::ProposalExpired,
                ),
                ConfirmOutcome::OwnerUnavailable => (
                    ProposalStatus::Denied,
                    "denied",
                    "owner_unavailable",
                    ActionError::ConfirmationUnavailable,
                ),
                _ => (
                    ProposalStatus::Denied,
                    "denied",
                    "user_declined",
                    ActionError::Denied,
                ),
            };
            entry.record.status = status;
            drop(guard);
            storage
                .append_audit(AuditEventRecord {
                    id: opaque_id("aud"),
                    request_id: proposal_id.to_owned(),
                    created_at_utc: utc_string(0),
                    source: "native_dialog".into(),
                    action: "launch_app".into(),
                    catalog_id: Some(catalog_id.as_str().into()),
                    stage: stage.into(),
                    result_code: code.into(),
                })
                .map_err(|_| ActionError::StorageFailed)?;
            return Err(err);
        }

        if entry.created_at.elapsed() >= APPROVAL_TTL {
            entry.record.status = ProposalStatus::Expired;
            drop(guard);
            storage
                .append_audit(AuditEventRecord {
                    id: opaque_id("aud"),
                    request_id: proposal_id.to_owned(),
                    created_at_utc: utc_string(0),
                    source: "native_dialog".into(),
                    action: "launch_app".into(),
                    catalog_id: Some(catalog_id.as_str().into()),
                    stage: "expired".into(),
                    result_code: "late_approval_rejected".into(),
                })
                .map_err(|_| ActionError::StorageFailed)?;
            return Err(ActionError::ProposalExpired);
        }

        let policy_now = storage
            .get_app_policy(catalog_id.as_str())
            .map_err(|_| ActionError::StorageFailed)?;
        if policy_now == AppPolicyValue::Disabled {
            entry.record.status = ProposalStatus::Denied;
            drop(guard);
            storage
                .append_audit(AuditEventRecord {
                    id: opaque_id("aud"),
                    request_id: proposal_id.to_owned(),
                    created_at_utc: utc_string(0),
                    source: "broker".into(),
                    action: "launch_app".into(),
                    catalog_id: Some(catalog_id.as_str().into()),
                    stage: "denied".into(),
                    result_code: "policy_changed_while_prompt_open".into(),
                })
                .map_err(|_| ActionError::StorageFailed)?;
            return Err(ActionError::Disabled);
        }

        let resolved_now = match self.resolver.resolve(catalog_id) {
            Ok(r) => r,
            Err(e) => {
                entry.record.status = ProposalStatus::Failed;
                drop(guard);
                storage
                    .append_audit(AuditEventRecord {
                        id: opaque_id("aud"),
                        request_id: proposal_id.to_owned(),
                        created_at_utc: utc_string(0),
                        source: "broker".into(),
                        action: "launch_app".into(),
                        catalog_id: Some(catalog_id.as_str().into()),
                        stage: "failed".into(),
                        result_code: "target_revalidation_failed".into(),
                    })
                    .map_err(|_| ActionError::StorageFailed)?;
                return Err(e);
            }
        };

        if resolved_now.path != resolved_initial.path {
            entry.record.status = ProposalStatus::Failed;
            storage
                .append_audit(AuditEventRecord {
                    id: opaque_id("aud"),
                    request_id: proposal_id.to_owned(),
                    created_at_utc: utc_string(0),
                    source: "broker".into(),
                    action: "launch_app".into(),
                    catalog_id: Some(catalog_id.as_str().into()),
                    stage: "failed".into(),
                    result_code: "target_changed".into(),
                })
                .map_err(|_| ActionError::StorageFailed)?;
            return Err(ActionError::ConfirmationUnavailable);
        }
        // Fail closed: commit pre-dispatch audit intent BEFORE spawning the Windows process.
        if storage
            .append_audit(AuditEventRecord {
                id: opaque_id("aud"),
                request_id: proposal_id.to_owned(),
                created_at_utc: utc_string(0),
                source: "native_dialog".into(),
                action: "launch_app".into(),
                catalog_id: Some(catalog_id.as_str().into()),
                stage: "executing".into(),
                result_code: "approved_once".into(),
            })
            .is_err()
        {
            entry.record.status = ProposalStatus::Failed;
            return Err(ActionError::StorageFailed);
        }

        // Consume single-use approval before dispatch.
        entry.record.status = ProposalStatus::Executing;
        let launch_res = if self.shutting_down.load(Ordering::Acquire)
            || entry.created_at.elapsed() >= APPROVAL_TTL
        {
            Err(ActionError::ProposalExpired)
        } else {
            self.launcher.launch(&resolved_now)
        };
        drop(guard);

        let (final_status, stage, result_code, msg) = match &launch_res {
            Ok(()) => (
                ProposalStatus::Dispatched,
                "dispatched",
                "spawn_accepted",
                format!("Launch dispatched for {}.", catalog_id.display_name()),
            ),
            Err(ActionError::ProposalExpired) => (
                ProposalStatus::Expired,
                "expired",
                "approval_invalidated",
                String::new(),
            ),
            Err(_) => (
                ProposalStatus::Failed,
                "failed",
                "spawn_failed",
                format!("Failed to launch {}.", catalog_id.display_name()),
            ),
        };

        if let Ok(mut guard) = self.state.lock() {
            if let Some(entry) = guard.proposals.get_mut(proposal_id) {
                entry.record.status = final_status;
            }
        }

        if storage
            .append_audit(AuditEventRecord {
                id: opaque_id("aud"),
                request_id: proposal_id.to_owned(),
                created_at_utc: utc_string(0),
                source: "launcher".into(),
                action: "launch_app".into(),
                catalog_id: Some(catalog_id.as_str().into()),
                stage: stage.into(),
                result_code: result_code.into(),
            })
            .is_err()
        {
            self.audit_blocked.store(true, Ordering::Release);
            return Err(ActionError::AuditUncertain);
        }

        launch_res?;

        Ok(ActionExecutionResult {
            proposal_id: proposal_id.to_owned(),
            status: final_status,
            message: msg,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use catalog::ResolvedTarget;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct FakeResolver {
        fail: bool,
    }

    impl TargetResolver for FakeResolver {
        fn resolve(&self, id: CatalogId) -> Result<ResolvedTarget, ActionError> {
            if self.fail {
                return Err(ActionError::TargetUnavailable);
            }
            Ok(ResolvedTarget {
                id,
                path: PathBuf::from(format!("C:\\Windows\\System32\\{}.exe", id.as_str())),
            })
        }
    }

    struct RecordingLauncher {
        calls: AtomicUsize,
        fail: bool,
    }

    impl RecordingLauncher {
        fn new(fail: bool) -> Self {
            Self {
                calls: AtomicUsize::new(0),
                fail,
            }
        }
        fn count(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl LaunchAdapter for RecordingLauncher {
        fn launch(&self, _target: &ResolvedTarget) -> Result<(), ActionError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                Err(ActionError::DispatchFailed)
            } else {
                Ok(())
            }
        }
    }

    struct ScriptedConfirm {
        outcome: ConfirmOutcome,
    }

    impl ConfirmAdapter for ScriptedConfirm {
        fn confirm(&self, _prompt: ConfirmPrompt) -> ConfirmOutcome {
            self.outcome
        }
    }

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("nexus-m7-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("nexus.db")
    }

    fn temp_storage(tag: &str) -> Arc<Storage> {
        Arc::new(Storage::open_at(temp_path(tag)))
    }

    #[test]
    fn t7_matrix_denials_replay_policy_race_and_single_dispatch() {
        let storage = temp_storage("matrix");
        let launcher = Arc::new(RecordingLauncher::new(false));
        let broker = ActionBroker::with_adapters(
            Arc::new(FakeResolver { fail: false }),
            Arc::clone(&launcher) as Arc<dyn LaunchAdapter>,
            Arc::new(ScriptedConfirm {
                outcome: ConfirmOutcome::Denied,
            }),
        );

        // 1. Unknown catalog ID rejected at parse boundary.
        assert!(CatalogId::parse("powershell.exe").is_none());

        // 2. Denied native prompt -> 0 launches.
        let p1 = broker
            .register_proposal(&storage, CatalogId::Calculator, "t1", "r1", "assistant")
            .unwrap();
        assert_eq!(
            broker.request_launch(&storage, &p1.proposal_id, 1),
            Err(ActionError::Denied)
        );
        assert_eq!(launcher.count(), 0);

        // 3. Disabled target -> 0 launches without prompting.
        broker
            .set_policy(&storage, CatalogId::Notepad, AppPolicyValue::Disabled, 1)
            .unwrap();
        let p2 = broker
            .register_proposal(&storage, CatalogId::Notepad, "t1", "r2", "assistant")
            .unwrap();
        assert_eq!(
            broker.request_launch(&storage, &p2.proposal_id, 1),
            Err(ActionError::Disabled)
        );
        assert_eq!(launcher.count(), 0);

        // 4. Approved launch -> exactly 1 dispatch; replay -> 0 additional dispatches.
        let broker_ok = ActionBroker::with_adapters(
            Arc::new(FakeResolver { fail: false }),
            Arc::clone(&launcher) as Arc<dyn LaunchAdapter>,
            Arc::new(ScriptedConfirm {
                outcome: ConfirmOutcome::Approved,
            }),
        );
        let p3 = broker_ok
            .register_proposal(&storage, CatalogId::Calculator, "t1", "r3", "assistant")
            .unwrap();
        let res = broker_ok
            .request_launch(&storage, &p3.proposal_id, 1)
            .unwrap();
        assert_eq!(res.status, ProposalStatus::Dispatched);
        assert_eq!(launcher.count(), 1);
        assert_eq!(
            broker_ok.request_launch(&storage, &p3.proposal_id, 1),
            Err(ActionError::ProposalNotFound)
        );
        assert_eq!(launcher.count(), 1);
    }

    #[test]
    fn t7_matrix_policy_change_while_open_and_spawn_failure() {
        struct RaceConfirm {
            storage: Arc<Storage>,
        }
        impl ConfirmAdapter for RaceConfirm {
            fn confirm(&self, _prompt: ConfirmPrompt) -> ConfirmOutcome {
                self.storage
                    .set_app_policy(
                        "calculator",
                        AppPolicyValue::Disabled,
                        AuditEventRecord {
                            id: "test-policy".into(),
                            request_id: "policy".into(),
                            created_at_utc: utc_string(0),
                            source: "settings".into(),
                            action: "policy_update".into(),
                            catalog_id: Some("calculator".into()),
                            stage: "committed".into(),
                            result_code: "disabled".into(),
                        },
                    )
                    .unwrap();
                ConfirmOutcome::Approved
            }
        }

        let storage = temp_storage("race");
        let launcher = Arc::new(RecordingLauncher::new(false));
        let broker = ActionBroker::with_adapters(
            Arc::new(FakeResolver { fail: false }),
            Arc::clone(&launcher) as Arc<dyn LaunchAdapter>,
            Arc::new(RaceConfirm {
                storage: Arc::clone(&storage),
            }),
        );
        let p = broker
            .register_proposal(&storage, CatalogId::Calculator, "t1", "r1", "assistant")
            .unwrap();
        assert_eq!(
            broker.request_launch(&storage, &p.proposal_id, 1),
            Err(ActionError::Disabled)
        );
        assert_eq!(launcher.count(), 0);

        // Spawn failure -> 1 attempt, no retry.
        let fail_launcher = Arc::new(RecordingLauncher::new(true));
        let fail_broker = ActionBroker::with_adapters(
            Arc::new(FakeResolver { fail: false }),
            Arc::clone(&fail_launcher) as Arc<dyn LaunchAdapter>,
            Arc::new(ScriptedConfirm {
                outcome: ConfirmOutcome::Approved,
            }),
        );
        let p2 = fail_broker
            .register_proposal(&storage, CatalogId::Notepad, "t1", "r2", "assistant")
            .unwrap();
        assert_eq!(
            fail_broker.request_launch(&storage, &p2.proposal_id, 1),
            Err(ActionError::DispatchFailed)
        );
        assert_eq!(fail_launcher.count(), 1);
    }

    #[test]
    fn idempotent_crash_reconciliation_marks_unknown_outcome_once() {
        let path = temp_path("crash");
        let storage = Storage::open_at(path.clone());
        storage
            .append_audit(AuditEventRecord {
                id: "aud-exec-1".into(),
                request_id: "prop-crash-1".into(),
                created_at_utc: "2026-12-23T10:00:00Z".into(),
                source: "native_dialog".into(),
                action: "launch_app".into(),
                catalog_id: Some("notepad".into()),
                stage: "executing".into(),
                result_code: "approved_once".into(),
            })
            .unwrap();
        storage.shutdown().unwrap();

        for _ in 0..2 {
            let reopened = Storage::open_at(path.clone());
            let events = reopened.list_audit(10, 0).unwrap().events;
            assert_eq!(events.len(), 2);
            assert_eq!(
                events
                    .iter()
                    .filter(|e| e.stage == "unknown_outcome" && e.request_id == "prop-crash-1")
                    .count(),
                1
            );
            reopened.shutdown().unwrap();
        }
    }

    #[test]
    fn failed_audit_writes_block_dispatch_or_latch_uncertain_outcome() {
        for (stage, expected, count) in [
            ("executing", ActionError::StorageFailed, 0),
            ("dispatched", ActionError::AuditUncertain, 1),
        ] {
            let path = temp_path(stage);
            let storage = Storage::open_at(path.clone());
            storage.status().unwrap();
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch(&format!("CREATE TRIGGER fail_audit BEFORE INSERT ON audit_events WHEN NEW.stage='{stage}' BEGIN SELECT RAISE(ABORT,'test'); END;")).unwrap();
            let launcher = Arc::new(RecordingLauncher::new(false));
            let broker = ActionBroker::with_adapters(
                Arc::new(FakeResolver { fail: false }),
                launcher.clone(),
                Arc::new(ScriptedConfirm {
                    outcome: ConfirmOutcome::Approved,
                }),
            );
            let p = broker
                .register_proposal(&storage, CatalogId::Calculator, "t", "r", "assistant")
                .unwrap();
            assert_eq!(
                broker.request_launch(&storage, &p.proposal_id, 1),
                Err(expected)
            );
            if count == 1 {
                let another = broker
                    .register_proposal(&storage, CatalogId::Notepad, "t", "r2", "assistant")
                    .unwrap();
                assert_eq!(
                    broker.request_launch(&storage, &another.proposal_id, 1),
                    Err(ActionError::AuditUncertain)
                );
            }
            assert_eq!(launcher.count(), count);
            storage.shutdown().unwrap();
        }
    }

    #[test]
    fn t7_matrix_expiry_rate_limit_and_pre_dispatch_audit_failure() {
        let storage = temp_storage("expiry");
        let launcher = Arc::new(RecordingLauncher::new(false));
        let broker = ActionBroker::with_adapters(
            Arc::new(FakeResolver { fail: false }),
            Arc::clone(&launcher) as Arc<dyn LaunchAdapter>,
            Arc::new(ScriptedConfirm {
                outcome: ConfirmOutcome::Expired,
            }),
        );

        let p1 = broker
            .register_proposal(&storage, CatalogId::Calculator, "t1", "r1", "assistant")
            .unwrap();
        assert_eq!(
            broker.request_launch(&storage, &p1.proposal_id, 1),
            Err(ActionError::ProposalExpired)
        );
        assert_eq!(launcher.count(), 0);

        // Immediate second prompt within 2s is rate-limited.
        let p2 = broker
            .register_proposal(&storage, CatalogId::Calculator, "t1", "r2", "assistant")
            .unwrap();
        assert_eq!(
            broker.request_launch(&storage, &p2.proposal_id, 1),
            Err(ActionError::RateLimited)
        );
        assert_eq!(launcher.count(), 0);

        // Pre-dispatch audit failure (storage shut down) -> 0 launches.
        let broker2 = ActionBroker::with_adapters(
            Arc::new(FakeResolver { fail: false }),
            Arc::clone(&launcher) as Arc<dyn LaunchAdapter>,
            Arc::new(ScriptedConfirm {
                outcome: ConfirmOutcome::Approved,
            }),
        );
        let p3 = broker2
            .register_proposal(&storage, CatalogId::Notepad, "t1", "r3", "assistant")
            .unwrap();
        storage.shutdown().unwrap();
        assert_eq!(
            broker2.request_launch(&storage, &p3.proposal_id, 1),
            Err(ActionError::StorageFailed)
        );
        assert_eq!(launcher.count(), 0);
    }

    #[test]
    fn reenable_requires_native_approval_and_never_launches() {
        let storage = temp_storage("policy");
        let launcher = Arc::new(RecordingLauncher::new(false));
        let create = |outcome| {
            ActionBroker::with_adapters(
                Arc::new(FakeResolver { fail: false }),
                launcher.clone(),
                Arc::new(ScriptedConfirm { outcome }),
            )
        };
        let denied = create(ConfirmOutcome::Denied);
        denied
            .set_policy(&storage, CatalogId::Calculator, AppPolicyValue::Disabled, 1)
            .unwrap();
        assert_eq!(
            denied.set_policy(&storage, CatalogId::Calculator, AppPolicyValue::Ask, 1),
            Err(ActionError::Denied)
        );
        assert_eq!(
            storage.get_app_policy("calculator").unwrap(),
            AppPolicyValue::Disabled
        );
        create(ConfirmOutcome::Approved)
            .set_policy(&storage, CatalogId::Calculator, AppPolicyValue::Ask, 1)
            .unwrap();
        assert_eq!(
            storage.get_app_policy("calculator").unwrap(),
            AppPolicyValue::Ask
        );
        assert_eq!(launcher.count(), 0);
        storage.shutdown().unwrap();
    }

    #[test]
    fn shutdown_drains_pending_denial_before_close_and_blocks_restore() {
        struct Pause(Arc<std::sync::Barrier>);
        impl ConfirmAdapter for Pause {
            fn confirm(&self, _: ConfirmPrompt) -> ConfirmOutcome {
                self.0.wait();
                self.0.wait();
                ConfirmOutcome::Approved
            }
        }
        let storage = temp_storage("pending");
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let launcher = Arc::new(RecordingLauncher::new(false));
        let broker = ActionBroker::with_adapters(
            Arc::new(FakeResolver { fail: false }),
            launcher.clone(),
            Arc::new(Pause(barrier.clone())),
        );
        let p = broker
            .register_proposal(&storage, CatalogId::Calculator, "t", "r", "assistant")
            .unwrap();
        std::thread::scope(|scope| {
            let pending = scope.spawn(|| broker.request_launch(&storage, &p.proposal_id, 1));
            barrier.wait();
            let restore = storage.restore_backup("unused.db".into());
            let premature = broker.wait_in_flight(Duration::from_millis(10));
            barrier.wait();
            assert_eq!(restore, Err(crate::storage::types::StorageError::Busy));
            assert!(!premature);
            assert!(broker.wait_in_flight(Duration::from_secs(2)));
            let events = storage.list_audit(2, 0).unwrap().events;
            assert_eq!(events[0].stage, "denied");
            assert_eq!(events[1].stage, "proposed");
            assert_eq!(
                pending.join().unwrap(),
                Err(ActionError::ConfirmationUnavailable)
            );
        });
        assert_eq!(launcher.count(), 0);
        storage.shutdown().unwrap();
    }

    #[test]
    fn begin_shutdown_rejects_new_proposals_and_waits_for_idle() {
        let storage = temp_storage("shutdown");
        let launcher = Arc::new(RecordingLauncher::new(false));
        let broker = ActionBroker::with_adapters(
            Arc::new(FakeResolver { fail: false }),
            Arc::clone(&launcher) as Arc<dyn LaunchAdapter>,
            Arc::new(ScriptedConfirm {
                outcome: ConfirmOutcome::Approved,
            }),
        );
        let prop = broker
            .register_proposal(&storage, CatalogId::Calculator, "t1", "r1", "assistant")
            .unwrap();

        assert!(!broker.is_busy());
        assert!(broker.wait_in_flight(Duration::from_millis(50)));
        assert_eq!(
            broker.register_proposal(&storage, CatalogId::Notepad, "t1", "r2", "assistant"),
            Err(ActionError::Busy)
        );
        assert_eq!(
            broker.request_launch(&storage, &prop.proposal_id, 1),
            Err(ActionError::Busy)
        );
        assert_eq!(launcher.count(), 0);
    }
}

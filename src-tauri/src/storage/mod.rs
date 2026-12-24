pub mod migrations;
pub mod repositories;
pub mod types;

use migrations::{
    apply_migrations, check_integrity, map_sqlite_error, reconcile_incomplete_executions,
    recover_interrupted_messages, CURRENT_SCHEMA_VERSION,
};
use rusqlite::{backup::Backup, Connection, OpenFlags};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, SyncSender, TrySendError},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use types::{
    AppPolicyValue, AuditEventRecord, AuditPage, BackupSummary, MessageStatus, PreferenceKey,
    PreferencesSnapshot, StorageError, StorageHealth, StorageStatus, ThreadDetail, ThreadPage,
    ThreadSummary,
};

const QUEUE_CAPACITY: usize = 64;
const SHUTDOWN_DEADLINE: Duration = Duration::from_secs(3);

enum Command {
    GetStatus(SyncSender<Result<StorageStatus, StorageError>>),
    GetPreferences(SyncSender<Result<PreferencesSnapshot, StorageError>>),
    SetPreference {
        key: PreferenceKey,
        value_json: String,
        reply: SyncSender<Result<PreferencesSnapshot, StorageError>>,
    },
    ListAudit {
        limit: u32,
        offset: u32,
        reply: SyncSender<Result<AuditPage, StorageError>>,
    },
    AppendAudit {
        event: AuditEventRecord,
        reply: SyncSender<Result<(), StorageError>>,
    },
    ListThreads {
        limit: u32,
        offset: u32,
        reply: SyncSender<Result<ThreadPage, StorageError>>,
    },
    ReadThread {
        id: String,
        reply: SyncSender<Result<ThreadDetail, StorageError>>,
    },
    DeleteThread {
        id: String,
        reply: SyncSender<Result<bool, StorageError>>,
    },
    RenameThread {
        id: String,
        title: String,
        reply: SyncSender<Result<ThreadSummary, StorageError>>,
    },
    CreateBackup(SyncSender<Result<BackupSummary, StorageError>>),
    RestoreBackup {
        name: String,
        reply: SyncSender<Result<StorageStatus, StorageError>>,
    },
    StartChatTurn {
        thread_id: String,
        thread_title: String,
        user_message_id: String,
        user_content: String,
        assistant_message_id: String,
        model: String,
        reply: SyncSender<Result<(), StorageError>>,
    },
    UpdateChatMessage {
        message_id: String,
        content: String,
        status: MessageStatus,
        reply: SyncSender<Result<(), StorageError>>,
    },
    GetAppPolicy {
        catalog_id: String,
        reply: SyncSender<Result<AppPolicyValue, StorageError>>,
    },
    SetAppPolicy {
        catalog_id: String,
        policy: AppPolicyValue,
        audit: AuditEventRecord,
        reply: SyncSender<Result<(), StorageError>>,
    },
}

pub struct Storage {
    // Held across multi-command workflows, including their terminal writes.
    workflows: Arc<tokio::sync::RwLock<()>>,
    sender: Mutex<Option<SyncSender<Command>>>,
    done: Arc<(Mutex<bool>, Condvar)>,
}

impl Storage {
    pub fn open_at(db_path: PathBuf) -> Self {
        let (sender, receiver) = mpsc::sync_channel::<Command>(QUEUE_CAPACITY);
        let done = Arc::new((Mutex::new(false), Condvar::new()));
        let done_worker = Arc::clone(&done);

        let _ = thread::Builder::new()
            .name("nexus-storage".into())
            .spawn(move || {
                worker_main(db_path, receiver);
                let (lock, cvar) = &*done_worker;
                if let Ok(mut finished) = lock.lock() {
                    *finished = true;
                    cvar.notify_all();
                }
            });

        Self {
            workflows: Arc::default(),
            sender: Mutex::new(Some(sender)),
            done,
        }
    }

    fn call<T>(
        &self,
        build: impl FnOnce(SyncSender<Result<T, StorageError>>) -> Command,
    ) -> Result<T, StorageError> {
        let (tx, rx) = mpsc::sync_channel(1);
        let sent = {
            let slot = self.sender.lock().map_err(|_| StorageError::Unavailable)?;
            slot.as_ref()
                .ok_or(StorageError::Unavailable)?
                .try_send(build(tx))
        };
        match sent {
            Ok(()) => rx.recv().map_err(|_| StorageError::Unavailable)?,
            Err(TrySendError::Full(_)) => Err(StorageError::Busy),
            Err(TrySendError::Disconnected(_)) => Err(StorageError::Unavailable),
        }
    }

    pub fn status(&self) -> Result<StorageStatus, StorageError> {
        self.call(Command::GetStatus)
    }

    pub fn get_preferences(&self) -> Result<PreferencesSnapshot, StorageError> {
        self.call(Command::GetPreferences)
    }

    pub fn set_preference(
        &self,
        key: PreferenceKey,
        value_json: String,
    ) -> Result<PreferencesSnapshot, StorageError> {
        self.call(|reply| Command::SetPreference {
            key,
            value_json,
            reply,
        })
    }

    pub fn list_audit(&self, limit: u32, offset: u32) -> Result<AuditPage, StorageError> {
        self.call(|reply| Command::ListAudit {
            limit,
            offset,
            reply,
        })
    }

    #[allow(dead_code)]
    pub fn append_audit(&self, event: AuditEventRecord) -> Result<(), StorageError> {
        self.call(|reply| Command::AppendAudit { event, reply })
    }

    pub fn list_threads(&self, limit: u32, offset: u32) -> Result<ThreadPage, StorageError> {
        self.call(|reply| Command::ListThreads {
            limit,
            offset,
            reply,
        })
    }

    pub fn read_thread(&self, id: String) -> Result<ThreadDetail, StorageError> {
        self.call(|reply| Command::ReadThread { id, reply })
    }

    pub fn delete_thread(&self, id: String) -> Result<bool, StorageError> {
        self.call(|reply| Command::DeleteThread { id, reply })
    }

    pub fn rename_thread(&self, id: String, title: String) -> Result<ThreadSummary, StorageError> {
        self.call(|reply| Command::RenameThread { id, title, reply })
    }

    pub fn create_backup(&self) -> Result<BackupSummary, StorageError> {
        self.call(Command::CreateBackup)
    }

    pub fn workflow(&self) -> Result<tokio::sync::OwnedRwLockReadGuard<()>, StorageError> {
        self.workflows
            .clone()
            .try_read_owned()
            .map_err(|_| StorageError::Busy)
    }

    pub fn restore_backup(&self, name: String) -> Result<StorageStatus, StorageError> {
        let _exclusive = self.workflows.try_write().map_err(|_| StorageError::Busy)?;
        self.call(|reply| Command::RestoreBackup { name, reply })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_chat_turn(
        &self,
        thread_id: String,
        thread_title: String,
        user_message_id: String,
        user_content: String,
        assistant_message_id: String,
        model: String,
    ) -> Result<(), StorageError> {
        self.call(|reply| Command::StartChatTurn {
            thread_id,
            thread_title,
            user_message_id,
            user_content,
            assistant_message_id,
            model,
            reply,
        })
    }

    pub fn update_chat_message(
        &self,
        message_id: String,
        content: String,
        status: MessageStatus,
    ) -> Result<(), StorageError> {
        self.call(|reply| Command::UpdateChatMessage {
            message_id,
            content,
            status,
            reply,
        })
    }

    pub fn get_app_policy(&self, catalog_id: &str) -> Result<AppPolicyValue, StorageError> {
        let id = catalog_id.to_owned();
        self.call(|reply| Command::GetAppPolicy {
            catalog_id: id,
            reply,
        })
    }

    pub fn set_app_policy(
        &self,
        catalog_id: &str,
        policy: AppPolicyValue,
        audit: AuditEventRecord,
    ) -> Result<(), StorageError> {
        let id = catalog_id.to_owned();
        self.call(|reply| Command::SetAppPolicy {
            catalog_id: id,
            policy,
            audit,
            reply,
        })
    }

    pub fn shutdown(&self) -> Result<(), StorageError> {
        // Disconnect the sole sender. The receiver drains queued work before
        // returning EOF, even when there was no room for a shutdown message.
        self.sender
            .lock()
            .map_err(|_| StorageError::ShutdownIncomplete)?
            .take();
        let (lock, cvar) = &*self.done;
        let Ok(guard) = lock.lock() else {
            return Err(StorageError::ShutdownIncomplete);
        };
        let (guard, timeout) = cvar
            .wait_timeout_while(guard, SHUTDOWN_DEADLINE, |finished| !*finished)
            .map_err(|_| StorageError::ShutdownIncomplete)?;
        if *guard && !timeout.timed_out() {
            Ok(())
        } else {
            Err(StorageError::ShutdownIncomplete)
        }
    }
}

fn utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Reuse Unix-seconds UTC formatter pattern.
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

struct DbState {
    conn: Option<Connection>,
    status: StorageStatus,
}

fn open_connection(db_path: &Path) -> DbState {
    if let Some(parent) = db_path.parent() {
        if let Err(err) = fs::create_dir_all(parent) {
            let health = if err.kind() == std::io::ErrorKind::PermissionDenied {
                StorageHealth::PermissionDenied
            } else {
                StorageHealth::Degraded
            };
            return DbState {
                conn: None,
                status: StorageStatus {
                    health,
                    schema_version: 0,
                    detail: Some("Could not prepare local storage directory.".into()),
                },
            };
        }
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut conn = match Connection::open_with_flags(db_path, flags) {
        Ok(c) => c,
        Err(err) => {
            let mapped = map_sqlite_error(&err);
            let health = match mapped {
                StorageError::Locked => StorageHealth::Locked,
                StorageError::Corrupted => StorageHealth::Corrupted,
                StorageError::PermissionDenied => StorageHealth::PermissionDenied,
                _ => StorageHealth::Degraded,
            };
            return DbState {
                conn: None,
                status: StorageStatus {
                    health,
                    schema_version: 0,
                    detail: Some("Could not open local database.".into()),
                },
            };
        }
    };

    if let Err(err) = (|| -> Result<u32, StorageError> {
        conn.busy_timeout(Duration::from_millis(3000))
            .map_err(|e| map_sqlite_error(&e))?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(|e| map_sqlite_error(&e))?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| map_sqlite_error(&e))?;
        conn.pragma_update(None, "synchronous", "FULL")
            .map_err(|e| map_sqlite_error(&e))?;
        check_integrity(&conn)?;
        let version = apply_migrations(&mut conn)?;
        let _ = recover_interrupted_messages(&conn)?;
        let _ = reconcile_incomplete_executions(&conn, &utc_now())?;
        Ok(version)
    })() {
        let (health, detail) = match err {
            StorageError::UnsupportedSchema => (
                StorageHealth::UnsupportedSchema,
                "Database schema is newer than this NEXUS version.",
            ),
            StorageError::Corrupted => (
                StorageHealth::Corrupted,
                "Database integrity check failed. Original file was preserved.",
            ),
            StorageError::Locked => (
                StorageHealth::Locked,
                "Database is locked by another process.",
            ),
            StorageError::PermissionDenied => (
                StorageHealth::PermissionDenied,
                "Permission denied accessing the local database.",
            ),
            _ => (
                StorageHealth::Degraded,
                "Local database could not be initialized.",
            ),
        };
        return DbState {
            conn: None,
            status: StorageStatus {
                health,
                schema_version: 0,
                detail: Some(detail.into()),
            },
        };
    }

    DbState {
        conn: Some(conn),
        status: StorageStatus {
            health: StorageHealth::Healthy,
            schema_version: CURRENT_SCHEMA_VERSION,
            detail: None,
        },
    }
}

fn require_conn(state: &mut DbState) -> Result<&mut Connection, StorageError> {
    match (&mut state.conn, state.status.health) {
        (Some(conn), StorageHealth::Healthy) => Ok(conn),
        (_, StorageHealth::UnsupportedSchema) => Err(StorageError::UnsupportedSchema),
        (_, StorageHealth::Corrupted) => Err(StorageError::Corrupted),
        (_, StorageHealth::Locked) => Err(StorageError::Locked),
        (_, StorageHealth::PermissionDenied) => Err(StorageError::PermissionDenied),
        _ => Err(StorageError::Degraded),
    }
}

fn validated_backup_dir(db_path: &Path) -> Result<PathBuf, StorageError> {
    let parent = db_path.parent().ok_or(StorageError::BackupFailed)?;
    let dir = parent.join("backups");
    fs::create_dir_all(&dir).map_err(|_| StorageError::BackupFailed)?;
    Ok(dir)
}

fn validate_backup_name(name: &str) -> Result<(), StorageError> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        || name.contains("..")
    {
        return Err(StorageError::InvalidInput);
    }
    Ok(())
}

fn perform_backup(conn: &Connection, db_path: &Path) -> Result<BackupSummary, StorageError> {
    let dir = validated_backup_dir(db_path)?;
    let now = utc_now();
    let stamp = now.replace(':', "-");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    let name = format!("nexus-backup-{stamp}-{nanos:09}.db");
    let target = dir.join(&name);
    fs::File::create_new(&target).map_err(|_| StorageError::BackupFailed)?;
    let mut dst = Connection::open(&target).map_err(|_| StorageError::BackupFailed)?;
    let backup = Backup::new(conn, &mut dst).map_err(|_| StorageError::BackupFailed)?;
    backup
        .run_to_completion(100, Duration::from_millis(5), None)
        .map_err(|_| StorageError::BackupFailed)?;
    Ok(BackupSummary {
        name,
        created_at_utc: now,
        schema_version: CURRENT_SCHEMA_VERSION,
    })
}

fn perform_restore(
    state: &mut DbState,
    db_path: &Path,
    name: &str,
) -> Result<StorageStatus, StorageError> {
    validate_backup_name(name)?;
    let dir = validated_backup_dir(db_path)?;
    let backup_path = dir.join(name);
    if !backup_path.is_file() {
        return Err(StorageError::NotFound);
    }

    // Keep one read transaction from validation to the last backup page. Reject
    // unrelated SQLite files even when they claim our user_version.
    let probe = Connection::open_with_flags(
        &backup_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| StorageError::RestoreFailed)?;
    probe
        .execute_batch("BEGIN")
        .map_err(|_| StorageError::RestoreFailed)?;
    check_integrity(&probe).map_err(|_| StorageError::Corrupted)?;
    let ver: u32 = probe
        .query_row("PRAGMA user_version;", [], |r| r.get(0))
        .map_err(|_| StorageError::RestoreFailed)?;
    if ver != CURRENT_SCHEMA_VERSION {
        return Err(StorageError::UnsupportedSchema);
    }
    let conn = require_conn(state)?;
    fn schema(db: &Connection) -> Result<Vec<String>, StorageError> {
        let mut stmt=db.prepare("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' ORDER BY type,name").map_err(|_|StorageError::RestoreFailed)?;
        let rows = stmt
            .query_map([], |row| row.get(0))
            .map_err(|_| StorageError::RestoreFailed)?;
        rows.collect::<Result<_, _>>()
            .map_err(|_| StorageError::RestoreFailed)
    }
    if schema(&probe)? != schema(conn)? {
        return Err(StorageError::UnsupportedSchema);
    }
    // SQLite backs up committed WAL pages and rolls back an incomplete destination.
    fn copy(source: &Connection, dest: &mut Connection) -> Result<(), StorageError> {
        let backup = Backup::new(source, dest).map_err(|_| StorageError::RestoreFailed)?;
        match backup.step(-1).map_err(|_| StorageError::RestoreFailed)? {
            rusqlite::backup::StepResult::Done => Ok(()),
            _ => Err(StorageError::RestoreFailed),
        }
    }
    let mut recovery = Connection::open(db_path.with_extension("db.pre-restore.bak"))
        .map_err(|_| StorageError::RestoreFailed)?;
    copy(conn, &mut recovery)?;
    copy(&probe, conn)?;
    *state = open_connection(db_path);
    require_conn(state)?;
    Ok(state.status.clone())
}

fn worker_main(db_path: PathBuf, receiver: mpsc::Receiver<Command>) {
    let mut state = open_connection(&db_path);

    while let Ok(cmd) = receiver.recv() {
        match cmd {
            Command::GetStatus(reply) => {
                let _ = reply.send(Ok(state.status.clone()));
            }
            Command::GetPreferences(reply) => {
                let res =
                    require_conn(&mut state).and_then(|conn| repositories::get_preferences(conn));
                let _ = reply.send(res);
            }
            Command::SetPreference {
                key,
                value_json,
                reply,
            } => {
                let res = require_conn(&mut state).and_then(|conn| {
                    repositories::set_preference(conn, key, &value_json, &utc_now())
                });
                let _ = reply.send(res);
            }
            Command::ListAudit {
                limit,
                offset,
                reply,
            } => {
                let res = require_conn(&mut state)
                    .and_then(|conn| repositories::list_audit_events(conn, limit, offset));
                let _ = reply.send(res);
            }
            Command::AppendAudit { event, reply } => {
                let res = require_conn(&mut state)
                    .and_then(|conn| repositories::append_audit_event(conn, &event));
                let _ = reply.send(res);
            }
            Command::ListThreads {
                limit,
                offset,
                reply,
            } => {
                let res = require_conn(&mut state)
                    .and_then(|conn| repositories::list_threads(conn, limit, offset));
                let _ = reply.send(res);
            }
            Command::ReadThread { id, reply } => {
                let res =
                    require_conn(&mut state).and_then(|conn| repositories::read_thread(conn, &id));
                let _ = reply.send(res);
            }
            Command::DeleteThread { id, reply } => {
                let res = require_conn(&mut state)
                    .and_then(|conn| repositories::delete_thread(conn, &id));
                let _ = reply.send(res);
            }
            Command::RenameThread { id, title, reply } => {
                let res = require_conn(&mut state)
                    .and_then(|conn| repositories::rename_thread(conn, &id, &title, &utc_now()));
                let _ = reply.send(res);
            }
            Command::CreateBackup(reply) => {
                let res = require_conn(&mut state).and_then(|conn| perform_backup(conn, &db_path));
                let _ = reply.send(res);
            }
            Command::RestoreBackup { name, reply } => {
                let res = perform_restore(&mut state, &db_path, &name);
                let _ = reply.send(res);
            }
            Command::StartChatTurn {
                thread_id,
                thread_title,
                user_message_id,
                user_content,
                assistant_message_id,
                model,
                reply,
            } => {
                let res = require_conn(&mut state).and_then(|conn| {
                    repositories::start_chat_turn(
                        conn,
                        &thread_id,
                        &thread_title,
                        &user_message_id,
                        &user_content,
                        &assistant_message_id,
                        &model,
                        &utc_now(),
                    )
                });
                let _ = reply.send(res);
            }
            Command::UpdateChatMessage {
                message_id,
                content,
                status,
                reply,
            } => {
                let res = require_conn(&mut state).and_then(|conn| {
                    repositories::update_chat_message(conn, &message_id, &content, status)
                });
                let _ = reply.send(res);
            }
            Command::GetAppPolicy { catalog_id, reply } => {
                let res = require_conn(&mut state)
                    .and_then(|conn| repositories::get_app_policy(conn, &catalog_id));
                let _ = reply.send(res);
            }
            Command::SetAppPolicy {
                catalog_id,
                policy,
                audit,
                reply,
            } => {
                let res = require_conn(&mut state).and_then(|conn| {
                    let tx = conn.transaction().map_err(|e| map_sqlite_error(&e))?;
                    repositories::set_app_policy(&tx, &catalog_id, policy, &utc_now())?;
                    repositories::append_audit_event(&tx, &audit)?;
                    tx.commit().map_err(|e| map_sqlite_error(&e))
                });
                let _ = reply.send(res);
            }
        }
    }

    if let Some(conn) = state.conn.take() {
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        drop(conn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_db(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("nexus-m4-{name}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir.join("nexus.db")
    }

    #[test]
    fn v080_profile_survives_candidate_open_and_restart() {
        // v0.8.0 shipped schema 1. Seed the old shape independently of the
        // current worker so a future schema change still exercises upgrade.
        let db = temp_db("v080");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(include_str!("../../migrations/0001_init.sql"))
            .unwrap();
        conn.execute_batch(r#"
            PRAGMA user_version = 1;
            INSERT INTO threads VALUES ('t','Upgrade fixture','2026','2026',NULL);
            INSERT INTO messages VALUES ('u','t',1,'user','Synthetic question',NULL,'completed','2026',NULL);
            INSERT INTO messages VALUES ('a','t',2,'assistant','Synthetic answer','fixture','completed','2026',NULL);
            INSERT INTO preferences VALUES ('reduced_motion','true','2026');
            INSERT INTO preferences VALUES ('selected_model','"fixture"','2026');
            INSERT INTO app_policy VALUES ('calculator','disabled','2026');
            INSERT INTO audit_events VALUES ('e','r','2026','settings','policy_update','calculator','committed','disabled');
        "#).unwrap();
        drop(conn);
        let backup = validated_backup_dir(&db).unwrap().join("v080.db");
        fs::copy(&db, &backup).unwrap();
        let original = fs::read(&backup).unwrap();

        for _ in 0..2 {
            let storage = Storage::open_at(db.clone());
            assert_eq!(storage.status().unwrap().health, StorageHealth::Healthy);
            let thread = storage.read_thread("t".into()).unwrap();
            assert_eq!(thread.thread.title, "Upgrade fixture");
            assert_eq!(thread.messages.len(), 2);
            assert_eq!(thread.messages[0].content, "Synthetic question");
            assert_eq!(thread.messages[1].content, "Synthetic answer");
            let prefs = storage.get_preferences().unwrap();
            assert!(prefs.reduced_motion);
            assert_eq!(prefs.selected_model.as_deref(), Some("fixture"));
            assert_eq!(
                storage.get_app_policy("calculator").unwrap(),
                AppPolicyValue::Disabled
            );
            let events = storage.list_audit(10, 0).unwrap().events;
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].result_code, "disabled");
            storage.shutdown().unwrap();
            assert_eq!(fs::read(&backup).unwrap(), original);
        }
    }

    #[test]
    fn concurrent_requests_backup_restore_and_clean_shutdown() {
        let db = temp_db("concurrent");
        let storage = Arc::new(Storage::open_at(db.clone()));
        assert_eq!(storage.status().unwrap().health, StorageHealth::Healthy);

        let mut handles = Vec::new();
        for i in 0..8 {
            let s = Arc::clone(&storage);
            handles.push(thread::spawn(move || {
                s.append_audit(AuditEventRecord {
                    id: format!("ev-{i}"),
                    request_id: format!("req-{i}"),
                    created_at_utc: "2026-12-23T09:00:00Z".into(),
                    source: "test".into(),
                    action: "check".into(),
                    catalog_id: None,
                    stage: "done".into(),
                    result_code: "ok".into(),
                })
                .unwrap();
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        let backup = storage.create_backup().unwrap();
        storage
            .set_preference(PreferenceKey::ReducedMotion, "true".into())
            .unwrap();
        assert_ne!(storage.create_backup().unwrap().name, backup.name);
        let restored = storage.restore_backup(backup.name).unwrap();
        assert_eq!(restored.health, StorageHealth::Healthy);
        // Preference written after backup was rolled back by restore, and pre-restore copy exists.
        assert!(!storage.get_preferences().unwrap().reduced_motion);
        assert!(db.with_extension("db.pre-restore.bak").exists());

        storage.shutdown().unwrap();
        assert_eq!(storage.status(), Err(StorageError::Unavailable));
    }

    #[test]
    fn preserves_corrupted_database_file_without_overwriting() {
        let db = temp_db("corrupt");
        let bogus = b"not a valid sqlite database file at all";
        fs::write(&db, bogus).unwrap();

        let storage = Storage::open_at(db.clone());
        let status = storage.status().unwrap();
        assert_eq!(status.health, StorageHealth::Corrupted);
        assert_eq!(
            storage.set_preference(PreferenceKey::ReducedMotion, "true".into()),
            Err(StorageError::Corrupted)
        );
        // Original corrupted file is preserved intact.
        assert_eq!(fs::read(&db).unwrap(), bogus);
        storage.shutdown().unwrap();
    }

    #[test]
    fn bounded_queue_saturation_and_pending_write_drain_on_shutdown() {
        let (sender, _rx) = mpsc::sync_channel::<Command>(2);
        let saturated = Storage {
            workflows: Arc::default(),
            sender: Mutex::new(Some(sender)),
            done: Arc::new((Mutex::new(false), Condvar::new())),
        };
        for _ in 0..2 {
            let (reply, _rx) = mpsc::sync_channel(1);
            saturated
                .sender
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .try_send(Command::GetStatus(reply))
                .unwrap();
        }
        assert_eq!(saturated.status(), Err(StorageError::Busy));

        // Real worker drains accepted writes on shutdown.
        let db = temp_db("drain");
        let storage = Storage::open_at(db.clone());
        storage
            .set_preference(PreferenceKey::ReducedMotion, "true".into())
            .unwrap();
        storage.shutdown().unwrap();

        let reopened = Storage::open_at(db);
        assert!(reopened.get_preferences().unwrap().reduced_motion);
        reopened.shutdown().unwrap();
    }

    #[test]
    fn restore_rejects_corrupted_and_incompatible_backups_while_preserving_db() {
        let db = temp_db("restore_reject");
        let storage = Storage::open_at(db.clone());
        storage
            .set_preference(PreferenceKey::ReducedMotion, "true".into())
            .unwrap();

        let backup_dir = validated_backup_dir(&db).unwrap();
        fs::write(backup_dir.join("corrupt.db"), b"not sqlite").unwrap();

        let incompatible_path = backup_dir.join("future.db");
        {
            let future_conn = Connection::open(&incompatible_path).unwrap();
            future_conn.pragma_update(None, "user_version", 99).unwrap();
        }

        assert_eq!(
            storage.restore_backup("corrupt.db".into()),
            Err(StorageError::Corrupted)
        );
        assert_eq!(
            storage.restore_backup("future.db".into()),
            Err(StorageError::UnsupportedSchema)
        );
        let impostor = Connection::open(backup_dir.join("unrelated.db")).unwrap();
        impostor.pragma_update(None, "user_version", 1).unwrap();
        drop(impostor);
        assert_eq!(
            storage.restore_backup("unrelated.db".into()),
            Err(StorageError::UnsupportedSchema)
        );
        // Active database remains healthy and retains prior state.
        assert_eq!(storage.status().unwrap().health, StorageHealth::Healthy);
        assert!(storage.get_preferences().unwrap().reduced_motion);
        storage.shutdown().unwrap();
    }
}

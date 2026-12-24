use super::{
    migrations::map_sqlite_error,
    types::{
        AppPolicyValue, AuditEventRecord, AuditPage, MessageRecord, MessageRole, MessageStatus,
        PreferenceKey, PreferencesSnapshot, StorageError, ThreadDetail, ThreadPage, ThreadSummary,
    },
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

#[allow(dead_code)]
const ALLOWED_CATALOG_IDS: &[&str] = &["notepad", "calculator"];
const MAX_PAGE_LIMIT: u32 = 100;

fn validate_id(id: &str) -> Result<(), StorageError> {
    if id.is_empty() || id.len() > 128 {
        return Err(StorageError::InvalidInput);
    }
    Ok(())
}

#[allow(dead_code)]
pub fn create_thread(
    conn: &Connection,
    id: &str,
    title: &str,
    now_utc: &str,
) -> Result<ThreadSummary, StorageError> {
    validate_id(id)?;
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed.len() > 200 {
        return Err(StorageError::InvalidInput);
    }
    conn.execute(
        "INSERT INTO threads (id, title, created_at_utc, updated_at_utc) VALUES (?1, ?2, ?3, ?3);",
        params![id, trimmed, now_utc],
    )
    .map_err(|e| map_sqlite_error(&e))?;

    Ok(ThreadSummary {
        id: id.to_owned(),
        title: trimmed.to_owned(),
        created_at_utc: now_utc.to_owned(),
        updated_at_utc: now_utc.to_owned(),
    })
}

pub fn list_threads(
    conn: &Connection,
    limit: u32,
    offset: u32,
) -> Result<ThreadPage, StorageError> {
    let bounded = limit.clamp(1, MAX_PAGE_LIMIT);
    let fetch = bounded.saturating_add(1);
    let mut stmt = conn
        .prepare(
            "SELECT id, title, created_at_utc, updated_at_utc
             FROM threads
             ORDER BY updated_at_utc DESC, id DESC
             LIMIT ?1 OFFSET ?2;",
        )
        .map_err(|e| map_sqlite_error(&e))?;

    let mut rows = stmt
        .query_map(params![fetch, offset], |row| {
            Ok(ThreadSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at_utc: row.get(2)?,
                updated_at_utc: row.get(3)?,
            })
        })
        .map_err(|e| map_sqlite_error(&e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| map_sqlite_error(&e))?;

    let has_more = rows.len() > bounded as usize;
    rows.truncate(bounded as usize);
    Ok(ThreadPage {
        threads: rows,
        has_more,
    })
}

pub fn read_thread(conn: &Connection, thread_id: &str) -> Result<ThreadDetail, StorageError> {
    validate_id(thread_id)?;
    let thread = conn
        .query_row(
            "SELECT id, title, created_at_utc, updated_at_utc FROM threads WHERE id = ?1;",
            params![thread_id],
            |row| {
                Ok(ThreadSummary {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    created_at_utc: row.get(2)?,
                    updated_at_utc: row.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|e| map_sqlite_error(&e))?
        .ok_or(StorageError::NotFound)?;

    let mut stmt = conn
        .prepare(
            "SELECT id, thread_id, seq, role, content, model, status, created_at_utc
             FROM messages
             WHERE thread_id = ?1
             ORDER BY seq ASC;",
        )
        .map_err(|e| map_sqlite_error(&e))?;

    let messages = stmt
        .query_map(params![thread_id], |row| {
            let role_str: String = row.get(3)?;
            let status_str: String = row.get(6)?;
            let role = MessageRole::parse(&role_str).ok_or(rusqlite::Error::InvalidQuery)?;
            let status = MessageStatus::parse(&status_str).ok_or(rusqlite::Error::InvalidQuery)?;
            Ok(MessageRecord {
                id: row.get(0)?,
                thread_id: row.get(1)?,
                seq: row.get(2)?,
                role,
                content: row.get(4)?,
                model: row.get(5)?,
                status,
                created_at_utc: row.get(7)?,
            })
        })
        .map_err(|e| map_sqlite_error(&e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| map_sqlite_error(&e))?;

    Ok(ThreadDetail { thread, messages })
}

pub fn delete_thread(conn: &Connection, thread_id: &str) -> Result<bool, StorageError> {
    validate_id(thread_id)?;
    let changed = conn
        .execute("DELETE FROM threads WHERE id = ?1;", params![thread_id])
        .map_err(|e| map_sqlite_error(&e))?;
    Ok(changed > 0)
}

pub fn rename_thread(
    conn: &Connection,
    thread_id: &str,
    title: &str,
    now_utc: &str,
) -> Result<ThreadSummary, StorageError> {
    validate_id(thread_id)?;
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed.len() > 200 {
        return Err(StorageError::InvalidInput);
    }
    let changed = conn
        .execute(
            "UPDATE threads SET title = ?1, updated_at_utc = ?2 WHERE id = ?3;",
            params![trimmed, now_utc, thread_id],
        )
        .map_err(|e| map_sqlite_error(&e))?;
    if changed == 0 {
        return Err(StorageError::NotFound);
    }
    conn.query_row(
        "SELECT id, title, created_at_utc, updated_at_utc FROM threads WHERE id = ?1;",
        params![thread_id],
        |row| {
            Ok(ThreadSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at_utc: row.get(2)?,
                updated_at_utc: row.get(3)?,
            })
        },
    )
    .map_err(|e| map_sqlite_error(&e))
}

#[allow(dead_code, clippy::too_many_arguments)]
pub fn append_message(
    conn: &mut Connection,
    message_id: &str,
    thread_id: &str,
    role: MessageRole,
    content: &str,
    model: Option<&str>,
    status: MessageStatus,
    now_utc: &str,
    metadata_json: Option<&str>,
) -> Result<MessageRecord, StorageError> {
    validate_id(message_id)?;
    validate_id(thread_id)?;
    if content.len() > 131_072
        || model.is_some_and(|m| m.len() > 128)
        || metadata_json.is_some_and(|m| m.len() > 16_384)
    {
        return Err(StorageError::InvalidInput);
    }

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| map_sqlite_error(&e))?;

    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM threads WHERE id = ?1);",
            params![thread_id],
            |row| row.get(0),
        )
        .map_err(|e| map_sqlite_error(&e))?;
    if !exists {
        return Err(StorageError::NotFound);
    }

    let next_seq: u32 = tx
        .query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE thread_id = ?1;",
            params![thread_id],
            |row| row.get(0),
        )
        .map_err(|e| map_sqlite_error(&e))?;

    tx.execute(
        "INSERT INTO messages (id, thread_id, seq, role, content, model, status, created_at_utc, metadata_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9);",
        params![
            message_id,
            thread_id,
            next_seq,
            role.as_str(),
            content,
            model,
            status.as_str(),
            now_utc,
            metadata_json
        ],
    )
    .map_err(|e| map_sqlite_error(&e))?;

    tx.execute(
        "UPDATE threads SET updated_at_utc = ?1 WHERE id = ?2;",
        params![now_utc, thread_id],
    )
    .map_err(|e| map_sqlite_error(&e))?;

    tx.commit().map_err(|e| map_sqlite_error(&e))?;

    Ok(MessageRecord {
        id: message_id.to_owned(),
        thread_id: thread_id.to_owned(),
        seq: next_seq,
        role,
        content: content.to_owned(),
        model: model.map(str::to_owned),
        status,
        created_at_utc: now_utc.to_owned(),
    })
}

#[allow(clippy::too_many_arguments)]
pub fn start_chat_turn(
    conn: &mut Connection,
    thread_id: &str,
    thread_title: &str,
    user_message_id: &str,
    user_content: &str,
    assistant_message_id: &str,
    model: &str,
    now_utc: &str,
) -> Result<(), StorageError> {
    validate_id(thread_id)?;
    validate_id(user_message_id)?;
    validate_id(assistant_message_id)?;
    let trimmed_title = thread_title.trim();
    if trimmed_title.is_empty()
        || trimmed_title.len() > 200
        || user_content.len() > 131_072
        || model.len() > 128
    {
        return Err(StorageError::InvalidInput);
    }

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| map_sqlite_error(&e))?;

    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM threads WHERE id = ?1);",
            params![thread_id],
            |row| row.get(0),
        )
        .map_err(|e| map_sqlite_error(&e))?;

    if !exists {
        tx.execute(
            "INSERT INTO threads (id, title, created_at_utc, updated_at_utc) VALUES (?1, ?2, ?3, ?3);",
            params![thread_id, trimmed_title, now_utc],
        )
        .map_err(|e| map_sqlite_error(&e))?;
    }

    let next_seq: u32 = tx
        .query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE thread_id = ?1;",
            params![thread_id],
            |row| row.get(0),
        )
        .map_err(|e| map_sqlite_error(&e))?;

    tx.execute(
        "INSERT INTO messages (id, thread_id, seq, role, content, model, status, created_at_utc)
         VALUES (?1, ?2, ?3, 'user', ?4, NULL, 'completed', ?5);",
        params![user_message_id, thread_id, next_seq, user_content, now_utc],
    )
    .map_err(|e| map_sqlite_error(&e))?;

    tx.execute(
        "INSERT INTO messages (id, thread_id, seq, role, content, model, status, created_at_utc)
         VALUES (?1, ?2, ?3, 'assistant', '', ?4, 'pending', ?5);",
        params![
            assistant_message_id,
            thread_id,
            next_seq + 1,
            model,
            now_utc
        ],
    )
    .map_err(|e| map_sqlite_error(&e))?;

    tx.execute(
        "UPDATE threads SET updated_at_utc = ?1 WHERE id = ?2;",
        params![now_utc, thread_id],
    )
    .map_err(|e| map_sqlite_error(&e))?;

    tx.commit().map_err(|e| map_sqlite_error(&e))?;
    Ok(())
}

pub fn update_chat_message(
    conn: &Connection,
    message_id: &str,
    content: &str,
    status: MessageStatus,
) -> Result<(), StorageError> {
    validate_id(message_id)?;
    if content.len() > 131_072 {
        return Err(StorageError::InvalidInput);
    }
    let changed = conn
        .execute(
            "UPDATE messages SET content = ?1, status = ?2 WHERE id = ?3;",
            params![content, status.as_str(), message_id],
        )
        .map_err(|e| map_sqlite_error(&e))?;
    if changed == 0 {
        return Err(StorageError::NotFound);
    }
    Ok(())
}

pub fn get_preferences(conn: &Connection) -> Result<PreferencesSnapshot, StorageError> {
    let mut stmt = conn
        .prepare("SELECT key, value_json FROM preferences;")
        .map_err(|e| map_sqlite_error(&e))?;
    let rows = stmt
        .query_map([], |row| {
            let k: String = row.get(0)?;
            let v: String = row.get(1)?;
            Ok((k, v))
        })
        .map_err(|e| map_sqlite_error(&e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| map_sqlite_error(&e))?;

    let mut prefs = PreferencesSnapshot::default();
    for (k, v) in rows {
        match k.as_str() {
            "reduced_motion" => {
                if let Ok(val) = serde_json::from_str::<bool>(&v) {
                    prefs.reduced_motion = val;
                }
            }
            "selected_model" => {
                if let Ok(val) = serde_json::from_str::<Option<String>>(&v) {
                    prefs.selected_model = val;
                }
            }
            "preferred_language" => {
                if let Ok(val) = serde_json::from_str::<Option<String>>(&v) {
                    prefs.preferred_language = val;
                }
            }
            _ => {}
        }
    }
    Ok(prefs)
}

pub fn set_preference(
    conn: &Connection,
    key: PreferenceKey,
    value_json: &str,
    now_utc: &str,
) -> Result<PreferencesSnapshot, StorageError> {
    if value_json.len() > 4096 {
        return Err(StorageError::InvalidInput);
    }
    match key {
        PreferenceKey::ReducedMotion => {
            serde_json::from_str::<bool>(value_json).map_err(|_| StorageError::InvalidInput)?;
        }
        PreferenceKey::SelectedModel => {
            let model = serde_json::from_str::<Option<String>>(value_json)
                .map_err(|_| StorageError::InvalidInput)?;
            if let Some(m) = model {
                if m.trim().is_empty() || m.len() > 128 {
                    return Err(StorageError::InvalidInput);
                }
            }
        }
        PreferenceKey::PreferredLanguage => {
            let lang = serde_json::from_str::<Option<String>>(value_json)
                .map_err(|_| StorageError::InvalidInput)?;
            if let Some(l) = lang {
                if !matches!(l.as_str(), "auto" | "en" | "hi" | "hinglish") {
                    return Err(StorageError::InvalidInput);
                }
            }
        }
    }

    conn.execute(
        "INSERT INTO preferences (key, value_json, updated_at_utc) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at_utc = excluded.updated_at_utc;",
        params![key.as_str(), value_json, now_utc],
    )
    .map_err(|e| map_sqlite_error(&e))?;

    get_preferences(conn)
}

#[allow(dead_code)]
pub fn get_app_policy(conn: &Connection, catalog_id: &str) -> Result<AppPolicyValue, StorageError> {
    if !ALLOWED_CATALOG_IDS.contains(&catalog_id) {
        return Err(StorageError::InvalidInput);
    }
    let val: Option<String> = conn
        .query_row(
            "SELECT policy FROM app_policy WHERE catalog_id = ?1;",
            params![catalog_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| map_sqlite_error(&e))?;

    match val {
        Some(s) => AppPolicyValue::parse(&s).ok_or(StorageError::Corrupted),
        None => Ok(AppPolicyValue::Ask),
    }
}

#[allow(dead_code)]
pub fn set_app_policy(
    conn: &Connection,
    catalog_id: &str,
    policy: AppPolicyValue,
    now_utc: &str,
) -> Result<(), StorageError> {
    if !ALLOWED_CATALOG_IDS.contains(&catalog_id) {
        return Err(StorageError::InvalidInput);
    }
    conn.execute(
        "INSERT INTO app_policy (catalog_id, policy, updated_at_utc) VALUES (?1, ?2, ?3)
         ON CONFLICT(catalog_id) DO UPDATE SET policy = excluded.policy, updated_at_utc = excluded.updated_at_utc;",
        params![catalog_id, policy.as_str(), now_utc],
    )
    .map_err(|e| map_sqlite_error(&e))?;
    Ok(())
}

pub fn append_audit_event(conn: &Connection, event: &AuditEventRecord) -> Result<(), StorageError> {
    validate_id(&event.id)?;
    validate_id(&event.request_id)?;
    if event.source.is_empty()
        || event.source.len() > 64
        || event.action.is_empty()
        || event.action.len() > 64
        || event.stage.is_empty()
        || event.stage.len() > 64
        || event.result_code.is_empty()
        || event.result_code.len() > 64
        || event.catalog_id.as_deref().is_some_and(|c| c.len() > 64)
    {
        return Err(StorageError::InvalidInput);
    }

    conn.execute(
        "INSERT INTO audit_events (id, request_id, created_at_utc, source, action, catalog_id, stage, result_code)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8);",
        params![
            event.id,
            event.request_id,
            event.created_at_utc,
            event.source,
            event.action,
            event.catalog_id,
            event.stage,
            event.result_code
        ],
    )
    .map_err(|e| map_sqlite_error(&e))?;
    Ok(())
}

pub fn list_audit_events(
    conn: &Connection,
    limit: u32,
    offset: u32,
) -> Result<AuditPage, StorageError> {
    let bounded = limit.clamp(1, MAX_PAGE_LIMIT);
    let fetch = bounded.saturating_add(1);
    let mut stmt = conn
        .prepare(
            "SELECT id, request_id, created_at_utc, source, action, catalog_id, stage, result_code
             FROM audit_events
             ORDER BY created_at_utc DESC, rowid DESC
             LIMIT ?1 OFFSET ?2;",
        )
        .map_err(|e| map_sqlite_error(&e))?;

    let mut rows = stmt
        .query_map(params![fetch, offset], |row| {
            Ok(AuditEventRecord {
                id: row.get(0)?,
                request_id: row.get(1)?,
                created_at_utc: row.get(2)?,
                source: row.get(3)?,
                action: row.get(4)?,
                catalog_id: row.get(5)?,
                stage: row.get(6)?,
                result_code: row.get(7)?,
            })
        })
        .map_err(|e| map_sqlite_error(&e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| map_sqlite_error(&e))?;

    let has_more = rows.len() > bounded as usize;
    rows.truncate(bounded as usize);
    Ok(AuditPage {
        events: rows,
        has_more,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::migrations::{apply_migrations, recover_interrupted_messages};

    fn test_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        apply_migrations(&mut conn).unwrap();
        conn
    }

    #[test]
    fn thread_message_sequencing_cascade_delete_and_crash_recovery() {
        let mut conn = test_conn();
        create_thread(&conn, "t1", "First thread", "2026-12-23T09:00:00Z").unwrap();
        let m1 = append_message(
            &mut conn,
            "m1",
            "t1",
            MessageRole::User,
            "hello",
            None,
            MessageStatus::Completed,
            "2026-12-23T09:00:01Z",
            None,
        )
        .unwrap();
        let m2 = append_message(
            &mut conn,
            "m2",
            "t1",
            MessageRole::Assistant,
            "partial",
            Some("qwen3.5:4b"),
            MessageStatus::Streaming,
            "2026-12-23T09:00:02Z",
            None,
        )
        .unwrap();
        assert_eq!(m1.seq, 1);
        assert_eq!(m2.seq, 2);

        assert_eq!(recover_interrupted_messages(&conn).unwrap(), 1);
        let detail = read_thread(&conn, "t1").unwrap();
        assert_eq!(detail.messages[1].status, MessageStatus::Interrupted);

        assert!(delete_thread(&conn, "t1").unwrap());
        assert_eq!(read_thread(&conn, "t1"), Err(StorageError::NotFound));
    }

    #[test]
    fn validates_preferences_policies_and_audit_events() {
        let conn = test_conn();
        assert!(set_preference(
            &conn,
            PreferenceKey::ReducedMotion,
            "\"not_a_bool\"",
            "2026-12-23T09:00:00Z"
        )
        .is_err());
        assert!(set_preference(
            &conn,
            PreferenceKey::PreferredLanguage,
            "\"klingon\"",
            "2026-12-23T09:00:00Z"
        )
        .is_err());
        let prefs = set_preference(
            &conn,
            PreferenceKey::ReducedMotion,
            "true",
            "2026-12-23T09:00:00Z",
        )
        .unwrap();
        assert!(prefs.reduced_motion);

        assert_eq!(
            get_app_policy(&conn, "unknown"),
            Err(StorageError::InvalidInput)
        );
        assert_eq!(
            get_app_policy(&conn, "notepad").unwrap(),
            AppPolicyValue::Ask
        );
        set_app_policy(
            &conn,
            "notepad",
            AppPolicyValue::Disabled,
            "2026-12-23T09:00:00Z",
        )
        .unwrap();
        assert_eq!(
            get_app_policy(&conn, "notepad").unwrap(),
            AppPolicyValue::Disabled
        );

        append_audit_event(
            &conn,
            &AuditEventRecord {
                id: "e1".into(),
                request_id: "r1".into(),
                created_at_utc: "2026-12-23T09:00:00Z".into(),
                source: "settings".into(),
                action: "policy_update".into(),
                catalog_id: Some("notepad".into()),
                stage: "committed".into(),
                result_code: "ok".into(),
            },
        )
        .unwrap();
        let mut second = list_audit_events(&conn, 10, 0).unwrap().events.remove(0);
        second.id = "a0".into();
        append_audit_event(&conn, &second).unwrap();
        let page = list_audit_events(&conn, 10, 0).unwrap();
        assert_eq!(page.events.len(), 2);
        assert_eq!(page.events[0].id, "a0");
        assert_eq!(page.events[0].result_code, "ok");
    }
}

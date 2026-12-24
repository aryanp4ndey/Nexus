use super::types::StorageError;
use rusqlite::{Connection, ErrorCode, TransactionBehavior};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

pub struct Migration {
    pub version: u32,
    pub sql: &'static str,
}

pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    sql: include_str!("../../migrations/0001_init.sql"),
}];

pub fn map_sqlite_error(err: &rusqlite::Error) -> StorageError {
    if let Some(ffi) = err.sqlite_error() {
        match ffi.code {
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => return StorageError::Locked,
            ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase => return StorageError::Corrupted,
            ErrorCode::PermissionDenied | ErrorCode::ReadOnly => {
                return StorageError::PermissionDenied
            }
            ErrorCode::ConstraintViolation => return StorageError::InvalidInput,
            _ => {}
        }
    }
    StorageError::Unavailable
}

pub fn check_integrity(conn: &Connection) -> Result<(), StorageError> {
    let result: String = conn
        .query_row("PRAGMA quick_check(1);", [], |row| row.get(0))
        .map_err(|e| map_sqlite_error(&e))?;
    if result.eq_ignore_ascii_case("ok") {
        Ok(())
    } else {
        Err(StorageError::Corrupted)
    }
}

pub fn apply_migrations_with(
    conn: &mut Connection,
    migrations: &[Migration],
    max_supported: u32,
) -> Result<u32, StorageError> {
    let current: u32 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .map_err(|e| map_sqlite_error(&e))?;

    if current > max_supported {
        return Err(StorageError::UnsupportedSchema);
    }

    let mut version = current;
    for migration in migrations {
        if migration.version <= version {
            continue;
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| map_sqlite_error(&e))?;
        tx.execute_batch(migration.sql)
            .map_err(|e| map_sqlite_error(&e))?;
        tx.pragma_update(None, "user_version", migration.version)
            .map_err(|e| map_sqlite_error(&e))?;
        tx.commit().map_err(|e| map_sqlite_error(&e))?;
        version = migration.version;
    }

    Ok(version)
}

pub fn apply_migrations(conn: &mut Connection) -> Result<u32, StorageError> {
    apply_migrations_with(conn, MIGRATIONS, CURRENT_SCHEMA_VERSION)
}

pub fn recover_interrupted_messages(conn: &Connection) -> Result<usize, StorageError> {
    conn.execute(
        "UPDATE messages SET status = 'interrupted' WHERE status IN ('pending', 'streaming');",
        [],
    )
    .map_err(|e| map_sqlite_error(&e))
}

/// Idempotently marks any leftover `executing` audit_events without a terminal outcome as `unknown_outcome`.
pub fn reconcile_incomplete_executions(
    conn: &Connection,
    now_utc: &str,
) -> Result<usize, StorageError> {
    let mut stmt = conn
        .prepare(
            "SELECT e.request_id, e.action, e.catalog_id
             FROM audit_events e
             WHERE e.stage = 'executing'
               AND NOT EXISTS (
                 SELECT 1 FROM audit_events t
                 WHERE t.request_id = e.request_id
                   AND t.stage IN ('dispatched', 'completed', 'failed', 'expired', 'unknown_outcome')
               );",
        )
        .map_err(|e| map_sqlite_error(&e))?;

    let rows: Vec<(String, String, Option<String>)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(|e| map_sqlite_error(&e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| map_sqlite_error(&e))?;

    let mut count = 0;
    for (i, (req_id, action, catalog_id)) in rows.into_iter().enumerate() {
        let id = format!("rec-{}-{i}", req_id);
        conn.execute(
            "INSERT INTO audit_events (id, request_id, created_at_utc, source, action, catalog_id, stage, result_code)
             VALUES (?1, ?2, ?3, 'recovery', ?4, ?5, 'unknown_outcome', 'crash_before_outcome');",
            rusqlite::params![id, req_id, now_utc, action, catalog_id],
        )
        .map_err(|e| map_sqlite_error(&e))?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_schema_and_enforces_foreign_keys() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        let ver = apply_migrations(&mut conn).unwrap();
        assert_eq!(ver, CURRENT_SCHEMA_VERSION);
        check_integrity(&conn).unwrap();

        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);

        // Inserting a message with a non-existent thread_id must fail.
        let res = conn.execute(
            "INSERT INTO messages (id, thread_id, seq, role, content, status, created_at_utc) VALUES ('m1', 'missing', 1, 'user', 'hi', 'completed', '2026-12-23T00:00:00Z')",
            [],
        );
        assert!(res.is_err());
    }

    #[test]
    fn rolls_back_failed_migration_and_rejects_newer_schema() {
        let mut conn = Connection::open_in_memory().unwrap();
        assert_eq!(apply_migrations(&mut conn).unwrap(), 1);

        let bad = &[
            MIGRATIONS[0].sql,
            "CREATE TABLE ok_before_fail (id TEXT PRIMARY KEY); INVALID SQL SYNTAX HERE;",
        ];
        let custom = &[
            Migration {
                version: 1,
                sql: bad[0],
            },
            Migration {
                version: 2,
                sql: bad[1],
            },
        ];
        assert!(apply_migrations_with(&mut conn, custom, 2).is_err());
        let ver: u32 = conn
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, 1);
        // ok_before_fail must not exist because migration 2 rolled back.
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='ok_before_fail';",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(exists, 0);

        // Newer schema must be rejected without destructive reset.
        conn.pragma_update(None, "user_version", 99).unwrap();
        assert_eq!(
            apply_migrations(&mut conn),
            Err(StorageError::UnsupportedSchema)
        );
    }
}

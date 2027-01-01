use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension, params};

use crate::csv_import::{CsvCommitResult, ParsedTx};
use crate::models::UndoImportResult;
use crate::nav::{NavCacheStatus, NavEntry};
use crate::policy::PolicyConfig;

/// Current SQLite schema version tracked via `PRAGMA user_version`.
pub const CURRENT_SCHEMA_VERSION: i64 = 2;

type MigrationFn = fn(&rusqlite::Transaction<'_>) -> rusqlite::Result<()>;

const MIGRATIONS: &[(i64, MigrationFn)] = &[(1, migrate_v1), (2, migrate_v2)];

fn migrate_v1(tx: &rusqlite::Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS app_settings (
            key TEXT PRIMARY KEY,
            value_json TEXT NOT NULL,
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        CREATE TABLE IF NOT EXISTS import_batches (
            batch_id TEXT PRIMARY KEY,
            source TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        CREATE TABLE IF NOT EXISTS transactions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            import_batch_id TEXT,
            folio_no TEXT NOT NULL DEFAULT '',
            isin TEXT NOT NULL,
            tx_date TEXT NOT NULL,
            tx_type TEXT NOT NULL,
            units_micros INTEGER NOT NULL,
            amount_paise INTEGER NOT NULL,
            FOREIGN KEY (import_batch_id) REFERENCES import_batches(batch_id)
        );

        CREATE TABLE IF NOT EXISTS nav_cache (
            isin TEXT PRIMARY KEY,
            nav_micros INTEGER NOT NULL,
            nav_date TEXT NOT NULL,
            fetched_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        ",
    )?;

    // Legacy v0 databases had `nav_paise` instead of `nav_micros` (NAVs are re-fetchable).
    let has_nav_micros: bool = {
        let mut stmt = tx.prepare("PRAGMA table_info(nav_cache)")?;
        let names: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<_>>()?;
        names.iter().any(|n| n == "nav_micros")
    };
    if !has_nav_micros {
        tx.execute_batch(
            "
            DROP TABLE nav_cache;
            CREATE TABLE nav_cache (
                isin TEXT PRIMARY KEY,
                nav_micros INTEGER NOT NULL,
                nav_date TEXT NOT NULL,
                fetched_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            ",
        )?;
    }
    tx.execute(
        "DELETE FROM nav_cache WHERE nav_date NOT GLOB '????-??-??'",
        [],
    )?;
    Ok(())
}

fn migrate_v2(tx: &rusqlite::Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(
        "
        CREATE INDEX IF NOT EXISTS idx_transactions_date_id
            ON transactions(tx_date ASC, id ASC);
        CREATE INDEX IF NOT EXISTS idx_transactions_batch
            ON transactions(import_batch_id);
        ",
    )?;
    Ok(())
}

/// Thread-safe handle to the local single-file SQLite database.
#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let _ = fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .mode(0o600)
                .open(path);
        }
        let conn = Connection::open(path)?;
        let db = Self::init(conn)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
            for suffix in ["-wal", "-shm"] {
                let sidecar = path.with_file_name(format!(
                    "{}{suffix}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ));
                if sidecar.exists() {
                    let _ = fs::set_permissions(&sidecar, fs::Permissions::from_mode(0o600));
                }
            }
        }
        Ok(db)
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(mut conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;
            PRAGMA foreign_keys = ON;
            PRAGMA temp_store = MEMORY;
            PRAGMA cache_size = -16000;
            ",
        )?;
        Self::migrate(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > CURRENT_SCHEMA_VERSION {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                std::io::Error::other(format!(
                    "database schema version {version} is newer than supported version {CURRENT_SCHEMA_VERSION}"
                )),
            )));
        }

        for &(target_ver, migrate_fn) in MIGRATIONS {
            if version < target_ver {
                let tx = conn.transaction()?;
                migrate_fn(&tx)?;
                tx.pragma_update(None, "user_version", target_ver)?;
                tx.commit()?;
            }
        }

        Ok(())
    }

    fn lock_conn(&self) -> rusqlite::Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| {
            rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::other(
                "sqlite mutex poisoned",
            )))
        })
    }

    fn get_setting<T: serde::de::DeserializeOwned>(
        &self,
        key: &str,
    ) -> rusqlite::Result<Option<T>> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;

        match raw {
            // Never fall back to defaults over unreadable user data: a later save would overwrite it.
            Some(json) => serde_json::from_str(&json).map(Some).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            }),
            None => Ok(None),
        }
    }

    fn save_setting<T: serde::Serialize>(&self, key: &str, value: &T) -> rusqlite::Result<()> {
        let json = serde_json::to_string(value)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        let conn = self.lock_conn()?;
        conn.execute(
            "
            INSERT INTO app_settings (key, value_json, updated_at)
            VALUES (?1, ?2, datetime('now'))
            ON CONFLICT(key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = datetime('now')
            ",
            params![key, json],
        )?;
        Ok(())
    }

    pub fn get_policy(&self) -> rusqlite::Result<Option<PolicyConfig>> {
        self.get_setting("policy_config")
    }

    pub fn save_policy(&self, policy: &PolicyConfig) -> Result<(), String> {
        policy.validate()?;
        self.save_setting("policy_config", policy)
            .map_err(|e| e.to_string())
    }

    /// Loads existing transaction occurrence counts for multiset CSV deduplication
    /// (preserves legitimate identical same-day SIP/buy rows while deduplicating re-imports).
    pub fn existing_tx_counts(&self) -> rusqlite::Result<HashMap<ParsedTx, usize>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT folio_no, isin, tx_date, tx_type, units_micros, amount_paise FROM transactions",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ParsedTx {
                folio_no: r.get(0)?,
                isin: r.get(1)?,
                tx_date: r.get(2)?,
                tx_type: r.get(3)?,
                units_micros: r.get(4)?,
                amount_paise: r.get(5)?,
            })
        })?;

        let mut counts = HashMap::new();
        for row in rows {
            *counts.entry(row?).or_insert(0) += 1;
        }
        Ok(counts)
    }

    /// Atomically commits a batch of new transactions under a single `import_batch_id`.
    pub fn commit_tx_batch(
        &self,
        batch_id: &str,
        source: &str,
        rows: &[ParsedTx],
        skipped_duplicates: usize,
    ) -> rusqlite::Result<CsvCommitResult> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO import_batches (batch_id, source) VALUES (?1, ?2)",
            params![batch_id, source],
        )?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO transactions (import_batch_id, folio_no, isin, tx_date, tx_type, units_micros, amount_paise)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for row in rows {
                stmt.execute(params![
                    batch_id,
                    row.folio_no,
                    row.isin,
                    row.tx_date,
                    row.tx_type,
                    row.units_micros,
                    row.amount_paise
                ])?;
            }
        }
        tx.commit()?;
        Ok(CsvCommitResult {
            batch_id: batch_id.to_string(),
            inserted_count: rows.len(),
            skipped_duplicates,
        })
    }

    /// Deletes all transactions and import batches while preserving user buckets, policy, and NAV cache.
    pub fn clear_all_transactions(&self) -> rusqlite::Result<usize> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let deleted = tx.execute("DELETE FROM transactions", [])?;
        tx.execute("DELETE FROM import_batches", [])?;
        tx.commit()?;
        Ok(deleted)
    }

    /// Atomically removes all transactions belonging to an import batch (1-click Undo Import).
    pub fn undo_import_batch(&self, batch_id: &str) -> rusqlite::Result<UndoImportResult> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let deleted = tx.execute(
            "DELETE FROM transactions WHERE import_batch_id = ?1",
            params![batch_id],
        )?;
        tx.execute(
            "DELETE FROM import_batches WHERE batch_id = ?1",
            params![batch_id],
        )?;
        tx.commit()?;
        Ok(UndoImportResult {
            batch_id: batch_id.to_string(),
            deleted_transactions: deleted,
        })
    }

    /// Upserts parsed AMFI NAV entries into the local SQLite cache using a cached statement.
    pub fn upsert_nav_entries(&self, entries: &[NavEntry]) -> rusqlite::Result<usize> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "
                INSERT INTO nav_cache (isin, nav_micros, nav_date, fetched_at)
                VALUES (?1, ?2, ?3, datetime('now'))
                ON CONFLICT(isin) DO UPDATE SET
                    nav_micros = excluded.nav_micros,
                    nav_date = excluded.nav_date,
                    fetched_at = datetime('now')
                ",
            )?;
            for entry in entries {
                stmt.execute(params![entry.isin, entry.nav_micros, entry.nav_date])?;
            }
        }
        tx.commit()?;
        Ok(entries.len())
    }

    pub fn get_nav_cache_status(&self) -> rusqlite::Result<NavCacheStatus> {
        let conn = self.lock_conn()?;
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM nav_cache", [], |r| r.get(0))?;
        let latest_nav_date: Option<String> = conn
            .query_row("SELECT MAX(nav_date) FROM nav_cache", [], |r| r.get(0))
            .optional()?
            .flatten();
        let today_iso = crate::fifo::today_ist_iso();
        let stale =
            count == 0 || crate::nav::is_nav_date_stale(latest_nav_date.as_deref(), &today_iso);
        Ok(NavCacheStatus {
            cached_count: count.max(0) as usize,
            stale,
            latest_nav_date,
        })
    }

    pub fn load_all_transactions(&self) -> rusqlite::Result<Vec<ParsedTx>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT folio_no, isin, tx_date, tx_type, units_micros, amount_paise FROM transactions ORDER BY tx_date ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ParsedTx {
                folio_no: r.get(0)?,
                isin: r.get(1)?,
                tx_date: r.get(2)?,
                tx_type: r.get(3)?,
                units_micros: r.get(4)?,
                amount_paise: r.get(5)?,
            })
        })?;
        rows.collect()
    }

    pub fn load_nav_map(&self) -> rusqlite::Result<HashMap<String, i64>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare_cached(
            "SELECT n.isin, n.nav_micros
             FROM nav_cache n
             WHERE n.isin IN (SELECT DISTINCT isin FROM transactions)",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut map = HashMap::new();
        for row in rows {
            let (isin, nav) = row?;
            map.insert(isin, nav);
        }
        Ok(map)
    }

    #[cfg(test)]
    pub(crate) fn insert_test_tx_batch(
        &self,
        batch_id: &str,
        isin: &str,
        amount_paise: i64,
    ) -> rusqlite::Result<()> {
        let row = ParsedTx {
            folio_no: "F123".to_string(),
            isin: isin.to_string(),
            tx_date: "2026-01-15".to_string(),
            tx_type: "BUY".to_string(),
            units_micros: 1_000_000,
            amount_paise,
        };
        let _ = self.commit_tx_batch(batch_id, "test_csv", &[row], 0)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_db_sets_current_schema_version() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.lock_conn().unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_SCHEMA_VERSION);
    }

    #[test]
    fn migrates_legacy_v0_nav_cache_and_preserves_transactions() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE import_batches (
                batch_id TEXT PRIMARY KEY,
                source TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE TABLE transactions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                import_batch_id TEXT,
                folio_no TEXT NOT NULL DEFAULT '',
                isin TEXT NOT NULL,
                tx_date TEXT NOT NULL,
                tx_type TEXT NOT NULL,
                units_micros INTEGER NOT NULL,
                amount_paise INTEGER NOT NULL
            );
            CREATE TABLE nav_cache (
                isin TEXT PRIMARY KEY,
                nav_paise INTEGER NOT NULL,
                nav_date TEXT NOT NULL
            );
            INSERT INTO import_batches (batch_id, source) VALUES ('b1', 'csv');
            INSERT INTO transactions (import_batch_id, folio_no, isin, tx_date, tx_type, units_micros, amount_paise)
                VALUES ('b1', '1001', 'INF879O01027', '2026-01-10', 'BUY', 1000000, 50000);
            INSERT INTO nav_cache (isin, nav_paise, nav_date)
                VALUES ('INF879O01027', 8456, '26-Dec-2026');
            ",
        )
        .unwrap();

        let db = Db::init(conn).unwrap();
        let version: i64 = db
            .lock_conn()
            .unwrap()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_SCHEMA_VERSION);
        assert_eq!(db.load_all_transactions().unwrap().len(), 1);
        assert_eq!(db.get_nav_cache_status().unwrap().cached_count, 0);
    }

    #[test]
    fn rejects_newer_schema_version() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION + 1)
            .unwrap();
        assert!(Db::init(conn).is_err());
    }
}

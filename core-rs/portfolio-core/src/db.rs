use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension, params};

use crate::csv_import::{CsvCommitResult, ParsedTx};
use crate::models::{FireProfile, UndoImportResult};
use crate::nav::{NavCacheStatus, NavEntry};
use crate::policy::PolicyConfig;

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
            fs::create_dir_all(parent).map_err(|e| {
                rusqlite::Error::ToSqlConversionFailure(Box::new(e))
            })?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
            }
        }
        let conn = Connection::open(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
        Self::init(conn)
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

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
                nav_paise INTEGER NOT NULL,
                nav_date TEXT NOT NULL,
                fetched_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            ",
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn lock_conn(&self) -> rusqlite::Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| {
            rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::other(
                "sqlite mutex poisoned",
            )))
        })
    }

    fn get_setting<T: serde::de::DeserializeOwned>(&self, key: &str) -> rusqlite::Result<Option<T>> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;

        match raw {
            Some(json) => Ok(serde_json::from_str(&json).ok()),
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

    pub fn get_fire_profile(&self) -> rusqlite::Result<Option<FireProfile>> {
        self.get_setting("fire_profile")
    }

    pub fn save_fire_profile(&self, profile: &FireProfile) -> rusqlite::Result<()> {
        self.save_setting("fire_profile", profile)
    }

    pub fn get_policy(&self) -> rusqlite::Result<Option<PolicyConfig>> {
        self.get_setting("policy_config")
    }

    pub fn save_policy(&self, policy: &PolicyConfig) -> Result<(), String> {
        policy.validate()?;
        self.save_setting("policy_config", policy)
            .map_err(|e| e.to_string())
    }

    /// Loads existing transaction fingerprints for idempotent CSV deduplication.
    pub fn existing_tx_keys(&self) -> rusqlite::Result<HashSet<ParsedTx>> {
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

        let mut set = HashSet::new();
        for row in rows {
            set.insert(row?);
        }
        Ok(set)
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
        for row in rows {
            tx.execute(
                "INSERT INTO transactions (import_batch_id, folio_no, isin, tx_date, tx_type, units_micros, amount_paise)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    batch_id,
                    row.folio_no,
                    row.isin,
                    row.tx_date,
                    row.tx_type,
                    row.units_micros,
                    row.amount_paise
                ],
            )?;
        }
        tx.commit()?;
        Ok(CsvCommitResult {
            batch_id: batch_id.to_string(),
            inserted_count: rows.len(),
            skipped_duplicates,
        })
    }

    /// Removes all transactions belonging to an import batch (1-click Undo Import).
    pub fn undo_import_batch(&self, batch_id: &str) -> rusqlite::Result<UndoImportResult> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute(
            "DELETE FROM transactions WHERE import_batch_id = ?1",
            params![batch_id],
        )?;
        conn.execute(
            "DELETE FROM import_batches WHERE batch_id = ?1",
            params![batch_id],
        )?;
        Ok(UndoImportResult {
            batch_id: batch_id.to_string(),
            deleted_transactions: deleted,
        })
    }

    /// Upserts parsed AMFI NAV entries into the local SQLite cache.
    pub fn upsert_nav_entries(&self, entries: &[NavEntry]) -> rusqlite::Result<usize> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        for entry in entries {
            tx.execute(
                "
                INSERT INTO nav_cache (isin, nav_paise, nav_date, fetched_at)
                VALUES (?1, ?2, ?3, datetime('now'))
                ON CONFLICT(isin) DO UPDATE SET
                    nav_paise = excluded.nav_paise,
                    nav_date = excluded.nav_date,
                    fetched_at = datetime('now')
                ",
                params![entry.isin, entry.nav_paise, entry.nav_date],
            )?;
        }
        tx.commit()?;
        Ok(entries.len())
    }

    pub fn get_nav_cache_status(&self) -> rusqlite::Result<NavCacheStatus> {
        let conn = self.lock_conn()?;
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM nav_cache", [], |r| r.get(0))?;
        let latest_nav_date: Option<String> = conn
            .query_row("SELECT MAX(nav_date) FROM nav_cache", [], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(NavCacheStatus {
            cached_count: count.max(0) as usize,
            stale: count == 0,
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

    pub fn load_nav_map(&self) -> rusqlite::Result<std::collections::HashMap<String, i64>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare("SELECT isin, nav_paise FROM nav_cache")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut map = std::collections::HashMap::new();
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

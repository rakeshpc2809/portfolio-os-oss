use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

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

            -- Drop cache rows in the old DD-Mon-YYYY format; NAVs are re-fetchable.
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
        // Migrate old nav_cache tables that only had `nav_paise` (NAVs are re-fetchable).
        let has_nav_micros: bool = {
            let mut stmt = conn.prepare("PRAGMA table_info(nav_cache)")?;
            let names: Vec<String> = stmt
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<rusqlite::Result<_>>()?;
            names.iter().any(|n| n == "nav_micros")
        };
        if !has_nav_micros {
            conn.execute_batch(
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
        conn.execute(
            "DELETE FROM nav_cache WHERE nav_date NOT GLOB '????-??-??'",
            [],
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
            // Never fall back to defaults over unreadable user data: a later save would overwrite it.
            Some(json) => serde_json::from_str(&json).map(Some).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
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

    /// Deletes all transactions and import batches while preserving user buckets, policy, and NAV cache.
    pub fn clear_all_transactions(&self) -> rusqlite::Result<usize> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let deleted = tx.execute("DELETE FROM transactions", [])?;
        tx.execute("DELETE FROM import_batches", [])?;
        tx.commit()?;
        Ok(deleted)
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
                INSERT INTO nav_cache (isin, nav_micros, nav_date, fetched_at)
                VALUES (?1, ?2, ?3, datetime('now'))
                ON CONFLICT(isin) DO UPDATE SET
                    nav_micros = excluded.nav_micros,
                    nav_date = excluded.nav_date,
                    fetched_at = datetime('now')
                ",
                params![entry.isin, entry.nav_micros, entry.nav_date],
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
        let today_iso = today_utc_iso();
        let stale = count == 0 || crate::nav::is_nav_date_stale(latest_nav_date.as_deref(), &today_iso);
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
        let mut stmt = conn.prepare("SELECT isin, nav_micros FROM nav_cache")?;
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

/// Converts current UTC epoch seconds to `YYYY-MM-DD` (Howard Hinnant's civil-from-days).
fn today_utc_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

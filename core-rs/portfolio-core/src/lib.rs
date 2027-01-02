pub mod bucket_suggest;
pub mod cas_parser;
pub mod csv_import;
pub mod db;
pub mod fifo;
pub mod models;
pub mod nav;
pub mod policy;
pub mod projector;
pub mod rebalance;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use csv_import::{CsvCommitResult, CsvImportPreview};
use db::Db;
use fifo::FifoTaxSummary;
use models::{BucketValuation, DemoSummary, HealthInfo, UndoImportResult};
use nav::NavCacheStatus;
use policy::PolicyConfig;
use rebalance::RebalancePlan;
use serde::Serialize;

/// Combined startup payload: 1 DB read pass, 1 FIFO/XIRR pass, 1 IPC roundtrip.
#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceSnapshot {
    pub policy: PolicyConfig,
    pub nav_status: NavCacheStatus,
    pub fifo_summary: FifoTaxSummary,
    pub plan: RebalancePlan,
    pub waterfall: rebalance::WaterfallResult,
}

/// High-level in-process service facade used directly by both `src-tauri` (IPC)
/// and `portfolio-server` (optional localhost HTTP).
#[derive(Clone)]
pub struct PortfolioCore {
    db: Db,
}

impl PortfolioCore {
    pub fn open(sqlite_path: &Path) -> rusqlite::Result<Self> {
        Ok(Self {
            db: Db::open(sqlite_path)?,
        })
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        Ok(Self {
            db: Db::open_in_memory()?,
        })
    }

    pub fn health(&self, auth_enabled: bool) -> HealthInfo {
        HealthInfo {
            status: "ok".to_string(),
            engine: "portfolio-core".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            auth_enabled,
        }
    }

    pub fn demo_summary(&self) -> DemoSummary {
        DemoSummary::sample()
    }

    pub fn get_policy(&self) -> Result<PolicyConfig, String> {
        self.db
            .get_policy()
            .map(|p| p.unwrap_or_default())
            .map_err(|e| e.to_string())
    }

    pub fn save_policy(&self, policy: PolicyConfig) -> Result<PolicyConfig, String> {
        self.db.save_policy(&policy)?;
        Ok(policy)
    }

    pub fn get_policy_presets(&self) -> Vec<PolicyConfig> {
        PolicyConfig::all_presets()
    }

    pub fn run_sip_projection(
        &self,
        req: &projector::ProjectionRequest,
    ) -> Result<projector::ProjectionResult, String> {
        projector::run_sip_projection(req)
    }

    pub fn get_workspace_snapshot(
        &self,
        as_of_date: &str,
        inflow_paise: i64,
    ) -> Result<WorkspaceSnapshot, String> {
        let policy = self.get_policy()?;
        let nav_status = self.db.get_nav_cache_status().map_err(|e| e.to_string())?;
        let txs = self.db.load_all_transactions().map_err(|e| e.to_string())?;
        let navs = self.db.load_nav_map().map_err(|e| e.to_string())?;
        let categories = policy
            .buckets
            .iter()
            .flat_map(|b| b.schemes.iter().map(|s| (s.isin.clone(), s.tax_category)))
            .collect();
        let fifo_summary = fifo::compute_fifo_summary(
            &txs,
            &navs,
            policy.tax_jurisdiction,
            as_of_date,
            policy.triggers.harmful_loss_harvest_guard,
            &categories,
        )?;
        let mut bucket_totals: std::collections::HashMap<&str, i64> =
            std::collections::HashMap::new();
        let bucket_by_isin: std::collections::HashMap<&str, &str> = policy
            .buckets
            .iter()
            .flat_map(|b| {
                b.schemes
                    .iter()
                    .map(move |s| (s.isin.as_str(), b.id.as_str()))
            })
            .collect();
        for lot in &fifo_summary.open_lots {
            if let Some(&bid) = bucket_by_isin.get(lot.isin.as_str()) {
                let val = lot.current_value_paise.unwrap_or(lot.cost_basis_paise);
                *bucket_totals.entry(bid).or_insert(0) += val;
            }
        }
        let valuations: Vec<BucketValuation> = policy
            .buckets
            .iter()
            .filter(|b| b.role == policy::BucketRole::Active)
            .map(|b| BucketValuation {
                bucket_id: b.id.clone(),
                name: b.name.clone(),
                current_value_paise: bucket_totals.get(b.id.as_str()).copied().unwrap_or(0),
            })
            .collect();
        let plan = rebalance::plan_fresh_inflow(&policy, &valuations, inflow_paise)?;
        let overweight_caps: std::collections::HashMap<String, i64> = plan
            .rows
            .iter()
            .filter(|r| r.suggested_sell_paise > 0)
            .map(|r| (r.bucket_id.clone(), r.suggested_sell_paise))
            .collect();
        let total_trim: i64 = overweight_caps.values().sum();
        let waterfall = rebalance::build_trim_waterfall_for_buckets(
            &policy,
            &fifo_summary,
            total_trim,
            false,
            true,
            Some(&overweight_caps),
        );
        Ok(WorkspaceSnapshot {
            policy,
            nav_status,
            fifo_summary,
            plan,
            waterfall,
        })
    }

    pub fn plan_fresh_inflow(
        &self,
        valuations: &[BucketValuation],
        inflow_paise: i64,
    ) -> Result<RebalancePlan, String> {
        let policy = self.get_policy()?;
        rebalance::plan_fresh_inflow(&policy, valuations, inflow_paise)
    }

    pub fn build_trim_waterfall(
        &self,
        as_of_date: &str,
        target_trim_paise: i64,
        urgent: bool,
        allow_taxable: bool,
    ) -> Result<rebalance::WaterfallResult, String> {
        let policy = self.get_policy()?;
        let summary = self.get_fifo_tax_summary(as_of_date)?;
        // Determine which active buckets are genuinely overweight so underweight buckets
        // are NEVER sold during a trim waterfall.
        let mut bucket_by_isin: std::collections::HashMap<&str, &str> =
            std::collections::HashMap::new();
        for b in &policy.buckets {
            for s in &b.schemes {
                bucket_by_isin.insert(s.isin.as_str(), b.id.as_str());
            }
        }
        let mut val_by_bucket: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();
        for lot in &summary.open_lots {
            if let Some(bid) = bucket_by_isin.get(lot.isin.as_str()) {
                let v = lot.current_value_paise.unwrap_or(lot.cost_basis_paise);
                *val_by_bucket.entry((*bid).to_string()).or_insert(0) += v;
            }
        }
        let valuations: Vec<BucketValuation> = policy
            .buckets
            .iter()
            .filter(|b| b.role == policy::BucketRole::Active)
            .map(|b| BucketValuation {
                bucket_id: b.id.clone(),
                name: b.name.clone(),
                current_value_paise: val_by_bucket.get(&b.id).copied().unwrap_or(0),
            })
            .collect();
        let plan = rebalance::plan_fresh_inflow(&policy, &valuations, 0)?;
        let overweight_caps: std::collections::HashMap<String, i64> = plan
            .rows
            .iter()
            .filter(|r| r.suggested_sell_paise > 0)
            .map(|r| (r.bucket_id.clone(), r.suggested_sell_paise))
            .collect();
        Ok(rebalance::build_trim_waterfall_for_buckets(
            &policy,
            &summary,
            target_trim_paise,
            urgent,
            allow_taxable,
            Some(&overweight_caps),
        ))
    }

    pub fn preview_csv_import(&self, csv_text: &str) -> Result<CsvImportPreview, String> {
        let existing = self.db.existing_tx_counts().map_err(|e| e.to_string())?;
        let policy = self.get_policy()?;
        Ok(csv_import::preview_csv(csv_text, &existing, &policy))
    }

    pub fn commit_csv_import(
        &self,
        csv_text: &str,
        source: &str,
    ) -> Result<CsvCommitResult, String> {
        let preview = self.preview_csv_import(csv_text)?;
        if preview.new_rows.is_empty() {
            return Ok(CsvCommitResult {
                batch_id: String::new(),
                inserted_count: 0,
                skipped_duplicates: preview.duplicate_count,
            });
        }
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let batch_id = format!("batch_{ts_ms}");
        self.db
            .commit_tx_batch(
                &batch_id,
                source,
                &preview.new_rows,
                preview.duplicate_count,
            )
            .map_err(|e| e.to_string())
    }

    pub fn undo_import_batch(&self, batch_id: &str) -> Result<UndoImportResult, String> {
        self.db
            .undo_import_batch(batch_id)
            .map_err(|e| e.to_string())
    }

    pub fn clear_all_transactions(&self) -> Result<usize, String> {
        self.db.clear_all_transactions().map_err(|e| e.to_string())
    }

    pub fn export_backup_bytes(&self) -> Result<Vec<u8>, String> {
        self.db.export_backup_bytes()
    }

    pub fn restore_from_bytes(&self, bytes: &[u8]) -> Result<usize, String> {
        self.db.restore_from_bytes(bytes)
    }

    pub fn commit_parsed_transactions(
        &self,
        rows: &[csv_import::ParsedTx],
        source: &str,
    ) -> Result<CsvCommitResult, String> {
        let existing = self.db.existing_tx_counts().map_err(|e| e.to_string())?;
        let mut seen: std::collections::HashMap<csv_import::ParsedTx, usize> =
            std::collections::HashMap::new();
        let mut new_rows = Vec::new();
        let mut skipped_duplicates = 0usize;

        for tx in rows {
            let occ = seen.entry(tx.clone()).or_insert(0);
            *occ += 1;
            let have = existing.get(tx).copied().unwrap_or(0);
            if *occ <= have {
                skipped_duplicates += 1;
            } else {
                new_rows.push(tx.clone());
            }
        }

        if new_rows.is_empty() {
            return Ok(CsvCommitResult {
                batch_id: String::new(),
                inserted_count: 0,
                skipped_duplicates,
            });
        }
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let batch_id = format!("batch_{ts_ms}");
        self.db
            .commit_tx_batch(&batch_id, source, &new_rows, skipped_duplicates)
            .map_err(|e| e.to_string())
    }

    pub fn ingest_amfi_nav_txt(&self, body: &str) -> Result<NavCacheStatus, String> {
        let entries = nav::parse_amfi_nav_txt(body);
        if entries.is_empty() {
            return Err(
                "No valid AMFI NAV entries found in feed (expected semicolon-delimited NAVAll.txt format)."
                    .to_string(),
            );
        }
        self.db
            .upsert_nav_entries(&entries)
            .map_err(|e| e.to_string())?;
        self.db.get_nav_cache_status().map_err(|e| e.to_string())
    }

    pub fn sync_amfi_navs(&self) -> Result<NavCacheStatus, String> {
        let body = nav::fetch_amfi_nav_txt()?;
        self.ingest_amfi_nav_txt(&body)
    }

    pub fn get_nav_cache_status(&self) -> Result<NavCacheStatus, String> {
        self.db.get_nav_cache_status().map_err(|e| e.to_string())
    }

    pub fn get_fifo_tax_summary(&self, as_of_date: &str) -> Result<FifoTaxSummary, String> {
        let txs = self.db.load_all_transactions().map_err(|e| e.to_string())?;
        let navs = self.db.load_nav_map().map_err(|e| e.to_string())?;
        let policy = self.get_policy()?;
        let categories = policy
            .buckets
            .iter()
            .flat_map(|b| &b.schemes)
            .map(|s| (s.isin.clone(), s.tax_category))
            .collect();
        fifo::compute_fifo_summary(
            &txs,
            &navs,
            policy.tax_jurisdiction,
            as_of_date,
            policy.triggers.harmful_loss_harvest_guard,
            &categories,
        )
    }

    pub fn parse_cas_pdf(
        &self,
        pdf_bytes: &[u8],
        password: &str,
    ) -> Result<cas_parser::ParsedCasText, String> {
        cas_parser::parse_cas_pdf_bytes(pdf_bytes, password)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::BucketValuation;
    use policy::{BucketConfig, BucketRole, SchemeRule, TaxCategory, TaxJurisdiction};
    use rebalance::BucketStatus;

    #[test]
    fn all_presets_are_valid() {
        for preset in PolicyConfig::all_presets() {
            assert!(
                preset.validate().is_ok(),
                "preset failed: {:?}",
                preset.preset_id
            );
        }
    }

    #[test]
    fn policy_rejects_non_100_percent_sum() {
        let mut policy = PolicyConfig::preset_balanced();
        policy.buckets[0].target_bps = 4_000;
        assert!(policy.validate().is_err());
    }

    #[test]
    fn policy_rejects_duplicate_scheme_across_buckets() {
        let mut policy = PolicyConfig::preset_simple_two_fund();
        let scheme = SchemeRule {
            isin: "INF000000001".to_string(),
            name: "Test Fund".to_string(),
            weight_bps: 10_000,
            band_lower_bps: 0,
            band_upper_bps: 0,
            tax_category: TaxCategory::EquityDomestic,
            exit_load_days: 365,
        };
        policy.buckets[0].schemes.push(scheme.clone());
        policy.buckets[1].schemes.push(scheme);
        assert!(policy.validate().is_err());
    }

    #[test]
    fn policy_validates_intra_bucket_fund_weights_and_bands() {
        let mut policy = PolicyConfig::preset_simple_two_fund();
        policy.buckets[0].schemes.push(SchemeRule {
            isin: "INF000000001".to_string(),
            name: "Fund A".to_string(),
            weight_bps: 6_000,
            band_lower_bps: 500,
            band_upper_bps: 600,
            tax_category: TaxCategory::EquityDomestic,
            exit_load_days: 0,
        });
        policy.buckets[0].schemes.push(SchemeRule {
            isin: "INF000000002".to_string(),
            name: "Fund B".to_string(),
            weight_bps: 4_000,
            band_lower_bps: 400,
            band_upper_bps: 400,
            tax_category: TaxCategory::EquityDomestic,
            exit_load_days: 365,
        });
        assert!(policy.validate().is_ok());

        policy.buckets[0].schemes[1].weight_bps = 4_500;
        assert!(policy.validate().is_err());

        policy.buckets[0].schemes[1].weight_bps = 4_000;
        policy.buckets[0].schemes[1].band_upper_bps = 10_500;
        assert!(policy.validate().is_err());
    }

    #[test]
    fn policy_round_trip_in_sqlite() {
        let core = PortfolioCore::open_in_memory().unwrap();
        let mut policy = PolicyConfig::preset_conservative();
        policy.tax_jurisdiction = TaxJurisdiction::None;
        policy.buckets.push(BucketConfig {
            id: "legacy_elss".to_string(),
            name: "Old ELSS".to_string(),
            color: "#888888".to_string(),
            role: BucketRole::LegacyPhaseOut,
            target_bps: 0,
            band_lower_bps: 0,
            band_upper_bps: 0,
            is_liquid_sink: false,
            schemes: vec![],
        });
        core.save_policy(policy.clone()).unwrap();
        assert_eq!(core.get_policy().unwrap(), policy);
    }

    #[test]
    fn rebalance_routes_inflow_to_underweight_bucket_and_ignores_legacy() {
        let core = PortfolioCore::open_in_memory().unwrap();
        let policy = PolicyConfig::preset_simple_two_fund();
        core.save_policy(policy).unwrap();

        let vals = vec![
            BucketValuation {
                bucket_id: "equity_index".to_string(),
                name: "Equity Index".to_string(),
                current_value_paise: 70_000_000,
            },
            BucketValuation {
                bucket_id: "debt_liquid".to_string(),
                name: "Debt / Liquid".to_string(),
                current_value_paise: 30_000_000,
            },
            BucketValuation {
                bucket_id: "legacy_elss".to_string(),
                name: "Legacy ELSS".to_string(),
                current_value_paise: 50_000_000,
            },
        ];

        let plan = core.plan_fresh_inflow(&vals, 10_000_000).unwrap();
        assert_eq!(plan.active_corpus_paise, 100_000_000);
        assert_eq!(plan.rows[0].status, BucketStatus::Underweight);
        assert_eq!(plan.rows[0].suggested_buy_paise, 10_000_000);
        assert_eq!(plan.rows[1].status, BucketStatus::Overweight);
        assert_eq!(plan.rows[1].suggested_buy_paise, 0);
        assert_eq!(plan.unallocated_cash_paise, 0);
    }

    #[test]
    fn undo_import_batch_deletes_matching_transactions() {
        let core = PortfolioCore::open_in_memory().unwrap();
        core.db
            .insert_test_tx_batch("batch_1", "INF000000001", 1_000_000)
            .unwrap();
        let res = core.undo_import_batch("batch_1").unwrap();
        assert_eq!(res.deleted_transactions, 1);
        let res2 = core.undo_import_batch("batch_1").unwrap();
        assert_eq!(res2.deleted_transactions, 0);
    }

    #[test]
    fn amfi_nav_parser_and_sqlite_cache() {
        let sample = "\
Scheme Code;ISIN Div Payout/ISIN Growth;ISIN Div Reinvestment;Scheme Name;Net Asset Value;Date
122639;INF879O01027;-;Parag Parikh Flexi Cap Fund - Direct Plan - Growth;84.56;26-Dec-2026
145552;INF109KC12U0;INF109KC13U8;ICICI Pru LargeMidcap 250;21.15;26-Dec-2026
bad;line;ignored
";
        let core = PortfolioCore::open_in_memory().unwrap();
        let status = core.ingest_amfi_nav_txt(sample).unwrap();
        assert_eq!(status.cached_count, 3);
        assert_eq!(status.latest_nav_date.as_deref(), Some("2026-12-26"));
        assert!(!nav::is_nav_date_stale(
            status.latest_nav_date.as_deref(),
            "2026-12-27"
        ));
        assert!(nav::is_nav_date_stale(
            status.latest_nav_date.as_deref(),
            "2026-12-30"
        ));
    }

    #[test]
    fn csv_import_preview_deduplicates_and_commits_with_undo() {
        let core = PortfolioCore::open_in_memory().unwrap();
        let csv = "\
folio,isin,date,type,units,amount
1001,INF879O01027,2026-01-10,BUY,12.500000,1000.00
1001,INF879O01027,2026-01-10,BUY,12.500000,1000.00
1001,INF109KC12U0,2026-02-10,BUY,25.00,2000.50
";
        let preview = core.preview_csv_import(csv).unwrap();
        assert_eq!(preview.total_rows_read, 3);
        // Two identical same-day buys are both preserved as legitimate rows.
        assert_eq!(preview.new_rows.len(), 3);
        assert_eq!(preview.duplicate_count, 0);
        assert_eq!(preview.unmapped_isins.len(), 2);

        let committed = core.commit_csv_import(csv, "generic_csv").unwrap();
        assert_eq!(committed.inserted_count, 3);

        // Re-importing same CSV yields 0 new rows and 3 duplicates.
        let preview2 = core.preview_csv_import(csv).unwrap();
        assert_eq!(preview2.new_rows.len(), 0);
        assert_eq!(preview2.duplicate_count, 3);

        // 1-click Undo removes the entire batch.
        let undone = core.undo_import_batch(&committed.batch_id).unwrap();
        assert_eq!(undone.deleted_transactions, 3);
    }

    #[test]
    fn fifo_enforces_folio_isolation_and_section_112a_exemption() {
        let core = PortfolioCore::open_in_memory().unwrap();
        let mut policy = PolicyConfig::preset_balanced();
        policy.buckets[0].schemes.push(SchemeRule {
            isin: "INF879O01027".to_string(),
            name: "Parag Parikh Flexi Cap".to_string(),
            weight_bps: 10_000,
            band_lower_bps: 0,
            band_upper_bps: 0,
            tax_category: TaxCategory::EquityDomestic,
            exit_load_days: 730,
        });
        core.save_policy(policy).unwrap();
        let csv = "\
folio,isin,date,type,units,amount
FOLIO_A,INF879O01027,2024-01-01,BUY,100.000000,10000.00
FOLIO_A,INF879O01027,2025-06-01,BUY,100.000000,15000.00
FOLIO_A,INF879O01027,2026-08-01,SELL,50.000000,20000.00
FOLIO_B,INF879O01027,2025-01-01,BUY,20.000000,4000.00
";
        core.commit_csv_import(csv, "test").unwrap();
        let nav = "Scheme Code;ISIN Div Payout/ISIN Growth;ISIN Div Reinvestment;Scheme Name;Net Asset Value;Date\n\
122639;INF879O01027;-;Test Fund;250.00;2026-12-27\n";
        core.ingest_amfi_nav_txt(nav).unwrap();

        // Active FY for 2026-12-27 is FY2026-27 (2026-04-01 .. 2027-03-31).
        let summary = core.get_fifo_tax_summary("2026-12-27").unwrap();
        // Sold 50 units in FY2026-27 from FOLIO_A's oldest lot (2024-01-01, cost 5,000, proceeds 20,000 => LTCG 15,000).
        assert_eq!(summary.realized_ltcg_paise, 1_500_000);
        assert_eq!(summary.realized_stcg_paise, 0);
        assert_eq!(summary.exemption_limit_paise, 12_500_000);
        assert_eq!(summary.exemption_used_paise, 1_500_000);
        assert_eq!(summary.exemption_remaining_paise, 11_000_000);

        // Next FY (2027-04-15) must reset realized FY2026-27 gains to zero!
        let next_fy = core.get_fifo_tax_summary("2027-04-15").unwrap();
        assert_eq!(next_fy.realized_ltcg_paise, 0);
        assert_eq!(next_fy.exemption_remaining_paise, 12_500_000);

        // Open lots: 50 remaining in FOLIO_A lot 1, 100 in FOLIO_A lot 2, 20 untouched in FOLIO_B.
        assert_eq!(summary.open_lots.len(), 3);
        assert_eq!(summary.open_lots[0].folio_no, "FOLIO_A");
        assert_eq!(summary.open_lots[0].units_micros, 50_000_000);
        assert!(summary.open_lots[0].is_ltcg);
        assert!(summary.open_lots[0].harvest_eligible);
        assert_eq!(summary.open_lots[2].folio_no, "FOLIO_B");
        assert_eq!(summary.open_lots[2].units_micros, 20_000_000);
    }

    #[test]
    fn bucket_suggester_and_cas_parser_extract_folio_and_suggest_buckets() {
        let cas = "\
Folio No: 12345678 / 90
Parag Parikh Flexi Cap Fund - Direct Plan - Growth - ISIN: INF879O01027
15-Jan-2026 Purchase 10000.00 120.500 82.9875 120.500
Folio No: 99887766
Nippon India Small Cap Fund - Direct Plan - Growth - ISIN: INF204K01K15
20-Feb-2026 SIP Purchase 5000.00 30.250 165.2893 30.250
";
        let parsed = cas_parser::parse_cas_text(cas);
        assert_eq!(parsed.schemes.len(), 2);
        assert_eq!(parsed.transactions.len(), 2);
        assert_eq!(parsed.schemes[0].folio_no, "12345678/90");
        assert_eq!(
            parsed.schemes[0].suggestion.suggested_bucket_id,
            "large_cap"
        );
        assert_eq!(
            parsed.schemes[1].suggestion.suggested_bucket_id,
            "small_cap"
        );
        assert_eq!(parsed.transactions[0].tx_date, "2026-01-15");
        assert_eq!(parsed.transactions[0].amount_paise, 1_000_000);
        assert_eq!(parsed.transactions[0].units_micros, 120_500_000);
        assert_eq!(
            bucket_suggest::suggest_bucket("Axis Long Term Equity ELSS Tax Saver")
                .suggested_bucket_id,
            "excluded_elss"
        );
    }
}

#[cfg(test)]
mod audit_regressions {
    use super::*;

    fn core(rows: &str) -> PortfolioCore {
        let c = PortfolioCore::open_in_memory().unwrap();
        c.commit_csv_import(&format!("folio,isin,date,type,units,amount\n{rows}"), "t")
            .unwrap();
        c
    }

    #[test]
    fn types_and_dates_are_not_guessed() {
        let p = core("")
            .preview_csv_import(
                "isin,date,type,units,amount\n\
INFA,2026-01-01,SIP Registered Purchase,1,100\nINFA,2026-01-02,Transferred In,1,100\n\
INFA,05-01-2026,BUY,1,100\nINFA,2026-02-30,BUY,1,100\n",
            )
            .unwrap();
        assert_eq!(p.new_rows.len(), 1);
        assert_eq!(p.new_rows[0].tx_type, "BUY");
        assert_eq!(p.warnings.len(), 3);
    }

    #[test]
    fn exactly_twelve_months_is_short_term() {
        let s = core("1,INFA,2025-01-01,BUY,10,1000\n1,INFA,2026-01-01,SELL,10,2000\n")
            .get_fifo_tax_summary("2026-02-01")
            .unwrap();
        assert_eq!((s.realized_stcg_paise, s.realized_ltcg_paise), (100_000, 0));
    }

    #[test]
    fn oversell_reports_reconciliation_error_without_crashing() {
        let s = core("1,INFA,2026-04-02,SELL,10,2000\n")
            .get_fifo_tax_summary("2026-05-01")
            .unwrap();
        assert_eq!(s.reconciliation_errors.len(), 1);
        assert!(s.reconciliation_errors[0].contains("INFA"));
    }

    #[test]
    fn latest_nav_date_is_chronological() {
        let c = core("");
        let s = c
            .ingest_amfi_nav_txt(
                "1;INF000000001;-;X;1.00;31-Jan-2020\n2;INF000000002;-;Y;1.00;01-Dec-2026",
            )
            .unwrap();
        assert_eq!(s.latest_nav_date.as_deref(), Some("2026-12-01"));
    }

    #[test]
    fn huge_amounts_are_rejected_without_panicking() {
        let v = models::BucketValuation {
            bucket_id: "large_cap".into(),
            name: "L".into(),
            current_value_paise: i64::MAX,
        };
        assert!(core("").plan_fresh_inflow(&[v], 1).is_err());
    }

    #[test]
    fn xirr_computes_real_annualized_return_and_totals() {
        let core = PortfolioCore::open_in_memory().unwrap();
        let csv = "\
folio,isin,date,type,units,amount
1,INF879O01027,2025-12-27,BUY,100.000000,10000.00
";
        core.commit_csv_import(csv, "test").unwrap();
        core.ingest_amfi_nav_txt(
            "1;INF879O01027;-;Test Fund;Direct Plan;Growth;110.0000;27-Dec-2026\n",
        )
        .unwrap();
        let s = core.get_fifo_tax_summary("2026-12-27").unwrap();
        assert_eq!(s.total_invested_paise, 1_000_000);
        assert_eq!(s.total_current_value_paise, 1_100_000);
        // 10,000 -> 11,000 in exactly 365 days = 10.00% (1000 bps).
        assert_eq!(s.xirr_bps, Some(1_000));
    }

    #[test]
    fn amfi_nav_parser_supports_eight_column_portal_format() {
        let sample = "\
Scheme Code;ISIN Div Payout/ ISIN Growth;ISIN Div Reinvestment;Scheme Name;Plan;Option;Net Asset Value;Date
135762;INF846K01WO1;-;Axis Children's Fund;Direct Plan;Growth Option;31.4089;24-Dec-2026
135765;INF846K01WP8;-;Axis Children's Fund;Direct Plan;IDCW Option;28.9332;24-Dec-2026
";
        let core = PortfolioCore::open_in_memory().unwrap();
        let status = core.ingest_amfi_nav_txt(sample).unwrap();
        assert_eq!(status.cached_count, 2);
        assert_eq!(status.latest_nav_date.as_deref(), Some("2026-12-24"));
    }

    #[test]
    fn nav_preserves_four_decimals_without_truncation() {
        let c = core("1,INF879O01027,2026-01-01,BUY,100,8000\n");
        c.ingest_amfi_nav_txt("1;INF879O01027;-;Test;84.5678;26-Dec-2026")
            .unwrap();
        let s = c.get_fifo_tax_summary("2026-12-27").unwrap();
        assert_eq!(s.open_lots[0].current_value_paise, Some(845_678));
    }

    #[test]
    fn stale_flag_checks_nav_age() {
        assert!(nav::is_nav_date_stale(None, "2026-12-27"));
        assert!(nav::is_nav_date_stale(Some("2026-12-20"), "2026-12-27"));
        assert!(!nav::is_nav_date_stale(Some("2026-12-26"), "2026-12-27"));
    }

    #[test]
    fn non_equity_and_unmapped_do_not_get_112a_exemption_and_dividends_are_tracked() {
        use policy::{SchemeRule, TaxCategory};
        let c = PortfolioCore::open_in_memory().unwrap();
        let mut p = PolicyConfig::preset_balanced();
        p.buckets[3].schemes.push(SchemeRule {
            isin: "INFDEBT00001".into(),
            name: "Debt Fund".into(),
            weight_bps: 10_000,
            band_lower_bps: 0,
            band_upper_bps: 0,
            tax_category: TaxCategory::Debt50Aa,
            exit_load_days: 0,
        });
        c.save_policy(p).unwrap();
        c.commit_csv_import(
            "folio,isin,date,type,units,amount\n\
1,INFDEBT00001,2023-05-01,BUY,10,1000\n\
1,INFDEBT00001,2026-06-01,SELL,10,2000\n\
1,INFUNMAPPED1,2024-01-01,BUY,10,1000\n\
1,INFUNMAPPED1,2026-06-01,SELL,10,2500\n\
1,INFUNMAPPED1,2026-07-01,DIVIDEND,0,300\n",
            "t",
        )
        .unwrap();
        let s = c.get_fifo_tax_summary("2026-12-27").unwrap();
        // Post-2023-04-01 debt is short-term (1000 gain).
        assert_eq!(s.realized_stcg_paise, 100_000);
        // Unmapped held >24m is LTCG (1500 gain), NOT eligible for Sec 112A exemption.
        assert_eq!(s.realized_ltcg_paise, 150_000);
        assert_eq!(s.exemption_used_paise, 0);
        assert_eq!(s.unmapped_isins, vec!["INFUNMAPPED1".to_string()]);
        assert_eq!(s.realized_dividend_paise, 30_000);
    }
}

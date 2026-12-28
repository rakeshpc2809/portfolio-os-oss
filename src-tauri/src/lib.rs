use portfolio_core::PortfolioCore;
use portfolio_core::csv_import::{CsvCommitResult, CsvImportPreview};
use portfolio_core::fifo::FifoTaxSummary;
use portfolio_core::models::{
    BucketValuation, DemoSummary, FireProfile, HealthInfo, UndoImportResult,
};
use portfolio_core::nav::NavCacheStatus;
use portfolio_core::policy::PolicyConfig;
use portfolio_core::rebalance::RebalancePlan;
use tauri::{Manager, State};

#[tauri::command(rename_all = "snake_case")]
fn get_health(core: State<'_, PortfolioCore>) -> HealthInfo {
    core.health(false)
}

#[tauri::command(rename_all = "snake_case")]
fn get_demo_summary(core: State<'_, PortfolioCore>) -> DemoSummary {
    core.demo_summary()
}

#[tauri::command(rename_all = "snake_case")]
fn get_fire_profile(core: State<'_, PortfolioCore>) -> Result<FireProfile, String> {
    core.get_fire_profile()
}

#[tauri::command(rename_all = "snake_case")]
fn save_fire_profile(
    core: State<'_, PortfolioCore>,
    profile: FireProfile,
) -> Result<FireProfile, String> {
    core.save_fire_profile(profile)
}

#[tauri::command(rename_all = "snake_case")]
fn get_policy(core: State<'_, PortfolioCore>) -> Result<PolicyConfig, String> {
    core.get_policy()
}

#[tauri::command(rename_all = "snake_case")]
fn save_policy(
    core: State<'_, PortfolioCore>,
    policy: PolicyConfig,
) -> Result<PolicyConfig, String> {
    core.save_policy(policy)
}

#[tauri::command(rename_all = "snake_case")]
fn get_policy_presets(core: State<'_, PortfolioCore>) -> Vec<PolicyConfig> {
    core.get_policy_presets()
}

#[tauri::command(rename_all = "snake_case")]
fn plan_fresh_inflow(
    core: State<'_, PortfolioCore>,
    valuations: Vec<BucketValuation>,
    inflow_paise: i64,
) -> Result<RebalancePlan, String> {
    core.plan_fresh_inflow(&valuations, inflow_paise)
}

#[tauri::command(rename_all = "snake_case")]
fn build_trim_waterfall(
    core: State<'_, PortfolioCore>,
    as_of_date: String,
    target_trim_paise: i64,
    urgent: bool,
    allow_taxable: bool,
) -> Result<portfolio_core::rebalance::WaterfallResult, String> {
    core.build_trim_waterfall(&as_of_date, target_trim_paise, urgent, allow_taxable)
}

#[tauri::command(rename_all = "snake_case")]
fn preview_csv_import(
    core: State<'_, PortfolioCore>,
    csv_text: String,
) -> Result<CsvImportPreview, String> {
    core.preview_csv_import(&csv_text)
}

#[tauri::command(rename_all = "snake_case")]
fn commit_csv_import(
    core: State<'_, PortfolioCore>,
    csv_text: String,
    source: String,
) -> Result<CsvCommitResult, String> {
    core.commit_csv_import(&csv_text, &source)
}

#[tauri::command(rename_all = "snake_case")]
fn undo_import_batch(
    core: State<'_, PortfolioCore>,
    batch_id: String,
) -> Result<UndoImportResult, String> {
    core.undo_import_batch(&batch_id)
}

#[tauri::command(rename_all = "snake_case")]
fn clear_all_transactions(core: State<'_, PortfolioCore>) -> Result<usize, String> {
    core.clear_all_transactions()
}

#[tauri::command(rename_all = "snake_case")]
fn get_nav_cache_status(core: State<'_, PortfolioCore>) -> Result<NavCacheStatus, String> {
    core.get_nav_cache_status()
}

#[tauri::command(rename_all = "snake_case")]
fn ingest_amfi_nav_txt(
    core: State<'_, PortfolioCore>,
    nav_txt: String,
) -> Result<NavCacheStatus, String> {
    core.ingest_amfi_nav_txt(&nav_txt)
}

#[tauri::command(async, rename_all = "snake_case")]
fn sync_amfi_navs(core: State<'_, PortfolioCore>) -> Result<NavCacheStatus, String> {
    core.sync_amfi_navs()
}

#[tauri::command(rename_all = "snake_case")]
fn get_fifo_tax_summary(
    core: State<'_, PortfolioCore>,
    as_of_date: String,
) -> Result<FifoTaxSummary, String> {
    core.get_fifo_tax_summary(&as_of_date)
}

#[tauri::command(async, rename_all = "snake_case")]
fn parse_cas_pdf(
    core: State<'_, PortfolioCore>,
    pdf_bytes: Vec<u8>,
    password: String,
) -> Result<portfolio_core::cas_parser::ParsedCasText, String> {
    core.parse_cas_pdf(&pdf_bytes, &password)
}

#[tauri::command(rename_all = "snake_case")]
fn commit_parsed_transactions(
    core: State<'_, PortfolioCore>,
    rows: Vec<portfolio_core::csv_import::ParsedTx>,
    source: String,
) -> Result<CsvCommitResult, String> {
    core.commit_parsed_transactions(&rows, &source)
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("failed to resolve app data directory: {e}"))?;
            let db_path = data_dir.join("tax_ledger.db");
            let core = PortfolioCore::open(&db_path)
                .map_err(|e| format!("failed to open SQLite database: {e}"))?;
            app.manage(core);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_health,
            get_demo_summary,
            get_fire_profile,
            save_fire_profile,
            get_policy,
            save_policy,
            get_policy_presets,
            plan_fresh_inflow,
            build_trim_waterfall,
            preview_csv_import,
            commit_csv_import,
            undo_import_batch,
            clear_all_transactions,
            get_nav_cache_status,
            ingest_amfi_nav_txt,
            sync_amfi_navs,
            get_fifo_tax_summary,
            parse_cas_pdf,
            commit_parsed_transactions,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Portfolio OS desktop app"); // agy-allow-expect
}

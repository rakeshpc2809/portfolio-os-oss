use portfolio_core::csv_import::{CsvCommitResult, CsvImportPreview};
use portfolio_core::fifo::FifoTaxSummary;
use portfolio_core::models::{BucketValuation, DemoSummary, HealthInfo, UndoImportResult};
use portfolio_core::nav::NavCacheStatus;
use portfolio_core::policy::PolicyConfig;
use portfolio_core::rebalance::RebalancePlan;
use portfolio_core::{PortfolioCore, WorkspaceSnapshot};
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
fn run_sip_projection(
    core: State<'_, PortfolioCore>,
    req: portfolio_core::projector::ProjectionRequest,
) -> Result<portfolio_core::projector::ProjectionResult, String> {
    core.run_sip_projection(&req)
}

#[tauri::command(rename_all = "snake_case")]
async fn get_workspace_snapshot(
    core: State<'_, PortfolioCore>,
    as_of_date: String,
    inflow_paise: i64,
) -> Result<WorkspaceSnapshot, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        core.get_workspace_snapshot(&as_of_date, inflow_paise)
    })
    .await
    .map_err(|e| format!("Snapshot worker failed: {e}"))?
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
async fn build_trim_waterfall(
    core: State<'_, PortfolioCore>,
    as_of_date: String,
    target_trim_paise: i64,
    urgent: bool,
    allow_taxable: bool,
) -> Result<portfolio_core::rebalance::WaterfallResult, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        core.build_trim_waterfall(&as_of_date, target_trim_paise, urgent, allow_taxable)
    })
    .await
    .map_err(|e| format!("Waterfall worker failed: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn preview_csv_import(
    core: State<'_, PortfolioCore>,
    csv_text: String,
) -> Result<CsvImportPreview, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.preview_csv_import(&csv_text))
        .await
        .map_err(|e| format!("CSV preview worker failed: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn commit_csv_import(
    core: State<'_, PortfolioCore>,
    csv_text: String,
    source: String,
) -> Result<CsvCommitResult, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.commit_csv_import(&csv_text, &source))
        .await
        .map_err(|e| format!("CSV commit worker failed: {e}"))?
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
async fn export_ledger_backup(core: State<'_, PortfolioCore>) -> Result<Vec<u8>, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.export_backup_bytes())
        .await
        .map_err(|e| format!("Backup worker failed: {e}"))?
}

#[tauri::command]
async fn restore_ledger_backup(
    core: State<'_, PortfolioCore>,
    request: tauri::ipc::Request<'_>,
) -> Result<usize, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected raw SQLite backup bytes.".to_string());
    };
    let backup_bytes = bytes.clone();
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.restore_from_bytes(&backup_bytes))
        .await
        .map_err(|e| format!("Restore worker failed: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
fn get_nav_cache_status(core: State<'_, PortfolioCore>) -> Result<NavCacheStatus, String> {
    core.get_nav_cache_status()
}

#[tauri::command(rename_all = "snake_case")]
async fn ingest_amfi_nav_txt(
    core: State<'_, PortfolioCore>,
    nav_txt: String,
) -> Result<NavCacheStatus, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.ingest_amfi_nav_txt(&nav_txt))
        .await
        .map_err(|e| format!("NAV ingest worker failed: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn sync_amfi_navs(core: State<'_, PortfolioCore>) -> Result<NavCacheStatus, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.sync_amfi_navs())
        .await
        .map_err(|e| format!("AMFI sync worker failed: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
async fn get_fifo_tax_summary(
    core: State<'_, PortfolioCore>,
    as_of_date: String,
) -> Result<FifoTaxSummary, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.get_fifo_tax_summary(&as_of_date))
        .await
        .map_err(|e| format!("FIFO worker failed: {e}"))?
}

#[tauri::command]
async fn parse_cas_pdf(
    core: State<'_, PortfolioCore>,
    request: tauri::ipc::Request<'_>,
) -> Result<portfolio_core::cas_parser::ParsedCasText, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected raw PDF bytes.".to_string());
    };
    if bytes.len() > portfolio_core::cas_parser::MAX_PDF_BYTES {
        return Err("PDF exceeds 15 MB safety limit.".to_string());
    }
    let pdf_bytes = bytes.clone();
    let raw_pw = if let Some(b64) = request
        .headers()
        .get("x-cas-password-b64")
        .and_then(|v| v.to_str().ok())
    {
        decode_base64_utf8(b64).unwrap_or_default()
    } else {
        request
            .headers()
            .get("x-cas-password")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string()
    };
    let password = zeroize::Zeroizing::new(raw_pw);
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.parse_cas_pdf(&pdf_bytes, &password))
        .await
        .map_err(|e| format!("PDF worker failed: {e}"))?
}

fn decode_base64_utf8(input: &str) -> Result<String, ()> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err(()),
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    String::from_utf8(out).map_err(|_| ())
}

#[tauri::command(rename_all = "snake_case")]
async fn commit_parsed_transactions(
    core: State<'_, PortfolioCore>,
    rows: Vec<portfolio_core::csv_import::ParsedTx>,
    source: String,
) -> Result<CsvCommitResult, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.commit_parsed_transactions(&rows, &source))
        .await
        .map_err(|e| format!("CAS commit worker failed: {e}"))?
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
            get_policy,
            save_policy,
            get_policy_presets,
            run_sip_projection,
            get_workspace_snapshot,
            plan_fresh_inflow,
            build_trim_waterfall,
            preview_csv_import,
            commit_csv_import,
            undo_import_batch,
            clear_all_transactions,
            export_ledger_backup,
            restore_ledger_backup,
            get_nav_cache_status,
            ingest_amfi_nav_txt,
            sync_amfi_navs,
            get_fifo_tax_summary,
            parse_cas_pdf,
            commit_parsed_transactions,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Portfolio OS desktop app"); // allow-expect
}

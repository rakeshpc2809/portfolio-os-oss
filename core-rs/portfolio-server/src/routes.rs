use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use portfolio_core::PortfolioCore;
use portfolio_core::WorkspaceSnapshot;
use portfolio_core::csv_import::{CsvCommitResult, CsvImportPreview};
use portfolio_core::fifo::FifoTaxSummary;
use portfolio_core::models::{BucketValuation, DemoSummary, HealthInfo, UndoImportResult};
use portfolio_core::nav::NavCacheStatus;
use portfolio_core::policy::PolicyConfig;
use portfolio_core::rebalance::RebalancePlan;
use serde::Deserialize;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::config::ServerConfig;

#[derive(Clone)]
pub struct AppState {
    pub config: ServerConfig,
    pub core: PortfolioCore,
}

#[derive(Debug, Deserialize)]
pub struct PlanInflowRequest {
    pub valuations: Vec<BucketValuation>,
    pub inflow_paise: i64,
}

#[derive(Debug, Deserialize)]
pub struct TrimWaterfallRequest {
    pub as_of_date: String,
    pub target_trim_paise: i64,
    #[serde(default)]
    pub urgent: bool,
    #[serde(default = "default_allow_taxable")]
    pub allow_taxable: bool,
}

fn default_allow_taxable() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct CsvImportRequest {
    pub csv_text: String,
    #[serde(default = "default_csv_source")]
    pub source: String,
}

fn default_csv_source() -> String {
    "generic_csv".to_string()
}

#[derive(Debug, Deserialize)]
pub struct CasParseRequest {
    pub pdf_base64: String,
    #[serde(default)]
    pub password: String,
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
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
            _ => return Err("Invalid base64 character in PDF payload.".to_string()),
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
pub struct CasCommitRequest {
    pub rows: Vec<portfolio_core::csv_import::ParsedTx>,
    #[serde(default = "default_cas_source")]
    pub source: String,
}

fn default_cas_source() -> String {
    "cas_pdf".to_string()
}

#[derive(Debug, Deserialize)]
pub struct NavIngestRequest {
    pub nav_txt: String,
}

#[derive(Debug, Deserialize)]
pub struct FifoSummaryQuery {
    pub as_of: String,
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceSnapshotQuery {
    pub as_of: String,
    #[serde(default)]
    pub inflow_paise: i64,
}

/// Constant-time byte comparison to avoid timing leaks on bearer tokens.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.ct_eq(b).into()
}

fn is_allowed_host(headers: &HeaderMap, port: u16) -> bool {
    let Some(host_val) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let h = host_val.trim().to_ascii_lowercase();
    h == format!("127.0.0.1:{port}")
        || h == format!("localhost:{port}")
        || h == format!("[::1]:{port}")
}

/// Security middleware: blocks DNS rebinding via strict `Host` check and enforces
/// constant-time Bearer token auth on all endpoints except `/api/v1/health`.
async fn security_guard(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if !is_allowed_host(req.headers(), state.config.port) {
        return Err(StatusCode::FORBIDDEN);
    }

    let path = req.uri().path();
    if path == "/api/v1/health" {
        return Ok(next.run(req).await);
    }

    let Some(expected) = state.config.api_auth_token.as_deref() else {
        return Err(StatusCode::UNAUTHORIZED);
    };
    let provided = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim);

    match provided {
        Some(tok) if ct_eq(tok.as_bytes(), expected.as_bytes()) => {}
        _ => return Err(StatusCode::UNAUTHORIZED),
    }

    let mut resp = next.run(req).await;
    let resp_headers = resp.headers_mut();
    resp_headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    resp_headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    resp_headers.insert(
        header::REFERRER_POLICY,
        header::HeaderValue::from_static("no-referrer"),
    );
    Ok(resp)
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/demo/summary", get(demo_summary))
        .route("/api/v1/workspace-snapshot", get(get_workspace_snapshot))
        .route("/api/v1/policy", get(get_policy).put(save_policy))
        .route("/api/v1/policy/presets", get(get_policy_presets))
        .route("/api/v1/projector/run", post(run_sip_projection))
        .route("/api/v1/rebalance/plan", post(plan_fresh_inflow))
        .route("/api/v1/rebalance/waterfall", post(build_trim_waterfall))
        .route(
            "/api/v1/imports/csv/preview",
            post(preview_csv_import).layer(DefaultBodyLimit::max(15 * 1024 * 1024)),
        )
        .route(
            "/api/v1/imports/csv/commit",
            post(commit_csv_import).layer(DefaultBodyLimit::max(15 * 1024 * 1024)),
        )
        .route(
            "/api/v1/imports/cas/parse",
            post(parse_cas_pdf).layer(DefaultBodyLimit::max(25 * 1024 * 1024)),
        )
        .route(
            "/api/v1/imports/cas/commit",
            post(commit_parsed_transactions).layer(DefaultBodyLimit::max(15 * 1024 * 1024)),
        )
        .route("/api/v1/imports/{batch_id}", delete(undo_import_batch))
        .route("/api/v1/transactions", delete(clear_all_transactions))
        .route("/api/v1/backup/export", get(export_ledger_backup))
        .route(
            "/api/v1/backup/restore",
            post(restore_ledger_backup).layer(DefaultBodyLimit::max(50 * 1024 * 1024)),
        )
        .route("/api/v1/nav/status", get(get_nav_cache_status))
        .route(
            "/api/v1/nav/ingest",
            post(ingest_amfi_nav_txt).layer(DefaultBodyLimit::max(15 * 1024 * 1024)),
        )
        .route("/api/v1/nav/sync", post(sync_amfi_navs))
        .route("/api/v1/tax/fifo-summary", get(get_fifo_tax_summary))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security_guard,
        ))
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> Json<HealthInfo> {
    Json(state.core.health(state.config.api_auth_token.is_some()))
}

async fn demo_summary(State(state): State<AppState>) -> Json<DemoSummary> {
    Json(state.core.demo_summary())
}

async fn get_workspace_snapshot(
    State(state): State<AppState>,
    Query(query): Query<WorkspaceSnapshotQuery>,
) -> Result<Json<WorkspaceSnapshot>, (StatusCode, String)> {
    tokio::task::spawn_blocking(move || {
        state
            .core
            .get_workspace_snapshot(&query.as_of, query.inflow_paise)
    })
    .await
    .map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Internal error".to_string(),
        )
    })?
    .map(Json)
    .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

async fn get_policy(State(state): State<AppState>) -> Result<Json<PolicyConfig>, StatusCode> {
    state
        .core
        .get_policy()
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn save_policy(
    State(state): State<AppState>,
    Json(policy): Json<PolicyConfig>,
) -> Result<Json<PolicyConfig>, (StatusCode, String)> {
    state
        .core
        .save_policy(policy)
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

async fn get_policy_presets(State(state): State<AppState>) -> Json<Vec<PolicyConfig>> {
    Json(state.core.get_policy_presets())
}

async fn run_sip_projection(
    State(state): State<AppState>,
    Json(req): Json<portfolio_core::projector::ProjectionRequest>,
) -> Result<Json<portfolio_core::projector::ProjectionResult>, (StatusCode, String)> {
    state
        .core
        .run_sip_projection(&req)
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

async fn plan_fresh_inflow(
    State(state): State<AppState>,
    Json(req): Json<PlanInflowRequest>,
) -> Result<Json<RebalancePlan>, (StatusCode, String)> {
    state
        .core
        .plan_fresh_inflow(&req.valuations, req.inflow_paise)
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

async fn build_trim_waterfall(
    State(state): State<AppState>,
    Json(req): Json<TrimWaterfallRequest>,
) -> Result<Json<portfolio_core::rebalance::WaterfallResult>, (StatusCode, String)> {
    state
        .core
        .build_trim_waterfall(
            &req.as_of_date,
            req.target_trim_paise,
            req.urgent,
            req.allow_taxable,
        )
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

async fn preview_csv_import(
    State(state): State<AppState>,
    Json(req): Json<CsvImportRequest>,
) -> Result<Json<CsvImportPreview>, (StatusCode, String)> {
    state
        .core
        .preview_csv_import(&req.csv_text)
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

async fn commit_csv_import(
    State(state): State<AppState>,
    Json(req): Json<CsvImportRequest>,
) -> Result<Json<CsvCommitResult>, (StatusCode, String)> {
    state
        .core
        .commit_csv_import(&req.csv_text, &req.source)
        .map(Json)
        .map_err(|msg| (StatusCode::INTERNAL_SERVER_ERROR, msg))
}

async fn parse_cas_pdf(
    State(state): State<AppState>,
    Json(req): Json<CasParseRequest>,
) -> Result<Json<portfolio_core::cas_parser::ParsedCasText>, (StatusCode, String)> {
    let bytes = decode_base64(&req.pdf_base64).map_err(|msg| (StatusCode::BAD_REQUEST, msg))?;
    let password = Zeroizing::new(req.password);
    tokio::task::spawn_blocking(move || state.core.parse_cas_pdf(&bytes, &password))
        .await
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Internal error".to_string(),
            )
        })?
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

async fn commit_parsed_transactions(
    State(state): State<AppState>,
    Json(req): Json<CasCommitRequest>,
) -> Result<Json<CsvCommitResult>, (StatusCode, String)> {
    state
        .core
        .commit_parsed_transactions(&req.rows, &req.source)
        .map(Json)
        .map_err(|msg| (StatusCode::INTERNAL_SERVER_ERROR, msg))
}

async fn undo_import_batch(
    State(state): State<AppState>,
    Path(batch_id): Path<String>,
) -> Result<Json<UndoImportResult>, (StatusCode, String)> {
    state
        .core
        .undo_import_batch(&batch_id)
        .map(Json)
        .map_err(|msg| (StatusCode::INTERNAL_SERVER_ERROR, msg))
}

async fn clear_all_transactions(
    State(state): State<AppState>,
) -> Result<Json<usize>, (StatusCode, String)> {
    state
        .core
        .clear_all_transactions()
        .map(Json)
        .map_err(|msg| (StatusCode::INTERNAL_SERVER_ERROR, msg))
}

async fn export_ledger_backup(
    State(state): State<AppState>,
) -> Result<Response, (StatusCode, String)> {
    let bytes = tokio::task::spawn_blocking(move || state.core.export_backup_bytes())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|msg| (StatusCode::INTERNAL_SERVER_ERROR, msg))?;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/vnd.sqlite3")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"tax_ledger_backup.db\"",
        )
        .body(axum::body::Body::from(bytes))
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn restore_ledger_backup(
    State(state): State<AppState>,
    body: axum::body::Bytes,
) -> Result<Json<usize>, (StatusCode, String)> {
    tokio::task::spawn_blocking(move || state.core.restore_from_bytes(&body))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

async fn get_nav_cache_status(
    State(state): State<AppState>,
) -> Result<Json<NavCacheStatus>, (StatusCode, String)> {
    state
        .core
        .get_nav_cache_status()
        .map(Json)
        .map_err(|msg| (StatusCode::INTERNAL_SERVER_ERROR, msg))
}

async fn ingest_amfi_nav_txt(
    State(state): State<AppState>,
    Json(req): Json<NavIngestRequest>,
) -> Result<Json<NavCacheStatus>, (StatusCode, String)> {
    tokio::task::spawn_blocking(move || state.core.ingest_amfi_nav_txt(&req.nav_txt))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

async fn sync_amfi_navs(
    State(state): State<AppState>,
) -> Result<Json<NavCacheStatus>, (StatusCode, String)> {
    tokio::task::spawn_blocking(move || state.core.sync_amfi_navs())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_GATEWAY, msg))
}

async fn get_fifo_tax_summary(
    State(state): State<AppState>,
    Query(query): Query<FifoSummaryQuery>,
) -> Result<Json<FifoTaxSummary>, (StatusCode, String)> {
    state
        .core
        .get_fifo_tax_summary(&query.as_of)
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

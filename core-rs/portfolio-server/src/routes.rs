use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use portfolio_core::PortfolioCore;
use portfolio_core::csv_import::{CsvCommitResult, CsvImportPreview};
use portfolio_core::fifo::FifoTaxSummary;
use portfolio_core::models::{
    BucketValuation, DemoSummary, FireProfile, HealthInfo, UndoImportResult,
};
use portfolio_core::nav::NavCacheStatus;
use portfolio_core::policy::PolicyConfig;
use portfolio_core::rebalance::RebalancePlan;
use serde::Deserialize;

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
pub struct CsvImportRequest {
    pub csv_text: String,
    #[serde(default = "default_csv_source")]
    pub source: String,
}

fn default_csv_source() -> String {
    "generic_csv".to_string()
}

#[derive(Debug, Deserialize)]
pub struct NavIngestRequest {
    pub nav_txt: String,
}

#[derive(Debug, Deserialize)]
pub struct FifoSummaryQuery {
    pub as_of: String,
}

/// Constant-time byte comparison to avoid timing leaks on bearer tokens.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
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

    if let Some(expected) = state.config.api_auth_token.as_deref() {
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
    }

    Ok(next.run(req).await)
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/demo/summary", get(demo_summary))
        .route(
            "/api/v1/fire/profile",
            get(get_fire_profile).post(save_fire_profile),
        )
        .route("/api/v1/policy", get(get_policy).put(save_policy))
        .route("/api/v1/policy/presets", get(get_policy_presets))
        .route("/api/v1/rebalance/plan", post(plan_fresh_inflow))
        .route("/api/v1/imports/csv/preview", post(preview_csv_import))
        .route("/api/v1/imports/csv/commit", post(commit_csv_import))
        .route("/api/v1/imports/{batch_id}", delete(undo_import_batch))
        .route("/api/v1/nav/status", get(get_nav_cache_status))
        .route("/api/v1/nav/ingest", post(ingest_amfi_nav_txt))
        .route("/api/v1/nav/sync", post(sync_amfi_navs))
        .route("/api/v1/tax/fifo-summary", get(get_fifo_tax_summary))
        .layer(middleware::from_fn_with_state(state.clone(), security_guard))
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> Json<HealthInfo> {
    Json(state.core.health(state.config.api_auth_token.is_some()))
}

async fn demo_summary(State(state): State<AppState>) -> Json<DemoSummary> {
    Json(state.core.demo_summary())
}

async fn get_fire_profile(State(state): State<AppState>) -> Result<Json<FireProfile>, StatusCode> {
    state
        .core
        .get_fire_profile()
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn save_fire_profile(
    State(state): State<AppState>,
    Json(profile): Json<FireProfile>,
) -> Result<Json<FireProfile>, (StatusCode, String)> {
    state
        .core
        .save_fire_profile(profile)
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
    state
        .core
        .ingest_amfi_nav_txt(&req.nav_txt)
        .map(Json)
        .map_err(|msg| (StatusCode::INTERNAL_SERVER_ERROR, msg))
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

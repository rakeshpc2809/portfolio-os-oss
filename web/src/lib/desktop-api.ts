/**
 * Dual-mode client bridge for Portfolio OS Option A:
 * - Inside Tauri v2 desktop app: invokes `portfolio-core` directly in-process via IPC.
 * - Inside browser/dev mode: falls back cleanly to the optional `portfolio-server` HTTP API.
 */

export type TaxJurisdiction = 'IN' | 'NONE';
export type BucketRole = 'ACTIVE' | 'LEGACY_PHASE_OUT' | 'EXCLUDED';
export type DriftMode = 'ABSOLUTE_BAND' | 'RELATIVE_BAND' | 'BOTH';

export interface BucketConfig {
  id: string;
  name: string;
  color: string;
  role: BucketRole;
  target_bps: number;
  band_lower_bps: number;
  band_upper_bps: number;
  is_liquid_sink: boolean;
  schemes: Array<{
    isin: string;
    name: string;
    weight_bps: number;
    band_lower_bps?: number;
    band_upper_bps?: number;
    tax_category: string;
    exit_load_days: number;
  }>;
}

export interface PolicyConfig {
  preset_id: string | null;
  base_currency: string;
  tax_jurisdiction: TaxJurisdiction;
  buckets: BucketConfig[];
  triggers: {
    mode: DriftMode;
    relative_band_bps: number;
    cooldown_days: number;
    min_trade_paise: number;
    harmful_loss_harvest_guard: boolean;
    scheduled_harvest_months: number[];
    liquid_hard_cap_bps?: number;
    taxable_trim_fraction_bps?: number;
    marginal_slab_bps?: number;
  };
}

export interface BucketValuation {
  bucket_id: string;
  name: string;
  current_value_paise: number;
}

export interface BucketPlanRow {
  bucket_id: string;
  name: string;
  current_value_paise: number;
  current_bps: number;
  target_bps: number;
  after_inflow_bps: number;
  status: 'UNDERWEIGHT' | 'BALANCED' | 'OVERWEIGHT';
  suggested_buy_paise: number;
  suggested_sell_paise: number;
}

export interface TrimRouteAllocation {
  target_bucket_id: string;
  target_bucket_name: string;
  amount_paise: number;
  reason: string;
}

export interface RebalancePlan {
  active_corpus_paise: number;
  inflow_paise: number;
  unallocated_cash_paise: number;
  verdict: string;
  rows: BucketPlanRow[];
  trim_routes?: TrimRouteAllocation[];
  trim_cash_overflow_paise?: number;
}

export type WaterfallTier =
  | 'LEGACY_PHASE_OUT'
  | 'LOSS_HARVEST'
  | 'LTCG_WITHIN_EXEMPTION'
  | 'LTCG_BEYOND_EXEMPTION'
  | 'STCG_URGENT';

export interface WaterfallStep {
  tier: WaterfallTier;
  folio_no: string;
  isin: string;
  acquired_date: string;
  units_sold_micros: number;
  proceeds_paise: number;
  realized_gain_paise: number;
  is_ltcg: boolean;
  exemption_applied_paise: number;
  taxable_amount_paise: number;
  tax_drag_paise: number;
}

export interface WaterfallResult {
  target_amount_paise: number;
  satisfied_amount_paise: number;
  deferred_amount_paise: number;
  deferral_reason: string | null;
  total_tax_drag_paise: number;
  ltcg_exemption_consumed_paise: number;
  steps: WaterfallStep[];
}

export async function buildTrimWaterfall(
  as_of_date: string,
  target_trim_paise: number,
  urgent = false,
  allow_taxable = true
): Promise<WaterfallResult> {
  const tauri = getTauri();
  if (tauri) {
    return tauri.invoke<WaterfallResult>('build_trim_waterfall', {
      as_of_date,
      target_trim_paise,
      urgent,
      allow_taxable
    });
  }
  return httpJson<WaterfallResult>('/api/v1/rebalance/waterfall', {
    method: 'POST',
    body: JSON.stringify({ as_of_date, target_trim_paise, urgent, allow_taxable })
  });
}

export interface CsvImportPreview {
  total_rows_read: number;
  new_rows: Array<{
    folio_no: string;
    isin: string;
    tx_date: string;
    tx_type: string;
    units_micros: number;
    amount_paise: number;
  }>;
  duplicate_count: number;
  unmapped_isins: string[];
  warnings: string[];
}

export interface CsvCommitResult {
  batch_id: string;
  inserted_count: number;
  skipped_duplicates: number;
}

export interface NavCacheStatus {
  cached_count: number;
  latest_nav_date: string | null;
  stale: boolean;
}

interface TauriInternals {
  invoke<T>(
    cmd: string,
    args?: Record<string, unknown> | Uint8Array,
    options?: { headers?: Record<string, string> }
  ): Promise<T>;
}

function getTauri(): TauriInternals | null {
  if (typeof window === 'undefined') return null;
  const w = window as unknown as { __TAURI_INTERNALS__?: TauriInternals };
  return w.__TAURI_INTERNALS__ ?? null;
}

export function isDesktopApp(): boolean {
  return getTauri() !== null;
}

const AUTH_TOKEN_KEY = 'API_AUTH_TOKEN';

export function getAuthToken(): string {
  if (typeof localStorage === 'undefined') return '';
  return localStorage.getItem(AUTH_TOKEN_KEY) ?? '';
}

export function setAuthToken(token: string): void {
  if (typeof localStorage === 'undefined') return;
  const trimmed = token.trim();
  if (trimmed) {
    localStorage.setItem(AUTH_TOKEN_KEY, trimmed);
  } else {
    localStorage.removeItem(AUTH_TOKEN_KEY);
  }
}

export class AuthError extends Error {
  status = 401;
  constructor(message = 'API auth token required') {
    super(message);
    this.name = 'AuthError';
  }
}

async function httpJson<T>(path: string, init?: RequestInit): Promise<T> {
  const token = getAuthToken();
  const headers: Record<string, string> = {
    'Content-Type': 'application/json',
    ...((init?.headers as Record<string, string>) ?? {})
  };
  if (token) {
    headers['Authorization'] = `Bearer ${token}`;
  }
  const res = await fetch(path, {
    ...init,
    headers
  });
  if (res.status === 401) {
    throw new AuthError();
  }
  if (!res.ok) {
    const text = await res.text();
    throw new Error(text || `HTTP ${res.status}`);
  }
  return res.json() as Promise<T>;
}

export async function getPolicy(): Promise<PolicyConfig> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<PolicyConfig>('get_policy');
  return httpJson<PolicyConfig>('/api/v1/policy');
}

export async function savePolicy(policy: PolicyConfig): Promise<PolicyConfig> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<PolicyConfig>('save_policy', { policy });
  return httpJson<PolicyConfig>('/api/v1/policy', {
    method: 'PUT',
    body: JSON.stringify(policy)
  });
}

export async function getPolicyPresets(): Promise<PolicyConfig[]> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<PolicyConfig[]>('get_policy_presets');
  return httpJson<PolicyConfig[]>('/api/v1/policy/presets');
}

export async function planFreshInflow(
  valuations: BucketValuation[],
  inflow_paise: number
): Promise<RebalancePlan> {
  const tauri = getTauri();
  if (tauri) {
    return tauri.invoke<RebalancePlan>('plan_fresh_inflow', { valuations, inflow_paise });
  }
  return httpJson<RebalancePlan>('/api/v1/rebalance/plan', {
    method: 'POST',
    body: JSON.stringify({ valuations, inflow_paise })
  });
}

export async function previewCsvImport(csv_text: string): Promise<CsvImportPreview> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<CsvImportPreview>('preview_csv_import', { csv_text });
  return httpJson<CsvImportPreview>('/api/v1/imports/csv/preview', {
    method: 'POST',
    body: JSON.stringify({ csv_text })
  });
}

export async function commitCsvImport(
  csv_text: string,
  source = 'generic_csv'
): Promise<CsvCommitResult> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<CsvCommitResult>('commit_csv_import', { csv_text, source });
  return httpJson<CsvCommitResult>('/api/v1/imports/csv/commit', {
    method: 'POST',
    body: JSON.stringify({ csv_text, source })
  });
}

export async function undoImportBatch(
  batch_id: string
): Promise<{ batch_id: string; deleted_transactions: number }> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke('undo_import_batch', { batch_id });
  return httpJson(`/api/v1/imports/${encodeURIComponent(batch_id)}`, {
    method: 'DELETE'
  });
}

export async function clearAllTransactions(): Promise<number> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<number>('clear_all_transactions');
  return httpJson<number>('/api/v1/transactions', { method: 'DELETE' });
}

export async function exportLedgerBackup(): Promise<Uint8Array> {
  const tauri = getTauri();
  if (tauri) {
    const bytes = await tauri.invoke<number[]>('export_ledger_backup');
    return new Uint8Array(bytes);
  }
  const token = getAuthToken();
  const headers: Record<string, string> = {};
  if (token) headers['Authorization'] = `Bearer ${token}`;
  const res = await fetch('/api/v1/backup/export', { headers });
  if (res.status === 401) throw new AuthError();
  if (!res.ok) {
    const text = await res.text();
    throw new Error(text || `HTTP ${res.status}`);
  }
  return new Uint8Array(await res.arrayBuffer());
}

export async function restoreLedgerBackup(bytes: Uint8Array): Promise<number> {
  const tauri = getTauri();
  if (tauri) {
    return tauri.invoke<number>('restore_ledger_backup', bytes);
  }
  const token = getAuthToken();
  const headers: Record<string, string> = { 'Content-Type': 'application/octet-stream' };
  if (token) headers['Authorization'] = `Bearer ${token}`;
  const body = new ArrayBuffer(bytes.byteLength);
  new Uint8Array(body).set(bytes);
  const res = await fetch('/api/v1/backup/restore', {
    method: 'POST',
    headers,
    body
  });
  if (res.status === 401) throw new AuthError();
  if (!res.ok) {
    const text = await res.text();
    throw new Error(text || `HTTP ${res.status}`);
  }
  return res.json() as Promise<number>;
}

export async function getNavCacheStatus(): Promise<NavCacheStatus> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<NavCacheStatus>('get_nav_cache_status');
  return httpJson<NavCacheStatus>('/api/v1/nav/status');
}

export async function syncAmfiNavs(): Promise<NavCacheStatus> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<NavCacheStatus>('sync_amfi_navs');
  return httpJson<NavCacheStatus>('/api/v1/nav/sync', { method: 'POST' });
}

export async function ingestAmfiNavTxt(nav_txt: string): Promise<NavCacheStatus> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<NavCacheStatus>('ingest_amfi_nav_txt', { nav_txt });
  return httpJson<NavCacheStatus>('/api/v1/nav/ingest', {
    method: 'POST',
    body: JSON.stringify({ nav_txt })
  });
}

export async function commitParsedTransactions(
  rows: CsvImportPreview['new_rows'],
  source = 'cas_pdf'
): Promise<CsvCommitResult> {
  const tauri = getTauri();
  if (tauri) {
    return tauri.invoke<CsvCommitResult>('commit_parsed_transactions', { rows, source });
  }
  return httpJson<CsvCommitResult>('/api/v1/imports/cas/commit', {
    method: 'POST',
    body: JSON.stringify({ rows, source })
  });
}

export interface OpenTaxLot {
  folio_no: string;
  isin: string;
  acquired_date: string;
  units_micros: number;
  cost_basis_paise: number;
  current_value_paise: number | null;
  unrealized_gain_paise: number | null;
  holding_days: number;
  is_ltcg: boolean;
  harvest_eligible: boolean;
}

export interface FifoTaxSummary {
  tax_jurisdiction: TaxJurisdiction;
  as_of_date: string;
  open_lots: OpenTaxLot[];
  realized_ltcg_paise: number;
  realized_non_112a_ltcg_paise?: number;
  realized_stcg_paise: number;
  realized_dividend_paise: number;
  unmapped_isins: string[];
  missing_nav_isins?: string[];
  reconciliation_errors?: string[];
  net_stcg_paise?: number;
  net_112a_ltcg_paise?: number;
  net_non_112a_ltcg_paise?: number;
  unabsorbed_stcl_paise?: number;
  unabsorbed_ltcl_paise?: number;
  exemption_limit_paise: number;
  exemption_used_paise: number;
  exemption_remaining_paise: number;
  total_invested_paise?: number;
  total_current_value_paise?: number;
  xirr_bps?: number | null;
}

export interface WorkspaceSnapshot {
  policy: PolicyConfig;
  nav_status: NavCacheStatus;
  fifo_summary: FifoTaxSummary;
  plan: RebalancePlan;
  waterfall: WaterfallResult;
}

export async function getWorkspaceSnapshot(
  as_of_date: string,
  inflow_paise = 0
): Promise<WorkspaceSnapshot> {
  const tauri = getTauri();
  if (tauri) {
    return tauri.invoke<WorkspaceSnapshot>('get_workspace_snapshot', {
      as_of_date,
      inflow_paise
    });
  }
  return httpJson<WorkspaceSnapshot>(
    `/api/v1/workspace-snapshot?as_of=${encodeURIComponent(as_of_date)}&inflow_paise=${encodeURIComponent(String(inflow_paise))}`
  );
}

export interface CasSchemeSummary {
  folio_no: string;
  isin: string;
  scheme_name: string;
  suggestion: {
    suggested_bucket_id: string;
    suggested_label?: string;
    confidence: string;
    reason: string;
  };
  transaction_count: number;
}

export interface ParsedCasText {
  schemes: CasSchemeSummary[];
  transactions: CsvImportPreview['new_rows'];
  warnings: string[];
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

export async function parseCasPdf(
  pdfBytes: Uint8Array,
  password: string
): Promise<ParsedCasText> {
  const tauri = getTauri();
  if (tauri) {
    const pwBytes = new TextEncoder().encode(password);
    return tauri.invoke<ParsedCasText>('parse_cas_pdf', pdfBytes, {
      headers: { 'x-cas-password-b64': bytesToBase64(pwBytes) }
    });
  }
  return httpJson<ParsedCasText>('/api/v1/imports/cas/parse', {
    method: 'POST',
    body: JSON.stringify({
      pdf_base64: bytesToBase64(pdfBytes),
      password
    })
  });
}

export async function getFifoTaxSummary(as_of_date: string): Promise<FifoTaxSummary> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<FifoTaxSummary>('get_fifo_tax_summary', { as_of_date });
  return httpJson<FifoTaxSummary>(
    `/api/v1/tax/fifo-summary?as_of=${encodeURIComponent(as_of_date)}`
  );
}

export type SipScenario =
  | { id: string; label: string; kind: 'CONTINUE_CURRENT' }
  | { id: string; label: string; kind: 'STOP_NOW' }
  | { id: string; label: string; kind: 'STEP_UP'; annual_step_up_bps: number }
  | { id: string; label: string; kind: 'STOP_AFTER_YEARS'; stop_after_years: number }
  | {
      id: string;
      label: string;
      kind: 'CUSTOM';
      monthly_sip_paise: number;
      annual_step_up_bps: number;
    };

export interface ProjectionRequest {
  current_corpus_paise: number;
  current_cost_basis_paise: number;
  base_monthly_sip_paise: number;
  horizon_years: number;
  expected_cagr_bps: number;
  inflation_bps: number;
  annual_ltcg_harvest: boolean;
  scenarios: SipScenario[];
}

export interface ProjectionYearPoint {
  year: number;
  invested_paise: number;
  nominal_value_paise: number;
  real_value_paise: number;
  est_post_tax_value_paise: number;
}

export interface ScenarioProjection {
  id: string;
  label: string;
  points: ProjectionYearPoint[];
}

export interface ProjectionResult {
  horizon_years: number;
  expected_cagr_bps: number;
  inflation_bps: number;
  annual_ltcg_harvest: boolean;
  scenarios: ScenarioProjection[];
}

export async function runSipProjection(req: ProjectionRequest): Promise<ProjectionResult> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<ProjectionResult>('run_sip_projection', { req });
  return httpJson<ProjectionResult>('/api/v1/projector/run', {
    method: 'POST',
    body: JSON.stringify(req)
  });
}

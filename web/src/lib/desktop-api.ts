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

export interface RebalancePlan {
  active_corpus_paise: number;
  inflow_paise: number;
  unallocated_cash_paise: number;
  verdict: string;
  rows: BucketPlanRow[];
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
  invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T>;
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
  realized_stcg_paise: number;
  realized_dividend_paise: number;
  unmapped_isins: string[];
  exemption_limit_paise: number;
  exemption_used_paise: number;
  exemption_remaining_paise: number;
}

export interface CasSchemeSummary {
  folio_no: string;
  isin: string;
  scheme_name: string;
  suggestion: {
    bucket_id: string;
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

export async function parseCasPdf(
  pdf_bytes: number[],
  password: string
): Promise<ParsedCasText> {
  const tauri = getTauri();
  if (!tauri) {
    throw new Error('CAS PDF parsing is only available in the Tauri desktop app.');
  }
  return tauri.invoke<ParsedCasText>('parse_cas_pdf', { pdf_bytes, password });
}

export async function getFifoTaxSummary(as_of_date: string): Promise<FifoTaxSummary> {
  const tauri = getTauri();
  if (tauri) return tauri.invoke<FifoTaxSummary>('get_fifo_tax_summary', { as_of_date });
  return httpJson<FifoTaxSummary>(
    `/api/v1/tax/fifo-summary?as_of=${encodeURIComponent(as_of_date)}`
  );
}

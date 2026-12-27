<script lang="ts">
  import { onMount } from 'svelte';
  import DashboardCharts from './DashboardCharts.svelte';
  import RebalanceWaterfall from './RebalanceWaterfall.svelte';
  import {
    getPolicy,
    savePolicy,
    getPolicyPresets,
    planFreshInflow,
    previewCsvImport,
    commitCsvImport,
    undoImportBatch,
    getNavCacheStatus,
    isDesktopApp,
    type PolicyConfig,
    type RebalancePlan,
    type CsvImportPreview,
    type NavCacheStatus,
    type BucketValuation
  } from '../desktop-api';

  interface Props {
    initialValuations?: BucketValuation[];
    zenMode?: boolean;
  }

  let { initialValuations = [], zenMode = false }: Props = $props();

  let policy = $state<PolicyConfig | null>(null);
  let presets = $state<PolicyConfig[]>([]);
  let navStatus = $state<NavCacheStatus | null>(null);
  let plan = $state<RebalancePlan | null>(null);
  let inflowInr = $state(25000);
  let statusMessage = $state<string | null>(null);
  let errorMessage = $state<string | null>(null);
  let csvText = $state('');
  let csvPreview = $state<CsvImportPreview | null>(null);
  let lastBatchId = $state<string | null>(null);

  const activeTargetSumBps = $derived(
    (policy?.buckets ?? [])
      .filter((b) => b.role === 'ACTIVE')
      .reduce((acc, b) => acc + Number(b.target_bps || 0), 0)
  );

  function fmtCurrency(paise: number): string {
    if (zenMode) return '₹ ••••••';
    return new Intl.NumberFormat('en-IN', {
      style: 'currency',
      currency: policy?.base_currency || 'INR',
      maximumFractionDigits: 0
    }).format(paise / 100);
  }

  function fmtPct(bps: number): string {
    return `${(bps / 100).toFixed(1)}%`;
  }

  function statusMarker(status: 'UNDERWEIGHT' | 'BALANCED' | 'OVERWEIGHT'): string {
    if (status === 'UNDERWEIGHT') return '▼ Underweight';
    if (status === 'OVERWEIGHT') return '▲ Overweight';
    return '✓ Balanced';
  }

  async function refreshPlan() {
    if (!policy) return;
    try {
      const vals: BucketValuation[] =
        initialValuations.length > 0
          ? initialValuations
          : policy.buckets
              .filter((b) => b.role === 'ACTIVE')
              .map((b, idx) => ({
                bucket_id: b.id,
                name: b.name,
                current_value_paise: idx === 1 ? 21000000 : 35000000
              }));
      plan = await planFreshInflow(vals, Math.round(inflowInr * 100));
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  async function applyPreset(preset: PolicyConfig) {
    policy = structuredClone(preset);
    statusMessage = null;
    errorMessage = null;
  }

  async function handleSavePolicy() {
    if (!policy) return;
    errorMessage = null;
    statusMessage = null;
    try {
      policy = await savePolicy(policy);
      statusMessage = 'Settings saved locally to SQLite.';
      await refreshPlan();
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  async function handlePreviewCsv() {
    errorMessage = null;
    statusMessage = null;
    try {
      csvPreview = await previewCsvImport(csvText);
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  async function handleCommitCsv() {
    errorMessage = null;
    try {
      const res = await commitCsvImport(csvText, 'generic_csv');
      if (res.inserted_count > 0) {
        lastBatchId = res.batch_id;
        statusMessage = `Imported ${res.inserted_count} new transactions (${res.skipped_duplicates} duplicates skipped).`;
        csvPreview = null;
      } else {
        statusMessage = `No new transactions to import (${res.skipped_duplicates} duplicates skipped).`;
      }
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  async function handleUndoLastImport() {
    if (!lastBatchId) return;
    errorMessage = null;
    try {
      const res = await undoImportBatch(lastBatchId);
      statusMessage = `Undid import batch (${res.deleted_transactions} transactions removed).`;
      lastBatchId = null;
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  onMount(async () => {
    try {
      const [loadedPolicy, loadedPresets, loadedNav] = await Promise.all([
        getPolicy(),
        getPolicyPresets(),
        getNavCacheStatus()
      ]);
      policy = loadedPolicy;
      presets = loadedPresets;
      navStatus = loadedNav;
      await refreshPlan();
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : String(err);
    }
  });
</script>

<section class="panel" aria-label="Setup and Rebalance Planner">
  <header class="panel-header">
    <div>
      <h2>Rebalance Setup &amp; Planner</h2>
      <p class="subtitle">
        {isDesktopApp() ? 'Desktop IPC mode (offline-first)' : 'Local web mode'} ·
        {#if navStatus && navStatus.latest_nav_date}
          NAV as of {navStatus.latest_nav_date} ({navStatus.cached_count} schemes cached)
        {:else}
          NAV cache empty (offline/demo)
        {/if}
      </p>
    </div>
    <button type="button" class="btn-secondary" onclick={() => (zenMode = !zenMode)}>
      {zenMode ? 'Show Amounts' : 'Zen Blur'}
    </button>
  </header>

  {#if errorMessage}
    <div class="alert alert-error" role="alert">{errorMessage}</div>
  {/if}
  {#if statusMessage}
    <div class="alert alert-ok" role="status">{statusMessage}</div>
  {/if}

  {#if plan}
    <DashboardCharts
      rows={plan.rows}
      currency={policy?.base_currency || 'INR'}
      {zenMode}
    />
    <div class="card">
      <div class="verdict">{plan.verdict}</div>
      <div class="inflow-controls">
        <label for="inflow-slider">
          Plan next investment: <strong>{fmtCurrency(inflowInr * 100)}</strong>
        </label>
        <input
          id="inflow-slider"
          type="range"
          min="0"
          max="200000"
          step="1000"
          bind:value={inflowInr}
          oninput={refreshPlan}
        />
        <div class="chips">
          {#each [10000, 25000, 50000, 100000] as amt}
            <button
              type="button"
              class="chip"
              onclick={() => {
                inflowInr = amt;
                refreshPlan();
              }}
            >
              {fmtCurrency(amt * 100)}
            </button>
          {/each}
        </div>
      </div>

      <RebalanceWaterfall
        rows={plan.rows}
        inflowPaise={plan.inflow_paise}
        unallocatedCashPaise={plan.unallocated_cash_paise}
        currency={policy?.base_currency || 'INR'}
        {zenMode}
      />
    </div>
  {/if}

  {#if policy}
    <div class="card">
      <h3>Buckets &amp; Trigger Presets</h3>
      <div class="chips">
        {#each presets as preset}
          <button
            type="button"
            class="chip"
            class:chip-active={policy.preset_id === preset.preset_id}
            onclick={() => applyPreset(preset)}
          >
            {preset.preset_id}
          </button>
        {/each}
      </div>

      <div class="bucket-editor">
        {#each policy.buckets as bucket}
          <div class="editor-row">
            <input type="text" bind:value={bucket.name} aria-label="Bucket name" />
            <label>
              Target %
              <input
                type="number"
                min="0"
                max="100"
                step="0.5"
                value={bucket.target_bps / 100}
                oninput={(e) => {
                  const val = Number((e.currentTarget as HTMLInputElement).value);
                  bucket.target_bps = Math.round(val * 100);
                }}
              />
            </label>
            <label>
              Band ±%
              <input
                type="number"
                min="0"
                max="25"
                step="0.5"
                value={bucket.band_lower_bps / 100}
                oninput={(e) => {
                  const val = Math.round(Number((e.currentTarget as HTMLInputElement).value) * 100);
                  bucket.band_lower_bps = val;
                  bucket.band_upper_bps = val;
                }}
              />
            </label>
          </div>
        {/each}
      </div>

      <div class="save-bar">
        <span class:sum-bad={activeTargetSumBps !== 10000}>
          Active target sum: {fmtPct(activeTargetSumBps)} (must be 100.0%)
        </span>
        <button
          type="button"
          class="btn-primary"
          disabled={activeTargetSumBps !== 10000}
          onclick={handleSavePolicy}
        >
          Save Policy
        </button>
      </div>
    </div>
  {/if}

  <div class="card">
    <h3>Import CSV (Dry-Run Preview)</h3>
    <textarea
      rows="4"
      bind:value={csvText}
      placeholder="folio,isin,date,type,units,amount"
      aria-label="Paste broker CSV"
    ></textarea>
    <div class="chips">
      <button type="button" class="btn-secondary" onclick={handlePreviewCsv}>Preview Diff</button>
      {#if csvPreview && csvPreview.new_rows.length > 0}
        <button type="button" class="btn-primary" onclick={handleCommitCsv}>
          Commit {csvPreview.new_rows.length} New Rows
        </button>
      {/if}
      {#if lastBatchId}
        <button type="button" class="btn-secondary" onclick={handleUndoLastImport}>
          Undo Last Import
        </button>
      {/if}
    </div>
    {#if csvPreview}
      <p class="preview-summary">
        Read {csvPreview.total_rows_read} rows · {csvPreview.new_rows.length} new ·
        {csvPreview.duplicate_count} duplicates skipped · {csvPreview.unmapped_isins.length} unmapped
        ISINs
      </p>
    {/if}
  </div>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .panel-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;
  }
  .subtitle {
    margin: 0.25rem 0 0;
    opacity: 0.75;
    font-size: 0.85rem;
  }
  .card {
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 0.75rem;
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .verdict {
    font-size: 1.05rem;
    font-weight: 600;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .chip,
  .btn-secondary,
  .btn-primary {
    border-radius: 0.5rem;
    padding: 0.4rem 0.75rem;
    cursor: pointer;
    border: 1px solid rgba(255, 255, 255, 0.2);
    background: transparent;
    color: inherit;
  }
  .chip-active,
  .btn-primary {
    background: #73dac6;
    color: #13141c;
    border-color: #73dac6;
    font-weight: 600;
  }
  .btn-primary:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .bucket-editor {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }
  .save-bar,
  .editor-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
  }
  .preview-summary {
    font-size: 0.8rem;
    opacity: 0.8;
  }
  .sum-bad {
    color: #f7768e;
    font-weight: 600;
  }
  .alert {
    padding: 0.6rem 0.85rem;
    border-radius: 0.5rem;
    font-size: 0.88rem;
  }
  .alert-error {
    background: rgba(247, 118, 142, 0.15);
    border: 1px solid #f7768e;
  }
  .alert-ok {
    background: rgba(115, 218, 198, 0.15);
    border: 1px solid #73dac6;
  }
  textarea {
    width: 100%;
    font-family: monospace;
    padding: 0.5rem;
    border-radius: 0.5rem;
    border: 1px solid rgba(255, 255, 255, 0.18);
    background: rgba(0, 0, 0, 0.2);
    color: inherit;
  }
</style>

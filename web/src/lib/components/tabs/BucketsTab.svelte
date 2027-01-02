<script lang="ts">
  import { fmtPct } from '../../formatters';
  import type { BucketConfig, BucketRole, OpenTaxLot, PolicyConfig } from '../../desktop-api';

  const PALETTE = [
    'var(--bucket-core)',
    'var(--bucket-satellite)',
    'var(--bucket-gold)',
    'var(--bucket-liquid)',
    'var(--bucket-legacy)',
    'var(--state-action)'
  ];

  const TAX_CATEGORIES = [
    { value: 'EQUITY_DOMESTIC', label: 'Equity (12m / 112A)' },
    { value: 'HYBRID_MID', label: 'Hybrid (24m)' },
    { value: 'DEBT50_AA', label: 'Debt Sec 50AA (Slab)' },
    { value: 'GOLD_SILVER_FOF', label: 'Gold/Silver FoF (24m)' },
    { value: 'OVERSEAS_FOF', label: 'Overseas FoF (24m)' },
    { value: 'CUSTOM', label: 'Custom (24m)' }
  ];

  interface Props {
    policy: PolicyConfig;
    openLots?: OpenTaxLot[];
    discoveredUnmappedIsins: Array<{ isin: string; name: string }>;
    onSavePolicy: (nextPolicy: PolicyConfig) => Promise<void> | void;
    onValidationError: (msg: string) => void;
  }

  let {
    policy,
    openLots = [],
    discoveredUnmappedIsins,
    onSavePolicy,
    onValidationError
  }: Props = $props();

  function clonePolicy(p: PolicyConfig): PolicyConfig {
    return structuredClone($state.snapshot(p));
  }

  let draft = $state<PolicyConfig>({
    preset_id: '',
    base_currency: 'INR',
    tax_jurisdiction: 'IN',
    buckets: [],
    triggers: {
      mode: 'ABSOLUTE_BAND',
      relative_band_bps: 2500,
      cooldown_days: 30,
      min_trade_paise: 100000,
      harmful_loss_harvest_guard: true,
      scheduled_harvest_months: [3],
      liquid_hard_cap_bps: 1500,
      taxable_trim_fraction_bps: 5000,
      marginal_slab_bps: 3000
    }
  });
  let lastSavedJson = $state('');
  let newSchemeIsin = $state('');
  let newSchemeName = $state('');
  let newSchemeBucketId = $state('');
  let newSchemeTaxCategory = $state('EQUITY_DOMESTIC');
  let newSchemeExitLoadDays = $state(0);
  let newSchemeWeightPct = $state(0);
  let newSchemeBandPct = $state(5);

  // Sync draft when saved policy updates from parent (only if user has no unsaved edits or policy JSON changed).
  $effect(() => {
    const incomingJson = JSON.stringify(policy);
    if (incomingJson !== lastSavedJson) {
      draft = clonePolicy(policy);
      lastSavedJson = incomingJson;
    }
  });

  $effect(() => {
    if (!newSchemeBucketId && draft.buckets.length > 0) {
      newSchemeBucketId = draft.buckets[0].id;
    } else if (newSchemeBucketId && !draft.buckets.some((b) => b.id === newSchemeBucketId)) {
      newSchemeBucketId = draft.buckets[0]?.id ?? '';
    }
  });

  const valueByIsin = $derived.by(() => {
    const map = new Map<string, number>();
    for (const lot of openLots) {
      const val = lot.current_value_paise ?? lot.cost_basis_paise;
      map.set(lot.isin, (map.get(lot.isin) ?? 0) + val);
    }
    return map;
  });

  const activeTargetSumBps = $derived(
    draft.buckets
      .filter((b) => b.role === 'ACTIVE')
      .reduce((acc, b) => acc + Number(b.target_bps || 0), 0)
  );
  const hasInvalidSchemeWeights = $derived(
    draft.buckets.some((b) => schemeWeightSumBps(b) > 10000)
  );
  const isDirty = $derived(JSON.stringify(draft) !== lastSavedJson);

  function schemeWeightSumBps(bucket: BucketConfig): number {
    return bucket.schemes.reduce((acc, s) => acc + Number(s.weight_bps || 0), 0);
  }

  function bucketValuePaise(bucket: BucketConfig): number {
    return bucket.schemes.reduce((acc, s) => acc + (valueByIsin.get(s.isin) ?? 0), 0);
  }

  function getSchemeBandStatus(
    bucket: BucketConfig,
    scheme: BucketConfig['schemes'][number]
  ): { currentBps: number; minBps: number; maxBps: number; label: string; tone: 'ok' | 'warn' | 'danger' } | null {
    const targetBps = Number(scheme.weight_bps || 0);
    const total = bucketValuePaise(bucket);
    if (total <= 0 || targetBps <= 0) return null;
    const val = valueByIsin.get(scheme.isin) ?? 0;
    const currentBps = Math.round((val * 10000) / total);
    const lower = Number(scheme.band_lower_bps || 0);
    const upper = Number(scheme.band_upper_bps || 0);
    const minBps = Math.max(0, targetBps - lower);
    const maxBps = Math.min(10000, targetBps + upper);
    if (currentBps < minBps) return { currentBps, minBps, maxBps, label: 'UNDERWEIGHT', tone: 'warn' };
    if (currentBps > maxBps) return { currentBps, minBps, maxBps, label: 'OVERWEIGHT', tone: 'danger' };
    return { currentBps, minBps, maxBps, label: 'IN BAND', tone: 'ok' };
  }

  function splitWeightsEqually(bucketId: string) {
    const target = draft.buckets.find((b) => b.id === bucketId);
    if (!target || target.schemes.length === 0) return;
    const n = target.schemes.length;
    const base = Math.floor(10000 / n);
    const rem = 10000 - base * n;
    target.schemes = target.schemes.map((s, idx) => ({
      ...s,
      weight_bps: idx === 0 ? base + rem : base
    }));
  }

  function addBucket() {
    const idx = draft.buckets.length + 1;
    const next: BucketConfig = {
      id: `bucket_${Date.now().toString(36)}`,
      name: `New Bucket ${idx}`,
      color: PALETTE[(idx - 1) % PALETTE.length],
      role: 'ACTIVE',
      target_bps: 0,
      band_lower_bps: 500,
      band_upper_bps: 500,
      is_liquid_sink: false,
      schemes: []
    };
    draft.buckets = [...draft.buckets, next];
  }

  function removeBucket(id: string) {
    draft.buckets = draft.buckets.filter((b) => b.id !== id);
  }

  function assignScheme(
    isin: string,
    name: string,
    bucketId: string,
    taxCategory = 'EQUITY_DOMESTIC',
    exitLoadDays = 0,
    weightBps = 0,
    bandBps = 500
  ) {
    const cleanIsin = isin.trim().toUpperCase();
    if (!cleanIsin || !bucketId) return;
    for (const b of draft.buckets) {
      b.schemes = b.schemes.filter((s) => s.isin !== cleanIsin);
    }
    const target = draft.buckets.find((b) => b.id === bucketId);
    if (!target) return;
    target.schemes = [
      ...target.schemes,
      {
        isin: cleanIsin,
        name: name.trim() || cleanIsin,
        weight_bps: Math.max(0, Math.min(10000, Math.round(weightBps))),
        band_lower_bps: Math.max(0, Math.min(10000, Math.round(bandBps))),
        band_upper_bps: Math.max(0, Math.min(10000, Math.round(bandBps))),
        tax_category: taxCategory,
        exit_load_days: Math.max(0, Number(exitLoadDays) || 0)
      }
    ];
  }

  function removeScheme(bucketId: string, isin: string) {
    const target = draft.buckets.find((b) => b.id === bucketId);
    if (target) target.schemes = target.schemes.filter((s) => s.isin !== isin);
  }

  function handleAddManualScheme() {
    if (!newSchemeIsin.trim() || !newSchemeBucketId) {
      onValidationError('Enter an ISIN and pick a bucket.');
      return;
    }
    assignScheme(
      newSchemeIsin,
      newSchemeName,
      newSchemeBucketId,
      newSchemeTaxCategory,
      newSchemeExitLoadDays,
      Math.round((Number(newSchemeWeightPct) || 0) * 100),
      Math.round((Number(newSchemeBandPct) || 0) * 100)
    );
    newSchemeIsin = '';
    newSchemeName = '';
    newSchemeExitLoadDays = 0;
    newSchemeWeightPct = 0;
    newSchemeBandPct = 5;
  }

  function revertDraft() {
    draft = clonePolicy(policy);
  }

  async function saveDraft() {
    const snapshot = clonePolicy(draft);
    await onSavePolicy(snapshot);
  }

  // Filter out ISINs already assigned in the local unsaved draft so UI updates immediately.
  const remainingUnmapped = $derived.by(() => {
    const mapped = new Set<string>();
    for (const b of draft.buckets) {
      for (const s of b.schemes) mapped.add(s.isin);
    }
    return discoveredUnmappedIsins.filter((item) => !mapped.has(item.isin));
  });
</script>

<div class="card">
  <div class="card-head-row">
    <div>
      <div class="title-with-pill">
        <h3>Buckets &amp; Targets</h3>
        {#if isDirty}
          <span class="pill pill-stcg">Unsaved changes</span>
        {/if}
      </div>
      <p class="subtitle">
        Configure bucket targets, intra-bucket fund allocations, and tolerance bands. Changes apply when you click Save Policy.
      </p>
    </div>
    <button type="button" class="btn-secondary" onclick={addBucket}>+ Add Bucket</button>
  </div>

  <div class="bucket-editor">
    {#each draft.buckets as bucket (bucket.id)}
      {@const fundSum = schemeWeightSumBps(bucket)}
      <div class="bucket-block" style="border-left: 3px solid {bucket.color || 'var(--bucket-core)'};">
        <div class="editor-row">
          <span class="role-dot role-{bucket.role.toLowerCase()}" title={bucket.role}></span>
          <input
            type="text"
            bind:value={bucket.name}
            aria-label="Bucket name"
            class="name-input"
          />
          <select
            aria-label="Bucket role"
            value={bucket.role}
            onchange={(e) => {
              bucket.role = (e.currentTarget as HTMLSelectElement).value as BucketRole;
            }}
          >
            <option value="ACTIVE">Active</option>
            <option value="LEGACY_PHASE_OUT">Legacy Phase-Out</option>
            <option value="EXCLUDED">Excluded</option>
          </select>
          <label class="inline-field">
            Target %
            <input
              type="number"
              min="0"
              max="100"
              step="0.5"
              value={bucket.target_bps / 100}
              disabled={bucket.role !== 'ACTIVE'}
              oninput={(e) => {
                const val = Number((e.currentTarget as HTMLInputElement).value);
                if (Number.isFinite(val)) bucket.target_bps = Math.round(val * 100);
              }}
            />
          </label>
          <label class="inline-field">
            Band ±%
            <input
              type="number"
              min="0"
              max="25"
              step="0.5"
              value={bucket.band_lower_bps / 100}
              disabled={bucket.role !== 'ACTIVE'}
              oninput={(e) => {
                const raw = Number((e.currentTarget as HTMLInputElement).value);
                if (Number.isFinite(raw)) {
                  const val = Math.round(raw * 100);
                  bucket.band_lower_bps = val;
                  bucket.band_upper_bps = val;
                }
              }}
            />
          </label>
          <label class="inline-field">
            <input type="checkbox" bind:checked={bucket.is_liquid_sink} />
            Liquid sink
          </label>
          <button type="button" class="btn-danger" onclick={() => removeBucket(bucket.id)}>
            Delete
          </button>
        </div>

        {#if bucket.schemes.length > 0}
          <div class="fund-alloc-head">
            <span class="fund-alloc-label">
              Intra-bucket fund weights:
              <strong
                class="mono"
                class:sum-bad={fundSum > 10000}
                class:sum-ok={fundSum === 10000}
              >
                {fmtPct(fundSum)}
              </strong>
              {#if fundSum === 0}
                <span class="hint-muted">(optional — 0% disables per-fund bands)</span>
              {:else if fundSum > 10000}
                <span class="sum-bad">(exceeds 100%)</span>
              {:else if fundSum < 10000}
                <span class="hint-muted">({fmtPct(10000 - fundSum)} unassigned)</span>
              {/if}
            </span>
            <button
              type="button"
              class="btn-link"
              onclick={() => splitWeightsEqually(bucket.id)}
            >
              Split equally
            </button>
          </div>
          <ul class="scheme-list">
            {#each bucket.schemes as scheme (scheme.isin)}
              {@const bandStatus = getSchemeBandStatus(bucket, scheme)}
              <li class="scheme-row-rich">
                <div class="scheme-main">
                  <span class="mono">{scheme.isin}</span>
                  <span class="scheme-name">{scheme.name}</span>
                  {#if bandStatus}
                    <span class="fund-pill tone-{bandStatus.tone}">
                      {fmtPct(bandStatus.currentBps)} · {bandStatus.label}
                    </span>
                  {/if}
                </div>
                <div class="scheme-controls">
                  <label class="inline-field">
                    Weight %
                    <input
                      type="number"
                      min="0"
                      max="100"
                      step="0.5"
                      value={(scheme.weight_bps ?? 0) / 100}
                      oninput={(e) => {
                        const raw = Number((e.currentTarget as HTMLInputElement).value);
                        if (Number.isFinite(raw)) {
                          scheme.weight_bps = Math.max(0, Math.min(10000, Math.round(raw * 100)));
                        }
                      }}
                      style="width:4.6rem;"
                    />
                  </label>
                  <label class="inline-field">
                    Band ±%
                    <input
                      type="number"
                      min="0"
                      max="50"
                      step="0.5"
                      value={(scheme.band_lower_bps ?? 0) / 100}
                      oninput={(e) => {
                        const raw = Number((e.currentTarget as HTMLInputElement).value);
                        if (Number.isFinite(raw)) {
                          const bps = Math.max(0, Math.min(10000, Math.round(raw * 100)));
                          scheme.band_lower_bps = bps;
                          scheme.band_upper_bps = bps;
                        }
                      }}
                      style="width:4.4rem;"
                    />
                  </label>
                  <select aria-label="Tax category" bind:value={scheme.tax_category}>
                    {#each TAX_CATEGORIES as cat}
                      <option value={cat.value}>{cat.label}</option>
                    {/each}
                  </select>
                  <label class="inline-field">
                    Exit load (d)
                    <input
                      type="number"
                      min="0"
                      max="1825"
                      bind:value={scheme.exit_load_days}
                      style="width:4.2rem;"
                    />
                  </label>
                  <button
                    type="button"
                    class="btn-link"
                    onclick={() => removeScheme(bucket.id, scheme.isin)}
                  >
                    Remove
                  </button>
                </div>
                {#if bandStatus}
                  <div class="fund-band-track" aria-label={`Target band ${fmtPct(bandStatus.minBps)} to ${fmtPct(bandStatus.maxBps)}`}>
                    <div
                      class="fund-band-corridor"
                      style="left:{bandStatus.minBps / 100}%; width:{Math.max(1, (bandStatus.maxBps - bandStatus.minBps) / 100)}%;"
                    ></div>
                    <div
                      class="fund-band-target"
                      style="left:{(scheme.weight_bps ?? 0) / 100}%;"
                    ></div>
                    <div
                      class="fund-band-actual tone-{bandStatus.tone}"
                      style="left:{Math.min(100, Math.max(0, bandStatus.currentBps / 100))}%;"
                    ></div>
                  </div>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/each}
  </div>

  <div class="save-bar">
    <span class:sum-bad={activeTargetSumBps !== 10000 || hasInvalidSchemeWeights}>
      Active target sum: <strong class="mono">{fmtPct(activeTargetSumBps)}</strong> (must be 100.0%)
      {#if hasInvalidSchemeWeights}
        · A bucket's fund weights exceed 100.0%
      {/if}
    </span>
    <div class="save-actions">
      <label class="inline-field">
        Tax Slab
        <select
          aria-label="Marginal income tax slab"
          value={draft.triggers.marginal_slab_bps ?? 3000}
          onchange={(e) => {
            draft.triggers.marginal_slab_bps = Number((e.currentTarget as HTMLSelectElement).value);
          }}
        >
          <option value={0}>0%</option>
          <option value={500}>5%</option>
          <option value={1000}>10%</option>
          <option value={1500}>15%</option>
          <option value={2000}>20%</option>
          <option value={3000}>30%</option>
        </select>
      </label>
      {#if isDirty}
        <button type="button" class="btn-secondary" onclick={revertDraft}>Revert</button>
      {/if}
      <button
        type="button"
        class="btn-primary"
        disabled={activeTargetSumBps !== 10000 || hasInvalidSchemeWeights}
        onclick={() => void saveDraft()}
      >
        Save Policy
      </button>
    </div>
  </div>
</div>

{#if remainingUnmapped.length > 0}
  <div class="card">
    <h3>Unmapped ISINs ({remainingUnmapped.length})</h3>
    <p class="subtitle">
      Assign each imported fund to a bucket so it appears in your rebalance plan and gets the right
      tax holding rule.
    </p>
    <ul class="scheme-list">
      {#each remainingUnmapped as item (item.isin)}
        <li>
          <span class="mono">{item.isin}</span>
          <span class="scheme-name">{item.name}</span>
          <select
            aria-label={`Assign bucket for ${item.isin}`}
            onchange={(e) => {
              const val = (e.currentTarget as HTMLSelectElement).value;
              if (val) assignScheme(item.isin, item.name, val);
            }}
          >
            <option value="">Assign to bucket…</option>
            {#each draft.buckets as b (b.id)}
              <option value={b.id}>{b.name}</option>
            {/each}
          </select>
        </li>
      {/each}
    </ul>
  </div>
{/if}

<div class="card">
  <h3>Add Scheme ISIN Manually</h3>
  <div class="cas-row">
    <label class="sr-only" for="manual-scheme-isin">Scheme ISIN</label>
    <input
      id="manual-scheme-isin"
      type="text"
      placeholder="ISIN (e.g. INF879O01027)"
      bind:value={newSchemeIsin}
    />
    <label class="sr-only" for="manual-scheme-name">Scheme name</label>
    <input
      id="manual-scheme-name"
      type="text"
      placeholder="Scheme name (optional)"
      bind:value={newSchemeName}
    />
    <select bind:value={newSchemeBucketId} aria-label="Target bucket">
      {#each draft.buckets as b (b.id)}
        <option value={b.id}>{b.name}</option>
      {/each}
    </select>
    <label class="inline-field">
      Wt %
      <input
        type="number"
        min="0"
        max="100"
        step="0.5"
        bind:value={newSchemeWeightPct}
        style="width:4.4rem;"
        aria-label="Intra-bucket weight percent"
      />
    </label>
    <label class="inline-field">
      Band ±%
      <input
        type="number"
        min="0"
        max="50"
        step="0.5"
        bind:value={newSchemeBandPct}
        style="width:4.2rem;"
        aria-label="Intra-bucket drift band percent"
      />
    </label>
    <select bind:value={newSchemeTaxCategory} aria-label="Tax category">
      {#each TAX_CATEGORIES as cat}
        <option value={cat.value}>{cat.label}</option>
      {/each}
    </select>
    <button type="button" class="btn-secondary" onclick={handleAddManualScheme}>Add</button>
  </div>
</div>

<style>
  .title-with-pill {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    flex-wrap: wrap;
  }

  .save-actions {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    flex-wrap: wrap;
  }

  .fund-alloc-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.35rem 0.6rem 0.15rem;
    font-size: 0.78rem;
    color: var(--ink-muted);
  }

  .hint-muted {
    color: var(--ink-dim);
    margin-left: 0.3rem;
  }

  .sum-ok {
    color: var(--state-ok);
  }

  .scheme-row-rich {
    flex-direction: column;
    align-items: stretch !important;
    gap: 0.45rem;
  }

  .scheme-main {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    flex-wrap: wrap;
  }

  .scheme-controls {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    flex-wrap: wrap;
  }

  .fund-pill {
    margin-left: auto;
    font-family: var(--font-mono);
    font-size: 0.72rem;
    font-weight: 600;
    padding: 0.12rem 0.45rem;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-hair);
  }

  .fund-pill.tone-ok {
    background: var(--state-ok-soft);
    color: var(--state-ok);
  }

  .fund-pill.tone-warn {
    background: var(--state-warn-soft);
    color: var(--state-warn);
  }

  .fund-pill.tone-danger {
    background: var(--state-danger-soft);
    color: var(--state-danger);
  }

  .fund-band-track {
    position: relative;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-void);
    border: 1px solid var(--border-hair);
    overflow: hidden;
  }

  .fund-band-corridor {
    position: absolute;
    top: 0;
    bottom: 0;
    background: color-mix(in oklch, var(--state-action) 26%, transparent);
  }

  .fund-band-target {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: var(--ink-secondary);
    transform: translateX(-1px);
  }

  .fund-band-actual {
    position: absolute;
    top: 50%;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    transform: translate(-50%, -50%);
  }

  .fund-band-actual.tone-ok {
    background: var(--state-ok);
  }

  .fund-band-actual.tone-warn {
    background: var(--state-warn);
  }

  .fund-band-actual.tone-danger {
    background: var(--state-danger);
  }
</style>

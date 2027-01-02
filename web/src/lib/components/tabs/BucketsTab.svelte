<script lang="ts">
  import { fmtPct } from '../../formatters';
  import type { BucketConfig, BucketRole, PolicyConfig } from '../../desktop-api';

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
    discoveredUnmappedIsins: Array<{ isin: string; name: string }>;
    onSavePolicy: (nextPolicy: PolicyConfig) => Promise<void> | void;
    onValidationError: (msg: string) => void;
  }

  let {
    policy,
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

  const activeTargetSumBps = $derived(
    draft.buckets
      .filter((b) => b.role === 'ACTIVE')
      .reduce((acc, b) => acc + Number(b.target_bps || 0), 0)
  );
  const isDirty = $derived(JSON.stringify(draft) !== lastSavedJson);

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
    exitLoadDays = 0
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
        weight_bps: 0,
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
      newSchemeExitLoadDays
    );
    newSchemeIsin = '';
    newSchemeName = '';
    newSchemeExitLoadDays = 0;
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
        Add, rename, or remove buckets and assign their target allocations. Changes apply only when you click Save Policy.
      </p>
    </div>
    <button type="button" class="btn-secondary" onclick={addBucket}>+ Add Bucket</button>
  </div>

  <div class="bucket-editor">
    {#each draft.buckets as bucket (bucket.id)}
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
          <ul class="scheme-list">
            {#each bucket.schemes as scheme (scheme.isin)}
              <li>
                <span class="mono">{scheme.isin}</span>
                <span class="scheme-name">{scheme.name}</span>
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
                    style="width:4.5rem;"
                  />
                </label>
                <button
                  type="button"
                  class="btn-link"
                  onclick={() => removeScheme(bucket.id, scheme.isin)}
                >
                  Remove
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/each}
  </div>

  <div class="save-bar">
    <span class:sum-bad={activeTargetSumBps !== 10000}>
      Active target sum: <strong class="mono">{fmtPct(activeTargetSumBps)}</strong> (must be 100.0%)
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
        disabled={activeTargetSumBps !== 10000}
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
</style>

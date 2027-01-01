<script lang="ts">
  import { fmtPct } from '../../state/portfolio-helpers';
  import type { BucketRole, PolicyConfig } from '../../desktop-api';

  const TAX_CATEGORIES = [
    { value: 'EQUITY_DOMESTIC', label: 'Equity (12m / 112A)' },
    { value: 'HYBRID_MID', label: 'Hybrid (24m)' },
    { value: 'DEBT_50_AA', label: 'Debt Sec 50AA (Slab)' },
    { value: 'GOLD_SILVER_FOF', label: 'Gold/Silver FoF (24m)' },
    { value: 'OVERSEAS_FOF', label: 'Overseas FoF (24m)' },
    { value: 'CUSTOM', label: 'Custom (24m)' }
  ];

  interface Props {
    policy: PolicyConfig;
    activeTargetSumBps: number;
    discoveredUnmappedIsins: Array<{ isin: string; name: string }>;
    onAddBucket: () => void;
    onRemoveBucket: (id: string) => void;
    onAssignScheme: (
      isin: string,
      name: string,
      bucketId: string,
      taxCategory?: string,
      exitLoadDays?: number
    ) => void;
    onRemoveScheme: (bucketId: string, isin: string) => void;
    onSavePolicy: () => void;
    onValidationError: (msg: string) => void;
  }

  let {
    policy,
    activeTargetSumBps,
    discoveredUnmappedIsins,
    onAddBucket,
    onRemoveBucket,
    onAssignScheme,
    onRemoveScheme,
    onSavePolicy,
    onValidationError
  }: Props = $props();

  let newSchemeIsin = $state('');
  let newSchemeName = $state('');
  let newSchemeBucketId = $state('');
  let newSchemeTaxCategory = $state('EQUITY_DOMESTIC');
  let newSchemeExitLoadDays = $state(0);

  $effect(() => {
    if (!newSchemeBucketId && policy.buckets.length > 0) {
      newSchemeBucketId = policy.buckets[0].id;
    }
  });

  function handleAddManualScheme() {
    if (!newSchemeIsin.trim() || !newSchemeBucketId) {
      onValidationError('Enter an ISIN and pick a bucket.');
      return;
    }
    onAssignScheme(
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
</script>

<div class="card">
  <div class="card-head-row">
    <div>
      <h3>Buckets &amp; Targets</h3>
      <p class="subtitle">
        Manually add, rename, or remove buckets and assign their target allocations.
      </p>
    </div>
    <button type="button" class="btn-secondary" onclick={onAddBucket}>+ Add Bucket</button>
  </div>

  <div class="bucket-editor">
    {#each policy.buckets as bucket (bucket.id)}
      <div class="bucket-block" style="border-left: 3px solid {bucket.color || '#73dac6'};">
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
                bucket.target_bps = Math.round(val * 100);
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
                const val = Math.round(Number((e.currentTarget as HTMLInputElement).value) * 100);
                bucket.band_lower_bps = val;
                bucket.band_upper_bps = val;
              }}
            />
          </label>
          <label class="inline-field">
            <input type="checkbox" bind:checked={bucket.is_liquid_sink} />
            Liquid sink
          </label>
          <button type="button" class="btn-danger" onclick={() => onRemoveBucket(bucket.id)}>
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
                  onclick={() => onRemoveScheme(bucket.id, scheme.isin)}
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
      Active target sum: {fmtPct(activeTargetSumBps)} (must be 100.0%)
    </span>
    <label class="inline-field">
      Tax Slab
      <select
        aria-label="Marginal income tax slab"
        value={policy.triggers.marginal_slab_bps ?? 3000}
        onchange={(e) => {
          policy.triggers.marginal_slab_bps = Number((e.currentTarget as HTMLSelectElement).value);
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
    <button
      type="button"
      class="btn-primary"
      disabled={activeTargetSumBps !== 10000}
      onclick={onSavePolicy}
    >
      Save Policy
    </button>
  </div>
</div>

{#if discoveredUnmappedIsins.length > 0}
  <div class="card">
    <h3>Unmapped ISINs ({discoveredUnmappedIsins.length})</h3>
    <p class="subtitle">
      Assign each imported fund to a bucket so it appears in your rebalance plan and gets the right
      tax holding rule.
    </p>
    <ul class="scheme-list">
      {#each discoveredUnmappedIsins as item (item.isin)}
        <li>
          <span class="mono">{item.isin}</span>
          <span class="scheme-name">{item.name}</span>
          <select
            aria-label="Assign bucket"
            onchange={(e) => {
              const val = (e.currentTarget as HTMLSelectElement).value;
              if (val) onAssignScheme(item.isin, item.name, val);
            }}
          >
            <option value="">Assign to bucket…</option>
            {#each policy.buckets as b (b.id)}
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
    <input type="text" placeholder="ISIN (e.g. INF879O01027)" bind:value={newSchemeIsin} />
    <input type="text" placeholder="Scheme name (optional)" bind:value={newSchemeName} />
    <select bind:value={newSchemeBucketId} aria-label="Target bucket">
      {#each policy.buckets as b (b.id)}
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

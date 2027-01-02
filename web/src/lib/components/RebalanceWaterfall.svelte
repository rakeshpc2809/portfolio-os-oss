<script lang="ts">
  import type { BucketConfig, BucketPlanRow, OpenTaxLot } from '../desktop-api';
  import { fmtMoney as formatCachedMoney, fmtPct } from '../formatters';
  import { allocateBucketBuyToFunds } from '../state/portfolio-helpers';

  interface Props {
    rows: BucketPlanRow[];
    buckets?: BucketConfig[];
    openLots?: OpenTaxLot[];
    inflowPaise: number;
    unallocatedCashPaise?: number;
    currency?: string;
    zenMode?: boolean;
  }

  let {
    rows = [],
    buckets = [],
    openLots = [],
    inflowPaise = 0,
    unallocatedCashPaise = 0,
    currency = 'INR',
    zenMode = false
  }: Props = $props();

  const totalBuyPaise = $derived(rows.reduce((sum, r) => sum + r.suggested_buy_paise, 0));
  const valueByIsin = $derived.by(() => {
    const map = new Map<string, number>();
    for (const lot of openLots) {
      const val = lot.current_value_paise ?? lot.cost_basis_paise;
      map.set(lot.isin, (map.get(lot.isin) ?? 0) + val);
    }
    return map;
  });
  const fmtMoney = (paise: number) => formatCachedMoney(paise, currency, zenMode);

  function statusLabel(status: BucketPlanRow['status']): string {
    if (status === 'UNDERWEIGHT') return 'Buy';
    if (status === 'OVERWEIGHT') return 'Over';
    return 'OK';
  }
</script>

<div class="waterfall" aria-label="Rebalance Waterfall Visual">
  <div class="wf-header">
    <div>
      <h4>Rebalance Waterfall</h4>
      <p class="wf-sub">Starting allocation → New money → Post-investment impact (shaded zone = safe band)</p>
    </div>
    <div class="wf-summary tnum">
      <span>Inflow: <strong class="mono" data-sensitive="currency">{fmtMoney(inflowPaise)}</strong></span>
      <span>Allocated: <strong class="mono" data-sensitive="currency">{fmtMoney(totalBuyPaise)}</strong></span>
      {#if unallocatedCashPaise > 0}
        <span class="wf-cash">Cash left: <span class="mono" data-sensitive="currency">{fmtMoney(unallocatedCashPaise)}</span></span>
      {/if}
    </div>
  </div>

  <div class="wf-grid">
    <div class="wf-row wf-head">
      <span>Bucket</span>
      <span>Before → After</span>
      <span>Action</span>
      <span class="wf-head-right">Impact Δ</span>
    </div>

    {#each rows as row (row.bucket_id)}
      {@const deltaBps = row.after_inflow_bps - row.current_bps}
      {@const cfg = buckets.find((b) => b.id === row.bucket_id)}
      {@const lowPct = Math.max(0, (row.target_bps - (cfg?.band_lower_bps ?? 0)) / 100)}
      {@const highPct = Math.min(100, (row.target_bps + (cfg?.band_upper_bps ?? 0)) / 100)}
      {@const bandWidth = Math.max(0, highPct - lowPct)}
      {@const fundBuys = row.suggested_buy_paise > 0 ? allocateBucketBuyToFunds(cfg, row.suggested_buy_paise, valueByIsin) : []}
      <div class="wf-row">
        <div class="wf-name">
          <span class="dot dot-{row.status.toLowerCase()}"></span>
          <span class="wf-label">{row.name}</span>
        </div>

        <div class="wf-track-wrap">
          <div class="wf-track">
            {#if bandWidth > 0}
              <div
                class="wf-band"
                style="left: {lowPct}%; width: {bandWidth}%"
                title="Safe band: {lowPct.toFixed(1)}% – {highPct.toFixed(1)}%"
              ></div>
            {/if}
            <div class="wf-before" style="width: {Math.min(100, row.current_bps / 100)}%"></div>
            <div class="wf-after" style="width: {Math.min(100, row.after_inflow_bps / 100)}%"></div>
            <div class="wf-target" style="left: {Math.min(100, row.target_bps / 100)}%"></div>
          </div>
          <div class="wf-caption tnum">
            {fmtPct(row.current_bps)} → <strong>{fmtPct(row.after_inflow_bps)}</strong>
            <span class="wf-target-label">(target {fmtPct(row.target_bps)})</span>
          </div>
        </div>

        <div class="wf-action">
          {#if row.suggested_buy_paise > 0}
            <span class="pill pill-buy mono" data-sensitive="currency">+{fmtMoney(row.suggested_buy_paise)}</span>
          {:else if row.suggested_sell_paise > 0}
            <span class="pill pill-sell mono" data-sensitive="currency">−{fmtMoney(row.suggested_sell_paise)} Trim</span>
          {:else}
            <span class="pill pill-hold">{statusLabel(row.status)}</span>
          {/if}
        </div>

        <div class="wf-delta mono" class:delta-up={deltaBps > 0} class:delta-down={deltaBps < 0}>
          {deltaBps > 0 ? '+' : ''}{(deltaBps / 100).toFixed(1)}%
        </div>
      </div>

      {#if fundBuys.length > 0}
        <div class="wf-fund-list" aria-label={`Fund-wise buy breakdown for ${row.name}`}>
          {#each fundBuys as fb (fb.isin)}
            <div class="wf-fund-row">
              <div class="wf-fund-name">
                <span class="wf-fund-branch" aria-hidden="true">└</span>
                <span class="wf-fund-title">{fb.name}</span>
                <span class="wf-fund-isin mono">{fb.isin}</span>
              </div>
              <div class="wf-fund-share tnum">
                {fmtPct(fb.currentShareBps)} → <strong>{fmtPct(fb.afterShareBps)}</strong>
                <span class="wf-target-label">
                  (target {fmtPct(fb.targetWeightBps)}{fb.usesEqualFallback ? ' · equal' : ''})
                </span>
              </div>
              <div class="wf-action">
                {#if fb.buyPaise > 0}
                  <span class="pill pill-fund-buy mono" data-sensitive="currency">+{fmtMoney(fb.buyPaise)}</span>
                {:else}
                  <span class="pill pill-hold">Skip</span>
                {/if}
              </div>
              <div class="wf-delta mono wf-fund-delta">
                {fb.buyPaise > 0 ? `${Math.round((fb.buyPaise * 100) / row.suggested_buy_paise)}%` : '0%'}
              </div>
            </div>
          {/each}
        </div>
      {/if}
    {/each}
  </div>
</div>

<style>
  .waterfall {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .wf-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .wf-header h4 {
    margin: 0;
    font-size: 1rem;
    color: var(--ink-primary);
  }

  .wf-sub {
    margin: 0.15rem 0 0;
    font-size: 0.8rem;
    color: var(--ink-muted);
  }

  .wf-summary {
    display: flex;
    gap: 0.9rem;
    font-size: 0.84rem;
    color: var(--ink-secondary);
    flex-wrap: wrap;
  }

  .wf-cash {
    color: var(--state-warn);
  }

  .wf-grid {
    display: grid;
    grid-template-columns: minmax(140px, 1.2fr) minmax(220px, 2.2fr) minmax(110px, 0.9fr) minmax(72px, 0.55fr);
    gap: 0.5rem 0.85rem;
    align-items: center;
  }

  .wf-row {
    display: grid;
    grid-template-columns: subgrid;
    grid-column: 1 / -1;
    align-items: center;
    padding: 0.6rem 0.75rem;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-hair);
  }

  .wf-head {
    background: transparent;
    border: none;
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--ink-muted);
    padding: 0.1rem 0.75rem;
  }

  .wf-head-right {
    text-align: right;
  }

  .wf-name {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-weight: 500;
    font-size: 0.9rem;
    color: var(--ink-primary);
    min-width: 0;
  }

  .wf-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .dot-underweight {
    background: var(--state-action);
  }

  .dot-balanced {
    background: var(--state-ok);
  }

  .dot-overweight {
    background: var(--state-warn);
  }

  .wf-track-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    min-width: 0;
  }

  .wf-track {
    position: relative;
    height: 0.68rem;
    background: color-mix(in oklch, var(--ink-primary) 7%, transparent);
    border-radius: var(--radius-pill);
    overflow: hidden;
  }

  .wf-band {
    position: absolute;
    top: 0;
    bottom: 0;
    background: color-mix(in oklch, var(--state-ok) 18%, transparent);
    border-left: 1px dashed color-mix(in oklch, var(--state-ok) 45%, transparent);
    border-right: 1px dashed color-mix(in oklch, var(--state-ok) 45%, transparent);
  }

  .wf-before {
    position: absolute;
    inset: 0 auto 0 0;
    background: var(--bucket-core);
    opacity: 0.42;
    transition: width 240ms var(--ease-snappy);
  }

  .wf-after {
    position: absolute;
    inset: 0 auto 0 0;
    background: var(--state-ok);
    transition: width 240ms var(--ease-snappy);
    opacity: 0.88;
  }

  .wf-target {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: var(--state-warn);
    z-index: 2;
  }

  .wf-caption {
    font-size: 0.78rem;
    color: var(--ink-secondary);
  }

  .wf-target-label {
    color: var(--ink-muted);
    margin-left: 0.25rem;
  }

  .pill {
    display: inline-block;
    padding: 0.2rem 0.55rem;
    border-radius: var(--radius-pill);
    font-size: 0.78rem;
    font-weight: 600;
    white-space: nowrap;
  }

  .pill-buy {
    background: var(--state-ok-soft);
    color: var(--state-ok);
  }

  .pill-sell {
    background: var(--state-warn-soft);
    color: var(--state-warn);
  }

  .pill-hold {
    background: color-mix(in oklch, var(--ink-primary) 8%, transparent);
    color: var(--ink-secondary);
  }

  .wf-delta {
    text-align: right;
    font-size: 0.86rem;
    color: var(--ink-secondary);
    white-space: nowrap;
  }

  .delta-up {
    color: var(--state-ok);
    font-weight: 600;
  }

  .delta-down {
    color: var(--state-warn);
  }

  .wf-fund-list {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    gap: 0.28rem;
    margin: -0.22rem 0 0.25rem 0.6rem;
  }

  .wf-fund-row {
    display: grid;
    grid-template-columns: minmax(140px, 1.2fr) minmax(220px, 2.2fr) minmax(110px, 0.9fr) minmax(72px, 0.55fr);
    gap: 0.5rem 0.85rem;
    align-items: center;
    padding: 0.36rem 0.75rem;
    border-radius: var(--radius-xs);
    background: color-mix(in oklch, var(--bg-elevated) 55%, transparent);
    border: 1px dashed var(--border-hair);
    font-size: 0.8rem;
  }

  .wf-fund-name {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }

  .wf-fund-branch {
    color: var(--ink-dim);
    font-family: var(--font-mono);
    flex-shrink: 0;
  }

  .wf-fund-title {
    color: var(--ink-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .wf-fund-isin {
    font-size: 0.72rem;
    color: var(--ink-dim);
    flex-shrink: 0;
  }

  .wf-fund-share {
    font-size: 0.76rem;
    color: var(--ink-secondary);
  }

  .pill-fund-buy {
    background: color-mix(in oklch, var(--state-ok-soft) 80%, transparent);
    color: var(--state-ok);
    font-size: 0.74rem;
    padding: 0.14rem 0.48rem;
  }

  .wf-fund-delta {
    font-size: 0.78rem;
    color: var(--ink-muted);
  }

  @container (max-width: 600px) {
    .wf-grid {
      grid-template-columns: 1fr 1fr;
    }
    .wf-row,
    .wf-fund-row {
      grid-template-columns: 1fr 1fr;
      gap: 0.5rem;
    }
    .wf-head {
      display: none;
    }
    .wf-fund-isin {
      display: none;
    }
  }
</style>

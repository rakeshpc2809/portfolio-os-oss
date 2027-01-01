<script lang="ts">
  import type { BucketPlanRow } from '../desktop-api';

  interface Props {
    rows: BucketPlanRow[];
    inflowPaise: number;
    unallocatedCashPaise?: number;
    currency?: string;
    zenMode?: boolean;
  }

  let {
    rows = [],
    inflowPaise = 0,
    unallocatedCashPaise = 0,
    currency = 'INR',
    zenMode = false
  }: Props = $props();

  const totalBuyPaise = $derived(rows.reduce((sum, r) => sum + r.suggested_buy_paise, 0));

  function fmtMoney(paise: number): string {
    if (zenMode) return '••••••';
    return new Intl.NumberFormat('en-IN', {
      style: 'currency',
      currency,
      maximumFractionDigits: 0
    }).format(paise / 100);
  }

  function fmtPct(bps: number): string {
    return `${(bps / 100).toFixed(1)}%`;
  }

  function statusLabel(status: BucketPlanRow['status']): string {
    if (status === 'UNDERWEIGHT') return '▼ Buy';
    if (status === 'OVERWEIGHT') return '▲ Over';
    return '✓ OK';
  }
</script>

<div class="waterfall" aria-label="Rebalance Waterfall Visual">
  <div class="wf-header">
    <div>
      <h4>Rebalance Waterfall</h4>
      <p class="wf-sub">Starting allocation → New money → Post-investment impact</p>
    </div>
    <div class="wf-summary">
      <span>Inflow: <strong>{fmtMoney(inflowPaise)}</strong></span>
      <span>Allocated: <strong>{fmtMoney(totalBuyPaise)}</strong></span>
      {#if unallocatedCashPaise > 0}
        <span class="wf-cash">Cash left: {fmtMoney(unallocatedCashPaise)}</span>
      {/if}
    </div>
  </div>

  <div class="wf-grid">
    <div class="wf-row wf-head">
      <span>Bucket</span>
      <span>Before → After</span>
      <span>Action</span>
      <span>Impact</span>
    </div>

    {#each rows as row (row.bucket_id)}
      {@const deltaBps = row.after_inflow_bps - row.current_bps}
      <div class="wf-row">
        <div class="wf-name">
          <span class="dot dot-{row.status.toLowerCase()}"></span>
          <span>{row.name}</span>
        </div>

        <div class="wf-track-wrap">
          <div class="wf-track">
            <div class="wf-before" style="width: {Math.min(100, row.current_bps / 100)}%"></div>
            <div class="wf-after" style="width: {Math.min(100, row.after_inflow_bps / 100)}%"></div>
            <div class="wf-target" style="left: {Math.min(100, row.target_bps / 100)}%"></div>
          </div>
          <div class="wf-caption">
            {fmtPct(row.current_bps)} → <strong>{fmtPct(row.after_inflow_bps)}</strong>
            <span class="wf-target-label">(target {fmtPct(row.target_bps)})</span>
          </div>
        </div>

        <div class="wf-action">
          {#if row.suggested_buy_paise > 0}
            <span class="pill pill-buy">+{fmtMoney(row.suggested_buy_paise)}</span>
          {:else if row.suggested_sell_paise > 0}
            <span class="pill pill-sell">−{fmtMoney(row.suggested_sell_paise)} Trim</span>
          {:else}
            <span class="pill pill-hold">{statusLabel(row.status)}</span>
          {/if}
        </div>

        <div class="wf-delta" class:delta-up={deltaBps > 0} class:delta-down={deltaBps < 0}>
          {deltaBps > 0 ? '+' : ''}{(deltaBps / 100).toFixed(1)}%
        </div>
      </div>
    {/each}
  </div>
</div>

<style>
  .waterfall {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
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
    font-size: 0.95rem;
  }
  .wf-sub {
    margin: 0.15rem 0 0;
    font-size: 0.78rem;
    opacity: 0.72;
  }
  .wf-summary {
    display: flex;
    gap: 0.85rem;
    font-size: 0.8rem;
    flex-wrap: wrap;
  }
  .wf-cash {
    color: #e0af68;
  }
  .wf-grid {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .wf-row {
    display: grid;
    grid-template-columns: 1.2fr 2fr 0.9fr 0.6fr;
    gap: 0.75rem;
    align-items: center;
    padding: 0.45rem 0.5rem;
    border-radius: 0.5rem;
    background: rgba(255, 255, 255, 0.03);
  }
  .wf-head {
    background: transparent;
    font-size: 0.72rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    opacity: 0.65;
    padding-bottom: 0.2rem;
  }
  .wf-name {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    font-weight: 500;
    font-size: 0.88rem;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 999px;
    flex-shrink: 0;
  }
  .dot-underweight {
    background: #7dcfff;
  }
  .dot-balanced {
    background: #73dac6;
  }
  .dot-overweight {
    background: #e0af68;
  }
  .wf-track-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }
  .wf-track {
    position: relative;
    height: 0.55rem;
    background: rgba(255, 255, 255, 0.08);
    border-radius: 999px;
    overflow: hidden;
  }
  .wf-before {
    position: absolute;
    inset: 0 auto 0 0;
    background: #7dcfff;
    opacity: 0.5;
  }
  .wf-after {
    position: absolute;
    inset: 0 auto 0 0;
    background: var(--state-ok);
    transition: width 220ms var(--ease-snappy);
  }
  .wf-target {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: var(--state-warn);
  }
  .wf-caption {
    font-size: 0.75rem;
    color: var(--ink-secondary);
    font-variant-numeric: tabular-nums;
  }
  .wf-target-label {
    color: var(--ink-muted);
    margin-left: 0.25rem;
  }
  .pill {
    display: inline-block;
    padding: 0.2rem 0.5rem;
    border-radius: 999px;
    font-size: 0.75rem;
    font-weight: 600;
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
    font-size: 0.82rem;
    font-variant-numeric: tabular-nums;
    color: var(--ink-secondary);
  }
  .delta-up {
    color: var(--state-ok);
    font-weight: 600;
  }
  .delta-down {
    color: var(--state-warn);
  }
  @container (max-width: 560px) {
    .wf-row {
      grid-template-columns: 1fr 1fr;
    }
    .wf-head {
      display: none;
    }
  }
</style>

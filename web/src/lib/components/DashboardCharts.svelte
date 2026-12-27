<script lang="ts">
  import type { BucketPlanRow } from '../desktop-api';

  interface Props {
    rows: BucketPlanRow[];
    investedPaise?: number;
    currentTotalPaise?: number;
    xirrBps?: number | null;
    currency?: string;
    zenMode?: boolean;
  }

  const PALETTE = ['#7dcfff', '#9d7cd8', '#e0af68', '#73dac6', '#f7768e', '#7aa2f7'];

  let {
    rows = [],
    investedPaise = 0,
    currentTotalPaise = 0,
    xirrBps = null,
    currency = 'INR',
    zenMode = false
  }: Props = $props();

  // Never fabricate invested capital with a fake multiplier.
  const totalPaise = $derived(
    currentTotalPaise > 0
      ? currentTotalPaise
      : rows.reduce((sum, r) => sum + r.current_value_paise, 0)
  );
  const hasRealCost = $derived(investedPaise > 0);
  const gainPaise = $derived(hasRealCost ? totalPaise - investedPaise : 0);
  const gainPct = $derived(
    hasRealCost ? ((gainPaise / investedPaise) * 100).toFixed(2) : null
  );
  const xirrText = $derived(
    xirrBps !== null && xirrBps !== undefined ? `${(xirrBps / 100).toFixed(2)}%` : '—'
  );

  const barMax = $derived(Math.max(totalPaise, investedPaise, 1));
  const investedBarPct = $derived(hasRealCost ? Math.min(100, (investedPaise / barMax) * 100) : 0);
  const currentBarPct = $derived(Math.min(100, (totalPaise / barMax) * 100));

  // Build crisp SVG donut arc segments (circumference = 2 * pi * 40 ≈ 251.33)
  const CIRCUMFERENCE = 2 * Math.PI * 40;
  const donutSegments = $derived.by(() => {
    let offset = 0;
    return rows.map((r, i) => {
      const frac = r.current_bps / 10000;
      const len = frac * CIRCUMFERENCE;
      const seg = {
        id: r.bucket_id,
        name: r.name,
        pct: (r.current_bps / 100).toFixed(1),
        targetPct: (r.target_bps / 100).toFixed(1),
        deltaBps: r.current_bps - r.target_bps,
        valuePaise: r.current_value_paise,
        color: PALETTE[i % PALETTE.length],
        dasharray: `${len} ${CIRCUMFERENCE - len}`,
        dashoffset: -offset
      };
      offset += len;
      return seg;
    });
  });

  function fmtMoney(paise: number): string {
    if (zenMode) return '••••••';
    return new Intl.NumberFormat('en-IN', {
      style: 'currency',
      currency,
      maximumFractionDigits: 0
    }).format(paise / 100);
  }
</script>

<div class="charts-stack" aria-label="Portfolio performance and allocation charts">
  <!-- 4-KPI Real Performance Strip -->
  <div class="kpi-strip">
    <div class="kpi-box kpi-emerald">
      <span class="kpi-label">Current Value</span>
      <strong class="kpi-big">{fmtMoney(totalPaise)}</strong>
    </div>
    <div class="kpi-box kpi-cyan">
      <span class="kpi-label">Invested Capital</span>
      <strong class="kpi-big muted">{hasRealCost ? fmtMoney(investedPaise) : '—'}</strong>
    </div>
    <div class="kpi-box" class:kpi-emerald={gainPaise >= 0} class:kpi-rose={gainPaise < 0}>
      <span class="kpi-label">Unrealized Gain</span>
      {#if gainPct !== null}
        <strong class="kpi-big" class:gain-text={gainPaise >= 0} class:loss-text={gainPaise < 0}>
          {gainPaise >= 0 ? '+' : ''}{fmtMoney(gainPaise)}
          <span class="kpi-pct">({gainPaise >= 0 ? '+' : ''}{gainPct}%)</span>
        </strong>
      {:else}
        <strong class="kpi-big muted">—</strong>
      {/if}
    </div>
    <div class="kpi-box kpi-violet">
      <span class="kpi-label">XIRR (Annualized)</span>
      <strong
        class="kpi-big"
        class:gain-text={xirrBps !== null && xirrBps !== undefined && xirrBps >= 0}
        class:loss-text={xirrBps !== null && xirrBps !== undefined && xirrBps < 0}
      >
        {xirrText}
      </strong>
    </div>
  </div>

  <div class="charts-grid">
    <!-- Honest Cost vs Current Bar Comparison (no fabricated history) -->
    <div class="chart-card">
      <div class="chart-head">
        <div>
          <h4>Capital vs. Current Value</h4>
          <p class="chart-sub">Computed strictly from open FIFO tax lots &amp; latest NAVs</p>
        </div>
        {#if gainPct !== null}
          <span class="gain-pill" class:gain-neg={gainPaise < 0}>
            {gainPaise >= 0 ? '+' : ''}{gainPct}%
          </span>
        {/if}
      </div>

      <div class="bars-wrap">
        <div class="bar-row">
          <div class="bar-label">
            <span>Invested</span>
            <strong>{hasRealCost ? fmtMoney(investedPaise) : '—'}</strong>
          </div>
          <div class="bar-track">
            <div class="bar-fill fill-invested" style="width: {investedBarPct}%"></div>
          </div>
        </div>

        <div class="bar-row">
          <div class="bar-label">
            <span>Current</span>
            <strong class:gain-text={gainPaise >= 0} class:loss-text={gainPaise < 0}>
              {fmtMoney(totalPaise)}
            </strong>
          </div>
          <div class="bar-track">
            <div
              class="bar-fill"
              class:fill-current-pos={gainPaise >= 0}
              class:fill-current-neg={gainPaise < 0}
              style="width: {currentBarPct}%"
            ></div>
          </div>
        </div>
      </div>

      {#if xirrBps !== null && xirrBps !== undefined}
        <p class="chart-sub">
          Time-weighted cashflow XIRR (buys, sells, dividends &amp; current value):
          <strong class:gain-text={xirrBps >= 0} class:loss-text={xirrBps < 0}>{xirrText}</strong>
        </p>
      {/if}
    </div>

    <!-- Real Bucket Allocation Donut Chart -->
    <div class="chart-card">
      <div class="chart-head">
        <div>
          <h4>Bucket Allocation</h4>
          <p class="chart-sub">Actual weight vs. target (delta in % pts)</p>
        </div>
      </div>
      <div class="donut-layout">
        <svg viewBox="0 0 110 110" class="donut-svg" role="img" aria-label="Bucket allocation ring chart">
          <circle cx="55" cy="55" r="40" fill="none" stroke="rgba(255,255,255,0.08)" stroke-width="14" />
          {#each donutSegments as seg (seg.id)}
            <circle
              cx="55"
              cy="55"
              r="40"
              fill="none"
              stroke={seg.color}
              stroke-width="14"
              stroke-dasharray={seg.dasharray}
              stroke-dashoffset={seg.dashoffset}
              transform="rotate(-90 55 55)"
            />
          {/each}
          <text x="55" y="52" text-anchor="middle" class="donut-center-label">Buckets</text>
          <text x="55" y="66" text-anchor="middle" class="donut-center-count">{rows.length}</text>
        </svg>
        <ul class="donut-legend">
          {#each donutSegments as seg (seg.id)}
            <li>
              <i class="swatch" style="background: {seg.color}"></i>
              <span class="leg-name">{seg.name}</span>
              <span class="leg-pct">
                <strong>{seg.pct}%</strong>
                <span class="leg-target">({seg.targetPct}%)</span>
              </span>
            </li>
          {/each}
        </ul>
      </div>
    </div>
  </div>
</div>

<style>
  .charts-stack {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }
  .kpi-strip {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 0.75rem;
  }
  .kpi-box {
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 0.7rem;
    padding: 0.8rem 0.95rem;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .kpi-emerald {
    border-left: 3px solid #73dac6;
  }
  .kpi-cyan {
    border-left: 3px solid #7dcfff;
  }
  .kpi-rose {
    border-left: 3px solid #f7768e;
  }
  .kpi-violet {
    border-left: 3px solid #9d7cd8;
  }
  .kpi-big {
    font-size: 1.15rem;
    font-variant-numeric: tabular-nums;
  }
  .kpi-pct {
    font-size: 0.82rem;
    font-weight: 600;
    margin-left: 0.2rem;
  }
  .charts-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(290px, 1fr));
    gap: 1rem;
  }
  .chart-card {
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 0.75rem;
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .chart-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 0.5rem;
  }
  .chart-head h4 {
    margin: 0;
    font-size: 0.95rem;
  }
  .chart-sub {
    margin: 0.15rem 0 0;
    font-size: 0.78rem;
    opacity: 0.74;
  }
  .gain-pill {
    padding: 0.2rem 0.55rem;
    border-radius: 999px;
    font-size: 0.78rem;
    font-weight: 600;
    background: rgba(115, 218, 198, 0.16);
    color: #73dac6;
  }
  .gain-neg {
    background: rgba(247, 118, 142, 0.16);
    color: #f7768e;
  }
  .kpi-label {
    display: block;
    font-size: 0.72rem;
    opacity: 0.68;
  }
  .muted {
    opacity: 0.82;
  }
  .gain-text {
    color: #73dac6;
  }
  .loss-text {
    color: #f7768e;
  }
  .bars-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
    margin-top: 0.25rem;
  }
  .bar-row {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .bar-label {
    display: flex;
    justify-content: space-between;
    font-size: 0.82rem;
    font-variant-numeric: tabular-nums;
  }
  .bar-track {
    height: 0.8rem;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    overflow: hidden;
  }
  .bar-fill {
    height: 100%;
    border-radius: 999px;
  }
  .fill-invested {
    background: #7dcfff;
    opacity: 0.8;
  }
  .fill-current-pos {
    background: #73dac6;
  }
  .fill-current-neg {
    background: #f7768e;
  }
  .swatch {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 999px;
    margin-right: 0.35rem;
  }
  .donut-layout {
    display: flex;
    align-items: center;
    gap: 1rem;
    flex-wrap: wrap;
  }
  .donut-svg {
    width: 112px;
    height: 112px;
    flex-shrink: 0;
  }
  .donut-center-label {
    fill: rgba(255, 255, 255, 0.6);
    font-size: 10px;
  }
  .donut-center-count {
    fill: #ffffff;
    font-size: 16px;
    font-weight: 700;
  }
  .donut-legend {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    font-size: 0.82rem;
  }
  .donut-legend li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .leg-name {
    flex: 1;
  }
  .leg-target {
    opacity: 0.65;
    font-size: 0.75rem;
    margin-left: 0.2rem;
  }
</style>

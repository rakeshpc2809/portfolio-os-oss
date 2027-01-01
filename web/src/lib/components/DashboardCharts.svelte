<script lang="ts">
  import type { BucketPlanRow } from '../desktop-api';
  import { fmtMoney as formatCachedMoney } from '../formatters';

  interface Props {
    rows: BucketPlanRow[];
    investedPaise?: number;
    currentTotalPaise?: number;
    xirrBps?: number | null;
    currency?: string;
    zenMode?: boolean;
  }

  const PALETTE = [
    'var(--bucket-core)',
    'var(--bucket-satellite)',
    'var(--bucket-gold)',
    'var(--bucket-liquid)',
    'var(--bucket-legacy)',
    'var(--state-action)'
  ];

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
      const frac = Math.max(0, Math.min(1, r.current_bps / 10000));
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

  let hoveredBucketId = $state<string | null>(null);
  const hoveredSeg = $derived(
    hoveredBucketId ? (donutSegments.find((s) => s.id === hoveredBucketId) ?? null) : null
  );

  const fmtMoney = (paise: number) => formatCachedMoney(paise, currency, zenMode);
</script>

<div class="charts-stack" aria-label="Portfolio performance and allocation charts">
  <!-- 4-KPI Real Performance Strip (instant tabular updates, zero RAF/layout thrash) -->
  <div class="kpi-strip">
    <div class="kpi-box kpi-emerald anim-rise">
      <span class="kpi-label">Current Value</span>
      <strong class="kpi-big tnum" data-sensitive="currency">{fmtMoney(totalPaise)}</strong>
    </div>
    <div class="kpi-box kpi-cyan anim-rise anim-delay-1">
      <span class="kpi-label">Invested Capital</span>
      <strong class="kpi-big muted tnum" data-sensitive="currency">
        {hasRealCost ? fmtMoney(investedPaise) : '—'}
      </strong>
    </div>
    <div class="kpi-box anim-rise anim-delay-2 {gainPaise >= 0 ? 'kpi-emerald' : 'kpi-rose'}">
      <span class="kpi-label">Unrealized Gain</span>
      {#if gainPct !== null}
        <strong
          class="kpi-big tnum"
          class:gain-text={gainPaise >= 0}
          class:loss-text={gainPaise < 0}
          data-sensitive="currency"
        >
          {gainPaise >= 0 ? '+' : ''}{fmtMoney(gainPaise)}
          <span class="kpi-pct">({gainPaise >= 0 ? '+' : ''}{gainPct}%)</span>
        </strong>
      {:else}
        <strong class="kpi-big muted">—</strong>
      {/if}
    </div>
    <div class="kpi-box kpi-violet anim-rise anim-delay-3">
      <span class="kpi-label">XIRR (Annualized)</span>
      <strong
        class="kpi-big tnum"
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
          <circle cx="55" cy="55" r="40" fill="none" stroke="color-mix(in oklch, var(--ink-primary) 8%, transparent)" stroke-width="14" />
          {#each donutSegments as seg (seg.id)}
            {@const active = hoveredBucketId === seg.id}
            {@const dimmed = hoveredBucketId !== null && !active}
            <circle
              cx="55"
              cy="55"
              r="40"
              fill="none"
              stroke={seg.color}
              stroke-width={active ? 17 : 14}
              stroke-dasharray={seg.dasharray}
              stroke-dashoffset={seg.dashoffset}
              transform="rotate(-90 55 55)"
              class="donut-arc"
              style="opacity: {dimmed ? 0.35 : 1}; cursor: pointer;"
              role="presentation"
              onpointerenter={() => (hoveredBucketId = seg.id)}
              onpointerleave={() => (hoveredBucketId = null)}
            />
          {/each}
          {#if hoveredSeg}
            <text x="55" y="51" text-anchor="middle" class="donut-center-label">
              {hoveredSeg.pct}% / {hoveredSeg.targetPct}%
            </text>
            <text
              x="55"
              y="66"
              text-anchor="middle"
              class="donut-center-count tnum"
              style="fill: {hoveredSeg.deltaBps > 0 ? 'var(--state-warn)' : 'var(--state-ok)'}"
            >
              {hoveredSeg.deltaBps > 0 ? '+' : ''}{(hoveredSeg.deltaBps / 100).toFixed(1)}%
            </text>
          {:else}
            <text x="55" y="52" text-anchor="middle" class="donut-center-label">Buckets</text>
            <text x="55" y="66" text-anchor="middle" class="donut-center-count tnum">{rows.length}</text>
          {/if}
        </svg>
        <ul class="donut-legend tnum">
          {#each donutSegments as seg (seg.id)}
            <li
              class:leg-active={hoveredBucketId === seg.id}
              onpointerenter={() => (hoveredBucketId = seg.id)}
              onpointerleave={() => (hoveredBucketId = null)}
            >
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
    padding: 0.9rem 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    background: var(--bg-surface);
    border: 1px solid var(--border-hair);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-card);
    transition: border-color var(--dur-micro) ease;
  }
  .donut-arc {
    transition: stroke-width var(--dur-short) var(--ease-snappy), opacity var(--dur-short) ease;
  }
  .donut-legend li {
    border-radius: var(--radius-xs);
    padding: 0.15rem 0.3rem;
    transition: background-color var(--dur-micro) ease;
  }
  .donut-legend li.leg-active {
    background: color-mix(in oklch, var(--ink-primary) 6%, transparent);
  }
  .kpi-box:hover {
    border-color: var(--border-strong);
  }
  .kpi-emerald {
    border-left: 3px solid var(--state-ok);
  }
  .kpi-cyan {
    border-left: 3px solid var(--state-action);
  }
  .kpi-rose {
    border-left: 3px solid var(--state-danger);
  }
  .kpi-violet {
    border-left: 3px solid var(--bucket-satellite);
  }
  .kpi-big {
    font-family: var(--font-mono);
    font-size: 1.18rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--ink-primary);
  }
  .kpi-pct {
    font-size: 0.8rem;
    font-weight: 600;
    margin-left: 0.25rem;
  }
  .charts-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(290px, 1fr));
    gap: 1rem;
  }
  .chart-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-hair);
    border-radius: var(--radius-md);
    padding: 1.05rem;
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
    color: var(--ink-primary);
  }
  .chart-sub {
    margin: 0.15rem 0 0;
    font-size: 0.78rem;
    color: var(--ink-muted);
  }
  .gain-pill {
    padding: 0.2rem 0.55rem;
    border-radius: var(--radius-xs);
    font-size: 0.74rem;
    font-weight: 600;
    font-family: var(--font-mono);
    background: var(--state-ok-soft);
    color: var(--state-ok);
  }
  .gain-neg {
    background: var(--state-danger-soft);
    color: var(--state-danger);
  }
  .kpi-label {
    display: block;
    font-size: 0.74rem;
    color: var(--ink-muted);
  }
  .muted {
    color: var(--ink-secondary);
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

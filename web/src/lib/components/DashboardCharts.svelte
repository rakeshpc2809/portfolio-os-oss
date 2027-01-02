<script lang="ts">
  import type { BucketPlanRow } from '../desktop-api';
  import { fmtMoney as formatCachedMoney } from '../formatters';

  interface Props {
    rows: BucketPlanRow[];
    investedPaise?: number;
    currentTotalPaise?: number;
    xirrBps?: number | null;
    sec112aRemainingPaise?: number | null;
    activeSipPaise?: number;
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
    sec112aRemainingPaise = null,
    activeSipPaise = 0,
    currency = 'INR',
    zenMode = false
  }: Props = $props();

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

  // Crisp 240px SVG donut geometry (r = 88, stroke-width = 24)
  const RADIUS = 88;
  const CIRCUMFERENCE = 2 * Math.PI * RADIUS;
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
        afterBps: r.after_inflow_bps,
        valuePaise: r.current_value_paise,
        color: PALETTE[i % PALETTE.length],
        dasharray: `${Math.max(0, len - 2)} ${CIRCUMFERENCE - Math.max(0, len - 2)}`,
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

<section class="hero-bento" aria-label="Portfolio net worth and bucket allocation">
  <!-- Left: Hero Portfolio Pulse -->
  <div class="bento-card hero-pulse anim-rise">
    <div class="pulse-eyebrow">
      <span>Total Mutual Fund Value</span>
      {#if xirrBps !== null && xirrBps !== undefined}
        <span
          class="xirr-badge tnum"
          class:is-neg={xirrBps < 0}
        >
          {xirrText} XIRR
        </span>
      {/if}
    </div>

    <div class="hero-value-row">
      <strong class="hero-net-worth mono" data-sensitive="currency">{fmtMoney(totalPaise)}</strong>
      {#if gainPct !== null}
        <span
          class="gain-pill mono"
          class:gain-neg={gainPaise < 0}
          data-sensitive="currency"
        >
          {gainPaise >= 0 ? '+' : ''}{fmtMoney(gainPaise)} · {gainPaise >= 0 ? '+' : ''}{gainPct}%
        </span>
      {/if}
    </div>

    <div class="bars-wrap">
      <div class="bar-row">
        <div class="bar-label">
          <span class="bar-title">Invested Capital</span>
          <strong class="mono" data-sensitive="currency">
            {hasRealCost ? fmtMoney(investedPaise) : '—'}
          </strong>
        </div>
        <div class="bar-track">
          <div class="bar-fill fill-invested" style="width: {investedBarPct}%"></div>
        </div>
      </div>

      <div class="bar-row">
        <div class="bar-label">
          <span class="bar-title">Current Value</span>
          <strong
            class="mono"
            class:gain-text={gainPaise >= 0}
            class:loss-text={gainPaise < 0}
            data-sensitive="currency"
          >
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

    <div class="secondary-stats">
      <div class="stat-cell">
        <span class="stat-label">Invested</span>
        <strong class="stat-val mono" data-sensitive="currency">
          {hasRealCost ? fmtMoney(investedPaise) : '—'}
        </strong>
      </div>
      <div class="stat-cell">
        <span class="stat-label">Sec 112A Left</span>
        <strong class="stat-val mono val-cyan" data-sensitive="currency">
          {sec112aRemainingPaise !== null ? fmtMoney(sec112aRemainingPaise) : '—'}
        </strong>
      </div>
      <div class="stat-cell">
        <span class="stat-label">Active SIP</span>
        <strong class="stat-val mono" data-sensitive="currency">
          {activeSipPaise > 0 ? `${fmtMoney(activeSipPaise)}/mo` : '—'}
        </strong>
      </div>
    </div>
  </div>

  <!-- Right: Interactive Bucket Allocation Donut -->
  <div class="bento-card donut-card anim-rise anim-delay-1">
    <div class="donut-head">
      <div>
        <h3>Bucket Allocation</h3>
        <p class="donut-sub">Hover a slice or row to inspect drift vs. target</p>
      </div>
    </div>

    <div class="donut-layout">
      <svg viewBox="0 0 240 240" class="donut-svg" role="img" aria-label="Bucket allocation ring chart">
        <circle
          cx="120"
          cy="120"
          r={RADIUS}
          fill="none"
          stroke="color-mix(in oklch, var(--ink-primary) 7%, transparent)"
          stroke-width="24"
        />
        {#each donutSegments as seg (seg.id)}
          {@const active = hoveredBucketId === seg.id}
          {@const dimmed = hoveredBucketId !== null && !active}
          <circle
            cx="120"
            cy="120"
            r={RADIUS}
            fill="none"
            stroke={seg.color}
            stroke-width={active ? 28 : 24}
            stroke-dasharray={seg.dasharray}
            stroke-dashoffset={seg.dashoffset}
            transform="rotate(-90 120 120)"
            class="donut-arc"
            style="opacity: {dimmed ? 0.32 : 1}; cursor: pointer;"
            role="presentation"
            onpointerenter={() => (hoveredBucketId = seg.id)}
            onpointerleave={() => (hoveredBucketId = null)}
          />
        {/each}
        {#if hoveredSeg}
          <text x="120" y="103" text-anchor="middle" class="donut-center-name">
            {hoveredSeg.name.length > 16 ? hoveredSeg.name.slice(0, 15) + '…' : hoveredSeg.name}
          </text>
          <text x="120" y="129" text-anchor="middle" class="donut-center-pct mono">
            {hoveredSeg.pct}%
          </text>
          <text
            x="120"
            y="150"
            text-anchor="middle"
            class="donut-center-delta mono"
            style="fill: {hoveredSeg.deltaBps > 0 ? 'var(--state-warn)' : 'var(--state-ok)'}"
          >
            {hoveredSeg.deltaBps > 0 ? '+' : ''}{(hoveredSeg.deltaBps / 100).toFixed(1)}% vs target
          </text>
        {:else}
          <text x="120" y="112" text-anchor="middle" class="donut-center-name">Active Buckets</text>
          <text x="120" y="142" text-anchor="middle" class="donut-center-pct mono">{rows.length}</text>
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
            <span class="leg-pct mono">
              <strong>{seg.pct}%</strong>
              <span class="leg-target">/{seg.targetPct}%</span>
            </span>
          </li>
        {/each}
      </ul>
    </div>
  </div>
</section>

<style>
  .hero-bento {
    display: grid;
    grid-template-columns: minmax(0, 1.18fr) minmax(420px, 1fr);
    gap: 1.25rem;
    align-items: stretch;
  }

  .bento-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-hair);
    border-radius: var(--radius-lg);
    padding: 1.35rem 1.5rem;
    box-shadow: var(--edge-highlight);
    display: flex;
    flex-direction: column;
    gap: 1.1rem;
    min-width: 0;
  }

  .pulse-eyebrow {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    font-size: 0.84rem;
    font-weight: 500;
    color: var(--ink-muted);
    letter-spacing: 0.01em;
  }

  .xirr-badge {
    padding: 0.22rem 0.6rem;
    border-radius: var(--radius-pill);
    font-family: var(--font-mono);
    font-size: 0.78rem;
    font-weight: 600;
    background: color-mix(in oklch, var(--bucket-satellite) 18%, transparent);
    color: var(--bucket-satellite);
  }

  .xirr-badge.is-neg {
    background: var(--state-danger-soft);
    color: var(--state-danger);
  }

  .hero-value-row {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 0.75rem;
  }

  .hero-net-worth {
    font-size: clamp(2.1rem, 2.8vw, 2.75rem);
    font-weight: 650;
    letter-spacing: -0.03em;
    line-height: 1.05;
    color: var(--ink-primary);
  }

  .gain-pill {
    padding: 0.26rem 0.65rem;
    border-radius: var(--radius-pill);
    font-size: 0.82rem;
    font-weight: 600;
    background: var(--state-ok-soft);
    color: var(--state-ok);
  }

  .gain-neg {
    background: var(--state-danger-soft);
    color: var(--state-danger);
  }

  .bars-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }

  .bar-row {
    display: flex;
    flex-direction: column;
    gap: 0.28rem;
  }

  .bar-label {
    display: flex;
    justify-content: space-between;
    font-size: 0.86rem;
    color: var(--ink-secondary);
  }

  .bar-title {
    color: var(--ink-muted);
  }

  .bar-track {
    height: 0.62rem;
    border-radius: var(--radius-pill);
    background: color-mix(in oklch, var(--ink-primary) 8%, transparent);
    overflow: hidden;
  }

  .bar-fill {
    height: 100%;
    border-radius: var(--radius-pill);
    transition: width var(--dur-long) var(--ease-snappy);
  }

  .fill-invested {
    background: var(--bucket-core);
    opacity: 0.78;
  }

  .fill-current-pos {
    background: var(--state-ok);
  }

  .fill-current-neg {
    background: var(--state-danger);
  }

  .gain-text {
    color: var(--state-ok);
  }

  .loss-text {
    color: var(--state-danger);
  }

  .val-cyan {
    color: var(--state-action);
  }

  .secondary-stats {
    margin-top: auto;
    padding-top: 0.9rem;
    border-top: 1px solid var(--border-hair);
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.75rem;
  }

  .stat-cell {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    min-width: 0;
  }

  .stat-label {
    font-size: 0.78rem;
    color: var(--ink-muted);
  }

  .stat-val {
    font-size: 1.05rem;
    font-weight: 600;
    color: var(--ink-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .donut-head h3 {
    margin: 0;
    font-size: 1.05rem;
    color: var(--ink-primary);
  }

  .donut-sub {
    margin: 0.15rem 0 0;
    font-size: 0.8rem;
    color: var(--ink-muted);
  }

  .donut-layout {
    display: flex;
    align-items: center;
    gap: 1.1rem;
    flex: 1;
    flex-wrap: nowrap;
    justify-content: center;
  }

  .donut-svg {
    width: clamp(176px, 14vw, 236px);
    height: clamp(176px, 14vw, 236px);
    flex-shrink: 0;
  }

  .donut-arc {
    transition: stroke-width var(--dur-short) var(--ease-snappy), opacity var(--dur-short) ease;
  }

  .donut-center-name {
    fill: var(--ink-muted);
    font-size: 13px;
    font-weight: 500;
  }

  .donut-center-pct {
    fill: var(--ink-primary);
    font-size: 26px;
    font-weight: 700;
  }

  .donut-center-delta {
    font-size: 12.5px;
    font-weight: 600;
  }

  .donut-legend {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    min-width: 170px;
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    font-size: 0.86rem;
  }

  .donut-legend li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    border-radius: var(--radius-xs);
    padding: 0.3rem 0.45rem;
    transition: background-color var(--dur-micro) ease;
    cursor: default;
  }

  .donut-legend li.leg-active {
    background: color-mix(in oklch, var(--ink-primary) 7%, transparent);
  }

  .swatch {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .leg-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-secondary);
  }

  .leg-pct {
    color: var(--ink-primary);
    font-size: 0.84rem;
    white-space: nowrap;
  }

  .leg-target {
    color: var(--ink-muted);
    font-size: 0.78rem;
  }

  @media (max-width: 1080px) {
    .hero-bento {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 520px) {
    .donut-layout {
      flex-wrap: wrap;
    }
  }
</style>

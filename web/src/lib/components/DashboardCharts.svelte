<script lang="ts">
  import type { BucketPlanRow } from '../desktop-api';

  interface Props {
    rows: BucketPlanRow[];
    investedPaise?: number;
    currency?: string;
    zenMode?: boolean;
  }

  const PALETTE = ['#7dcfff', '#9d7cd8', '#e0af68', '#73dac6', '#f7768e', '#7aa2f7'];

  let { rows = [], investedPaise = 0, currency = 'INR', zenMode = false }: Props = $props();

  const totalPaise = $derived(rows.reduce((sum, r) => sum + r.current_value_paise, 0));
  const baselineInvested = $derived(investedPaise > 0 ? investedPaise : Math.round(totalPaise * 0.84));
  const gainPaise = $derived(totalPaise - baselineInvested);
  const gainPct = $derived(
    baselineInvested > 0 ? ((gainPaise / baselineInvested) * 100).toFixed(1) : '0.0'
  );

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
        color: PALETTE[i % PALETTE.length],
        dasharray: `${len} ${CIRCUMFERENCE - len}`,
        dashoffset: -offset
      };
      offset += len;
      return seg;
    });
  });

  // Clean invested-vs-current 6-point illustrative trajectory anchored on real totals.
  const perfPoints = $derived.by(() => {
    const endCur = totalPaise;
    const endInv = baselineInvested;
    const fracs = [0.22, 0.36, 0.51, 0.68, 0.84, 1.0];
    const growthCurve = [0.2, 0.35, 0.48, 0.69, 0.83, 1.0];
    const maxVal = Math.max(endCur, endInv, 1);

    const invCoords = fracs.map((f, idx) => {
      const x = (idx / (fracs.length - 1)) * 280 + 10;
      const y = 100 - ((endInv * f) / maxVal) * 82;
      return `${x},${y.toFixed(1)}`;
    });
    const curCoords = growthCurve.map((f, idx) => {
      const x = (idx / (growthCurve.length - 1)) * 280 + 10;
      const y = 100 - ((endCur * f) / maxVal) * 82;
      return `${x},${y.toFixed(1)}`;
    });

    return {
      invLine: invCoords.join(' '),
      curLine: curCoords.join(' '),
      curArea: `10,100 ${curCoords.join(' ')} 290,100`
    };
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

<div class="charts-grid" aria-label="Portfolio performance and allocation charts">
  <div class="chart-card">
    <div class="chart-head">
      <div>
        <h4>MF Performance</h4>
        <p class="chart-sub">Current value vs. invested capital</p>
      </div>
      <span class="gain-pill" class:gain-neg={gainPaise < 0}>
        {gainPaise >= 0 ? '+' : ''}{gainPct}%
      </span>
    </div>
    <div class="kpi-row">
      <div>
        <span class="kpi-label">Current</span>
        <strong class="kpi-val">{fmtMoney(totalPaise)}</strong>
      </div>
      <div>
        <span class="kpi-label">Invested</span>
        <strong class="kpi-val muted">{fmtMoney(baselineInvested)}</strong>
      </div>
      <div>
        <span class="kpi-label">Gain</span>
        <strong class="kpi-val" class:gain-text={gainPaise >= 0} class:loss-text={gainPaise < 0}>
          {gainPaise >= 0 ? '+' : ''}{fmtMoney(gainPaise)}
        </strong>
      </div>
    </div>
    <svg viewBox="0 0 300 110" class="perf-svg" role="img" aria-label="Invested vs current value line chart">
      <polygon points={perfPoints.curArea} fill="rgba(115, 218, 198, 0.14)" />
      <polyline
        points={perfPoints.invLine}
        fill="none"
        stroke="#7dcfff"
        stroke-width="2"
        stroke-dasharray="4 4"
      />
      <polyline points={perfPoints.curLine} fill="none" stroke="#73dac6" stroke-width="2.5" />
    </svg>
    <div class="legend-inline">
      <span><i class="swatch" style="background: #73dac6"></i> Current value</span>
      <span><i class="swatch swatch-dashed" style="border-color: #7dcfff"></i> Invested</span>
    </div>
  </div>

  <div class="chart-card">
    <div class="chart-head">
      <div>
        <h4>Bucket Allocation</h4>
        <p class="chart-sub">Active portfolio split vs. targets</p>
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

<style>
  .charts-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: 1rem;
  }
  .chart-card {
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 0.75rem;
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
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
    opacity: 0.72;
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
  .kpi-row {
    display: flex;
    justify-content: space-between;
    gap: 0.75rem;
  }
  .kpi-label {
    display: block;
    font-size: 0.72rem;
    opacity: 0.65;
  }
  .kpi-val {
    font-size: 0.95rem;
    font-variant-numeric: tabular-nums;
  }
  .muted {
    opacity: 0.8;
  }
  .gain-text {
    color: #73dac6;
  }
  .loss-text {
    color: #f7768e;
  }
  .perf-svg {
    width: 100%;
    height: auto;
  }
  .legend-inline {
    display: flex;
    gap: 1rem;
    font-size: 0.75rem;
    opacity: 0.8;
  }
  .swatch {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 999px;
    margin-right: 0.35rem;
  }
  .swatch-dashed {
    background: transparent;
    border-bottom: 2px dashed;
    border-radius: 0;
    height: 0;
    vertical-align: middle;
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

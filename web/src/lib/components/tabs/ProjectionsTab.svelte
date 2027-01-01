<script lang="ts">
  import { scaleLinear } from 'd3-scale';
  import { line as d3Line, curveMonotoneX } from 'd3-shape';
  import { Spring } from 'svelte/motion';
  import {
    runSipProjection,
    type ProjectionResult,
    type SipScenario
  } from '../../desktop-api';
  import { fmtMoney as formatCachedMoney } from '../../formatters';

  interface Props {
    initialCorpusPaise: number;
    initialCostBasisPaise: number;
    detectedMonthlySipPaise: number;
    currency?: string;
    zenMode?: boolean;
  }

  type ViewMode = 'nominal' | 'real' | 'post_tax';

  const COLORS = [
    'var(--bucket-legacy)',
    'var(--bucket-gold)',
    'var(--bucket-core)',
    'var(--bucket-liquid)',
    'var(--bucket-satellite)'
  ];

  let {
    initialCorpusPaise,
    initialCostBasisPaise,
    detectedMonthlySipPaise,
    currency = 'INR',
    zenMode = false
  }: Props = $props();

  let horizonYears = $state(15);
  let cagrPct = $state(12);
  let inflationPct = $state(6);
  let monthlySipInr = $state(0);
  let stepUpPct = $state(10);
  let coastStopYears = $state(5);
  let customSipInr = $state(50000);
  let annualHarvest = $state(true);
  let viewMode = $state<ViewMode>('post_tax');
  let result = $state<ProjectionResult | null>(null);
  let errorMsg = $state<string | null>(null);
  let hoveredYear = $state<number | null>(null);
  let seededFromSip = false;

  const crosshairX = new Spring(48, { stiffness: 0.25, damping: 0.72 });

  const fmtMoney = (paise: number) => formatCachedMoney(paise, currency, zenMode);
  const safeNum = (v: number, fallback: number) => (Number.isFinite(v) ? v : fallback);
  const fmtCompact = (paise: number) => {
    if (zenMode) return '••';
    if (paise >= 1_000_000_000) return `₹${(paise / 1_000_000_000).toFixed(1)}Cr`;
    if (paise >= 10_000_000) return `₹${Math.round(paise / 10_000_000)}L`;
    return `₹${Math.round(paise / 100_000)}k`;
  };

  $effect(() => {
    if (!seededFromSip && detectedMonthlySipPaise > 0) {
      monthlySipInr = Math.round(detectedMonthlySipPaise / 100);
      seededFromSip = true;
    } else if (!seededFromSip && monthlySipInr === 0) {
      monthlySipInr = 25000;
    }
  });

  function valueOf(pt: {
    nominal_value_paise: number;
    real_value_paise: number;
    est_post_tax_value_paise: number;
  }): number {
    if (viewMode === 'real') return pt.real_value_paise;
    if (viewMode === 'post_tax') return pt.est_post_tax_value_paise;
    return pt.nominal_value_paise;
  }

  let reqSeq = 0;
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  async function compute() {
    const seq = ++reqSeq;
    errorMsg = null;
    const hY = Math.max(1, Math.min(40, Math.round(safeNum(horizonYears, 15))));
    const cagr = Math.max(0, Math.min(40, safeNum(cagrPct, 12)));
    const inf = Math.max(0, Math.min(20, safeNum(inflationPct, 6)));
    const sip = Math.max(0, Math.round(safeNum(monthlySipInr, 0)));
    const step = Math.max(0, Math.min(50, safeNum(stepUpPct, 0)));
    const coast = Math.max(0, Math.min(hY, Math.round(safeNum(coastStopYears, 5))));
    const custom = Math.max(0, Math.round(safeNum(customSipInr, 0)));
    const scenarios: SipScenario[] = [
      { id: 'stop_now', label: 'Stop SIP Now', kind: 'STOP_NOW' },
      {
        id: 'coast',
        label: `Stop After ${coast}Y`,
        kind: 'STOP_AFTER_YEARS',
        stop_after_years: coast
      },
      { id: 'continue', label: 'Continue Current', kind: 'CONTINUE_CURRENT' },
      {
        id: 'step_up',
        label: `Step-Up ${step}%/yr`,
        kind: 'STEP_UP',
        annual_step_up_bps: Math.round(step * 100)
      },
      {
        id: 'custom',
        label: zenMode ? 'Custom SIP' : `Custom ₹${Math.round(custom / 1000)}k`,
        kind: 'CUSTOM',
        monthly_sip_paise: custom * 100,
        annual_step_up_bps: 0
      }
    ];
    try {
      const next = await runSipProjection({
        current_corpus_paise: Math.max(0, initialCorpusPaise),
        current_cost_basis_paise: Math.max(0, initialCostBasisPaise),
        base_monthly_sip_paise: sip * 100,
        horizon_years: hY,
        expected_cagr_bps: Math.round(cagr * 100),
        inflation_bps: Math.round(inf * 100),
        annual_ltcg_harvest: annualHarvest,
        scenarios
      });
      if (seq === reqSeq) result = next;
    } catch (err) {
      if (seq === reqSeq) errorMsg = err instanceof Error ? err.message : String(err);
    }
  }

  $effect(() => {
    void initialCorpusPaise;
    void initialCostBasisPaise;
    void horizonYears;
    void cagrPct;
    void inflationPct;
    void monthlySipInr;
    void stepUpPct;
    void coastStopYears;
    void customSipInr;
    void annualHarvest;
    void zenMode;
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      void compute();
    }, 60);
  });

  const W = 680;
  const H = 240;
  const PAD_L = 56;
  const PAD_R = 20;
  const PAD_T = 18;
  const PAD_B = 28;

  const chart = $derived.by(() => {
    if (!result || result.scenarios.length === 0) return null;
    const maxY = Math.max(
      1,
      ...result.scenarios.flatMap((s) => s.points.map((p) => valueOf(p)))
    );
    const xScale = scaleLinear().domain([0, Math.max(1, result.horizon_years)]).range([PAD_L, W - PAD_R]);
    const yScale = scaleLinear().domain([0, maxY]).nice(4).range([H - PAD_B, PAD_T]);
    const pathGen = d3Line<{ year: number; v: number }>()
      .x((d) => xScale(d.year))
      .y((d) => yScale(d.v))
      .curve(curveMonotoneX);

    const lines = result.scenarios.map((s, idx) => ({
      id: s.id,
      label: s.label,
      color: COLORS[idx % COLORS.length],
      d: pathGen(s.points.map((p) => ({ year: p.year, v: valueOf(p) }))) ?? ''
    }));
    const yTicks = yScale.ticks(4).map((val) => ({ y: yScale(val), label: fmtCompact(val) }));
    const xTicks = xScale.ticks(Math.min(6, result.horizon_years)).map((yr) => ({
      x: xScale(yr),
      label: `${Math.round(yr)}Y`
    }));
    return { lines, yTicks, xTicks, xScale, yScale };
  });

  function handlePointerMove(e: PointerEvent) {
    if (!chart || !result) return;
    const rect = (e.currentTarget as SVGSVGElement).getBoundingClientRect();
    const svgX = ((e.clientX - rect.left) / rect.width) * W;
    const rawYear = chart.xScale.invert(svgX);
    const clamped = Math.max(0, Math.min(result.horizon_years, Math.round(rawYear)));
    hoveredYear = clamped;
    crosshairX.target = chart.xScale(clamped);
  }

  const milestones = $derived.by(() => {
    if (!result) return [];
    const targets = [5, 10, 15, 20, result.horizon_years].filter(
      (y, i, arr) => y <= result!.horizon_years && arr.indexOf(y) === i
    );
    return targets.sort((a, b) => a - b);
  });
</script>

<div class="proj-wrap">
  <div class="card">
    <div class="card-head-row">
      <div>
        <h3>SIP Scenario Projector</h3>
        <p class="subtitle">
          Smooth monthly compounding seeded from your live corpus &amp; cost basis (incl. 4% cess, excl. surcharge).
        </p>
      </div>
      <div class="mode-pills" role="group" aria-label="Projection value mode">
        <button type="button" class="chip" class:chip-active={viewMode === 'nominal'} onclick={() => (viewMode = 'nominal')}>
          Nominal
        </button>
        <button type="button" class="chip" class:chip-active={viewMode === 'real'} onclick={() => (viewMode = 'real')}>
          Today's ₹
        </button>
        <button type="button" class="chip" class:chip-active={viewMode === 'post_tax'} onclick={() => (viewMode = 'post_tax')}>
          Post-Tax (est.)
        </button>
      </div>
    </div>

    <div class="controls-grid">
      <label class="ctrl">
        <span>Horizon (years)</span>
        <input type="number" min="1" max="40" bind:value={horizonYears} />
      </label>
      <label class="ctrl">
        <span>Expected CAGR %</span>
        <input type="number" min="0" max="40" step="0.5" bind:value={cagrPct} />
      </label>
      <label class="ctrl">
        <span>Inflation %</span>
        <input type="number" min="0" max="20" step="0.5" bind:value={inflationPct} />
      </label>
      <label class="ctrl">
        <span>Current SIP (₹/mo)</span>
        <input type="number" min="0" step="1000" data-sensitive="currency" bind:value={monthlySipInr} />
      </label>
      <label class="ctrl">
        <span>Step-Up %/yr</span>
        <input type="number" min="0" max="50" step="1" bind:value={stepUpPct} />
      </label>
      <label class="ctrl">
        <span>Coast Stop After (Y)</span>
        <input type="number" min="0" max="40" bind:value={coastStopYears} />
      </label>
      <label class="ctrl">
        <span>Custom SIP (₹/mo)</span>
        <input type="number" min="0" step="1000" data-sensitive="currency" bind:value={customSipInr} />
      </label>
      <label class="ctrl check-ctrl">
        <input type="checkbox" bind:checked={annualHarvest} />
        <span>Annual ₹1.25L March LTCG harvest</span>
      </label>
    </div>

    {#if errorMsg}
      <div class="alert alert-error" role="alert">{errorMsg}</div>
    {/if}

    {#if chart}
      <div class="chart-box">
        <svg
          viewBox="0 0 {W} {H}"
          class="proj-svg"
          role="img"
          aria-label="SIP scenario projection chart"
          onpointermove={handlePointerMove}
          onpointerleave={() => (hoveredYear = null)}
        >
          {#each chart.yTicks as g (g.y)}
            <line x1={PAD_L} x2={W - PAD_R} y1={g.y} y2={g.y} class="grid-line" />
            <text x={PAD_L - 8} y={g.y + 3} text-anchor="end" class="axis-label" data-sensitive="currency">
              {g.label}
            </text>
          {/each}
          {#each chart.xTicks as x (x.x)}
            <text x={x.x} y={H - 8} text-anchor="middle" class="axis-label">{x.label}</text>
          {/each}
          {#each chart.lines as line (line.id)}
            <path d={line.d} fill="none" stroke={line.color} stroke-width="2.2" stroke-linecap="round" />
          {/each}
          {#if hoveredYear !== null}
            <line x1={crosshairX.current} x2={crosshairX.current} y1={PAD_T} y2={H - PAD_B} class="crosshair" />
            {#each result?.scenarios ?? [] as s, idx (s.id)}
              {@const pt = s.points.find((p) => p.year === hoveredYear)}
              {#if pt}
                <circle
                  cx={crosshairX.current}
                  cy={chart.yScale(valueOf(pt))}
                  r="4"
                  fill={COLORS[idx % COLORS.length]}
                  stroke="var(--bg-canvas)"
                  stroke-width="1.5"
                />
              {/if}
            {/each}
          {/if}
        </svg>

        {#if hoveredYear !== null && result}
          <div class="hover-strip tnum" role="status">
            <strong>Year {hoveredYear}:</strong>
            {#each result.scenarios as s, idx (s.id)}
              {@const pt = s.points.find((p) => p.year === hoveredYear)}
              {#if pt}
                <span class="hover-item">
                  <span class="swatch" style="background: {COLORS[idx % COLORS.length]}"></span>
                  {s.label}: <strong data-sensitive="currency">{fmtMoney(valueOf(pt))}</strong>
                </span>
              {/if}
            {/each}
          </div>
        {:else}
          <div class="legend">
            {#each chart.lines as line (line.id)}
              <span class="legend-item">
                <span class="swatch" style="background: {line.color}"></span>
                {line.label}
              </span>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>

  {#if result && milestones.length > 0}
    <div class="card">
      <h4>Milestone Comparison</h4>
      <div class="table-wrap">
        <table class="ms-table">
          <thead>
            <tr>
              <th>Scenario</th>
              {#each milestones as yr (yr)}
                <th class="num">{yr}Y</th>
              {/each}
              <th class="num">Total Invested</th>
            </tr>
          </thead>
          <tbody>
            {#each result.scenarios as scen, i (scen.id)}
              {@const lastPt = scen.points[scen.points.length - 1]}
              <tr>
                <td>
                  <span class="swatch" style="background: {COLORS[i % COLORS.length]}"></span>
                  {scen.label}
                </td>
                {#each milestones as yr (yr)}
                  {@const pt = scen.points.find((p) => p.year === yr)}
                  <td class="num tnum" data-sensitive="currency">
                    {pt ? fmtMoney(valueOf(pt)) : '—'}
                  </td>
                {/each}
                <td class="num tnum muted" data-sensitive="currency">
                  {lastPt ? fmtMoney(lastPt.invested_paise) : '—'}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </div>
  {/if}
</div>

<style>
  .proj-wrap {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .mode-pills {
    display: flex;
    gap: 0.35rem;
    flex-wrap: wrap;
  }
  .chip {
    background: var(--bg-elevated);
    border: 1px solid var(--border-hair);
    color: var(--ink-secondary);
    border-radius: var(--radius-pill);
    padding: 0.3rem 0.7rem;
    font-size: 0.78rem;
  }
  .chip-active {
    background: var(--state-action-soft);
    border-color: var(--state-action);
    color: var(--ink-primary);
  }
  .controls-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 0.7rem;
    margin: 0.75rem 0 1rem;
  }
  .ctrl {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    font-size: 0.78rem;
    color: var(--ink-secondary);
  }
  .ctrl input[type='number'] {
    background: var(--bg-canvas);
    border: 1px solid var(--border-input);
    color: var(--ink-primary);
    border-radius: var(--radius-sm);
    padding: 0.4rem 0.55rem;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }
  .check-ctrl {
    flex-direction: row;
    align-items: center;
    gap: 0.45rem;
    align-self: end;
    padding-bottom: 0.4rem;
  }
  .chart-box {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
  }
  .proj-svg {
    width: 100%;
    height: auto;
    display: block;
    cursor: crosshair;
  }
  .grid-line {
    stroke: var(--border-hair);
    stroke-width: 1;
    stroke-dasharray: 3 4;
  }
  .crosshair {
    stroke: var(--ink-muted);
    stroke-width: 1;
    stroke-dasharray: 2 3;
  }
  .axis-label {
    fill: var(--ink-muted);
    font-size: 9.5px;
    font-family: var(--font-mono);
  }
  .legend,
  .hover-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 0.85rem;
    font-size: 0.78rem;
    color: var(--ink-secondary);
    align-items: center;
  }
  .hover-strip {
    background: var(--bg-elevated);
    border: 1px solid var(--border-hair);
    border-radius: var(--radius-sm);
    padding: 0.4rem 0.65rem;
  }
  .legend-item,
  .hover-item {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
  }
  .swatch {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 999px;
    margin-right: 0.25rem;
    vertical-align: middle;
  }
  .table-wrap {
    overflow-x: auto;
  }
  .ms-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.84rem;
  }
  .ms-table th,
  .ms-table td {
    padding: 0.55rem 0.65rem;
    border-bottom: 1px solid var(--border-hair);
    text-align: left;
  }
  .ms-table th.num,
  .ms-table td.num {
    text-align: right;
  }
  .muted {
    color: var(--ink-muted);
  }
</style>

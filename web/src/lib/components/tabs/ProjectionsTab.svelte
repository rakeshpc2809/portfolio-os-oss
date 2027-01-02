<script lang="ts">
  import { createLinearScale, monotoneLinePath } from '../../charts';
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
  let userEditedSip = $state(false);
  let chartBoxEl = $state<HTMLDivElement | null>(null);
  let chartW = $state(920);
  let hiddenScenarioIds = $state<string[]>([]);

  $effect(() => {
    if (!chartBoxEl) return;
    const syncWidth = () => {
      const w = chartBoxEl?.clientWidth ?? 0;
      if (w > 200) chartW = w;
    };
    syncWidth();
    window.addEventListener('resize', syncWidth);
    return () => window.removeEventListener('resize', syncWidth);
  });

  const crosshairX = new Spring(64, { stiffness: 0.25, damping: 0.78 });

  const fmtMoney = (paise: number) => formatCachedMoney(paise, currency, zenMode);
  const safeNum = (v: number, fallback: number) => (Number.isFinite(v) ? v : fallback);
  const fmtCompact = (paise: number) => {
    if (zenMode) return '••';
    if (paise >= 1_000_000_000) return `₹${(paise / 1_000_000_000).toFixed(1)}Cr`;
    if (paise >= 10_000_000) return `₹${Math.round(paise / 10_000_000)}L`;
    return `₹${Math.round(paise / 100_000)}k`;
  };

  $effect(() => {
    if (!userEditedSip && detectedMonthlySipPaise > 0) {
      monthlySipInr = Math.round(detectedMonthlySipPaise / 100);
    } else if (!userEditedSip && monthlySipInr === 0) {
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

  const W = $derived(Math.max(520, chartW));
  const H = 360;
  const PAD_L = 68;
  const PAD_R = 24;
  const PAD_T = 22;
  const PAD_B = 34;

  function toggleScenario(id: string) {
    if (hiddenScenarioIds.includes(id)) {
      hiddenScenarioIds = hiddenScenarioIds.filter((x) => x !== id);
    } else {
      hiddenScenarioIds = [...hiddenScenarioIds, id];
    }
  }

  function soloScenario(id: string) {
    if (!result) return;
    const allIds = result.scenarios.map((s) => s.id);
    if (hiddenScenarioIds.length === allIds.length - 1 && !hiddenScenarioIds.includes(id)) {
      hiddenScenarioIds = [];
    } else {
      hiddenScenarioIds = allIds.filter((x) => x !== id);
    }
  }

  const chart = $derived.by(() => {
    if (!result || result.scenarios.length === 0) return null;
    const visible = result.scenarios.filter((s) => !hiddenScenarioIds.includes(s.id));
    const pool = visible.length > 0 ? visible : result.scenarios;
    const maxY = Math.max(
      1,
      ...pool.flatMap((s) => s.points.map((p) => valueOf(p)))
    );
    const xScale = createLinearScale([0, Math.max(1, result.horizon_years)], [PAD_L, W - PAD_R]);
    const yScale = createLinearScale([0, maxY], [H - PAD_B, PAD_T]).nice(4);

    const lines = result.scenarios.map((s, idx) => {
      const d = monotoneLinePath(s.points.map((p) => ({ x: xScale(p.year), y: yScale(valueOf(p)) })));
      const firstX = xScale(s.points[0]?.year ?? 0);
      const lastX = xScale(s.points[s.points.length - 1]?.year ?? result!.horizon_years);
      const baseY = H - PAD_B;
      return {
        id: s.id,
        label: s.label,
        color: COLORS[idx % COLORS.length],
        hidden: hiddenScenarioIds.includes(s.id),
        d,
        areaD: `${d}L${lastX},${baseY}L${firstX},${baseY}Z`
      };
    });
    const yTicks = yScale.ticks(5).map((val) => ({ y: yScale(val), label: fmtCompact(val) }));
    const xTicks = xScale.ticks(Math.min(8, result.horizon_years)).map((yr) => ({
      x: xScale(yr),
      label: yr === 0 ? 'Now' : `${Math.round(yr)}Y`
    }));
    const leadLine = [...lines].reverse().find((l) => !l.hidden) ?? lines[lines.length - 1];
    return { lines, yTicks, xTicks, xScale, yScale, leadLine };
  });

  function handlePointerMove(e: PointerEvent) {
    if (!chart || !result) return;
    const rect = (e.currentTarget as SVGSVGElement).getBoundingClientRect();
    if (rect.width <= 0) return;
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
        <input
          type="number"
          min="0"
          step="1000"
          data-sensitive="currency"
          value={monthlySipInr}
          oninput={(e) => {
            userEditedSip = true;
            monthlySipInr = Number((e.currentTarget as HTMLInputElement).value);
          }}
        />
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
      <div class="chart-box" bind:this={chartBoxEl}>
        <svg
          viewBox="0 0 {W} {H}"
          class="proj-svg"
          role="img"
          aria-label="SIP scenario projection chart"
          onpointermove={handlePointerMove}
          onpointerleave={() => (hoveredYear = null)}
        >
          <defs>
            <linearGradient id="proj-area-grad" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stop-color={chart.leadLine.color} stop-opacity="0.22" />
              <stop offset="100%" stop-color={chart.leadLine.color} stop-opacity="0" />
            </linearGradient>
          </defs>
          {#each chart.yTicks as g (g.y)}
            <line x1={PAD_L} x2={W - PAD_R} y1={g.y} y2={g.y} class="grid-line" />
            <text x={PAD_L - 10} y={g.y + 4} text-anchor="end" class="axis-label mono" data-sensitive="currency">
              {g.label}
            </text>
          {/each}
          {#each chart.xTicks as x (x.x)}
            <text x={x.x} y={H - 10} text-anchor="middle" class="axis-label mono">{x.label}</text>
          {/each}
          <path d={chart.leadLine.areaD} fill="url(#proj-area-grad)" />
          {#each chart.lines as line (line.id)}
            {#if !line.hidden}
              <path d={line.d} fill="none" stroke={line.color} stroke-width="2.4" stroke-linecap="round" />
            {/if}
          {/each}
          {#if hoveredYear !== null}
            <line x1={crosshairX.current} x2={crosshairX.current} y1={PAD_T} y2={H - PAD_B} class="crosshair" />
            {#each result?.scenarios ?? [] as s, idx (s.id)}
              {@const pt = s.points.find((p) => p.year === hoveredYear)}
              {#if pt && !hiddenScenarioIds.includes(s.id)}
                <circle
                  cx={crosshairX.current}
                  cy={chart.yScale(valueOf(pt))}
                  r="4.5"
                  fill={COLORS[idx % COLORS.length]}
                  stroke="var(--bg-canvas)"
                  stroke-width="2"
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
              {#if pt && !hiddenScenarioIds.includes(s.id)}
                <span class="hover-item">
                  <span class="swatch" style="background: {COLORS[idx % COLORS.length]}"></span>
                  {s.label}: <strong class="mono" data-sensitive="currency">{fmtMoney(valueOf(pt))}</strong>
                </span>
              {/if}
            {/each}
          </div>
        {:else}
          <div class="legend" role="group" aria-label="Toggle or double-click to solo scenarios">
            {#each chart.lines as line (line.id)}
              <button
                type="button"
                class="legend-item"
                style="opacity: {line.hidden ? 0.4 : 1}; background: transparent; border: none; color: inherit; padding: 0.15rem 0.35rem; border-radius: var(--radius-xs);"
                title="Click to toggle · Double-click to solo"
                onclick={() => toggleScenario(line.id)}
                ondblclick={() => soloScenario(line.id)}
              >
                <span class="swatch" style="background: {line.color}"></span>
                {line.label}
              </button>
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

<script lang="ts">
  import DashboardCharts from '../DashboardCharts.svelte';
  import FundPerformanceCharts from '../FundPerformanceCharts.svelte';
  import RebalanceWaterfall from '../RebalanceWaterfall.svelte';
  import { fmtCurrency, fmtPct, type DetectedSipSummary } from '../../state/portfolio-helpers';
  import type {
    FifoTaxSummary,
    PolicyConfig,
    RebalancePlan,
    WaterfallResult
  } from '../../desktop-api';

  interface Props {
    policy: PolicyConfig | null;
    fifoSummary: FifoTaxSummary | null;
    plan: RebalancePlan | null;
    waterfall: WaterfallResult | null;
    hasRealHoldings: boolean;
    useSampleData: boolean;
    inflowInr: number;
    detectedSip: DetectedSipSummary;
    schemeNameByIsin: Map<string, string>;
    zenMode: boolean;
    onNavigate: (tab: 'overview' | 'buckets' | 'import' | 'tax' | 'projections') => void;
    onInflowChange: (nextInr: number) => void;
    onToggleSampleData: (enabled: boolean) => void;
    onRefreshPlan: () => void;
  }

  let {
    policy,
    fifoSummary,
    plan,
    waterfall,
    hasRealHoldings,
    useSampleData,
    inflowInr,
    detectedSip,
    schemeNameByIsin,
    zenMode,
    onNavigate,
    onInflowChange,
    onToggleSampleData,
    onRefreshPlan
  }: Props = $props();

  let showSipBreakdown = $state(false);
  const currency = $derived(policy?.base_currency || 'INR');
  const fmtMoney = (paise: number) => fmtCurrency(paise, currency, zenMode);
</script>

{#if !hasRealHoldings && !useSampleData}
  <div class="card empty-state">
    <h3>No portfolio data yet</h3>
    <p class="subtitle">
      Start by importing your CAS PDF or broker CSV, then assign your ISINs to buckets.
    </p>
    <div class="chips">
      <button type="button" class="btn-primary" onclick={() => onNavigate('import')}>
        Go to Import
      </button>
      <button type="button" class="btn-secondary" onclick={() => onNavigate('buckets')}>
        Configure Buckets
      </button>
      <button type="button" class="btn-secondary" onclick={() => onToggleSampleData(true)}>
        Preview with sample data
      </button>
    </div>
  </div>
{:else if plan}
  {#if !hasRealHoldings && useSampleData}
    <div class="alert sample-banner" role="status">
      <span>Showing illustrative sample data — import your CAS PDF or CSV for real figures.</span>
      <button type="button" class="btn-secondary" onclick={() => onToggleSampleData(false)}>
        Hide sample data
      </button>
    </div>
  {/if}
  {#if fifoSummary && fifoSummary.unmapped_isins.length > 0 && hasRealHoldings}
    <div class="alert sample-banner" role="status">
      <span>
        {fifoSummary.unmapped_isins.length} imported ISIN(s) are not assigned to a bucket yet
        and are excluded from active drift math.
      </span>
      <button type="button" class="btn-secondary" onclick={() => onNavigate('buckets')}>
        Assign ISINs
      </button>
    </div>
  {/if}

  <DashboardCharts
    rows={plan.rows}
    investedPaise={hasRealHoldings ? (fifoSummary?.total_invested_paise ?? 0) : 0}
    currentTotalPaise={hasRealHoldings ? (fifoSummary?.total_current_value_paise ?? 0) : 0}
    xirrBps={hasRealHoldings ? (fifoSummary?.xirr_bps ?? null) : null}
    {currency}
    {zenMode}
  />

  {#if hasRealHoldings && fifoSummary && fifoSummary.open_lots.length > 0}
    <FundPerformanceCharts
      lots={fifoSummary.open_lots}
      {policy}
      schemeNames={schemeNameByIsin}
      {zenMode}
    />
  {/if}

  <div class="card">
    <div
      class="verdict-banner"
      class:verdict-ok={plan.verdict.startsWith('Balanced')}
      class:verdict-action={!plan.verdict.startsWith('Balanced')}
    >
      {plan.verdict}
    </div>

    {#if hasRealHoldings && detectedSip.totalMonthlyPaise > 0}
      <div class="sip-strip">
        <div style="flex:1;min-width:220px;">
          <div>
            <span class="subtitle" style="margin:0;">
              Recurring SIP ({detectedSip.byScheme.length} scheme{detectedSip.byScheme.length === 1 ? '' : 's'}, separate from lump-sum inflows):
            </span>
            <strong class="val-cyan" style="margin-left:0.4rem;">
              {fmtMoney(detectedSip.totalMonthlyPaise)} / month
            </strong>
          </div>
          {#if detectedSip.recentLumpSumPaise > 0}
            <div class="subtitle" style="margin-top:0.15rem;">
              Other non-SIP inflows (last {detectedSip.monthsCount} active months, excluded):
              {fmtMoney(detectedSip.recentLumpSumPaise)}
            </div>
          {/if}
          {#if showSipBreakdown}
            <ul class="scheme-list" style="margin-top:0.45rem;">
              {#each detectedSip.byScheme as s (s.isin)}
                <li>
                  <span class="mono">{s.isin}</span>
                  <span class="scheme-name">{s.name} ({s.monthsHit}/{detectedSip.monthsCount} mo)</span>
                  <strong class="val-cyan num">{fmtMoney(s.monthlyPaise)}</strong>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
        <div class="chips">
          <button type="button" class="chip" onclick={() => (showSipBreakdown = !showSipBreakdown)}>
            {showSipBreakdown ? 'Hide breakdown' : 'Show breakdown'}
          </button>
          <button
            type="button"
            class="chip"
            onclick={() => onInflowChange(Math.round(detectedSip.totalMonthlyPaise / 100))}
          >
            Use as inflow
          </button>
        </div>
      </div>
    {/if}

    <div class="inflow-controls">
      <label for="inflow-slider">
        Plan next investment: <strong>{fmtMoney(inflowInr * 100)}</strong>
      </label>
      <input
        id="inflow-slider"
        type="range"
        min="0"
        max="200000"
        step="1000"
        value={inflowInr}
        oninput={(e) => onInflowChange(Number((e.currentTarget as HTMLInputElement).value))}
      />
      <div class="chips">
        {#each [0, 10000, 25000, 50000, 100000] as amt}
          <button type="button" class="chip" onclick={() => onInflowChange(amt)}>
            {fmtMoney(amt * 100)}
          </button>
        {/each}
      </div>
    </div>

    <RebalanceWaterfall
      rows={plan.rows}
      inflowPaise={plan.inflow_paise}
      unallocatedCashPaise={plan.unallocated_cash_paise}
      {currency}
      {zenMode}
    />

    <div class="explain-box" aria-label="Why this plan is suggested">
      <div class="card-head-row">
        <h4>Why this plan? (v3.0 Decision Flow)</h4>
        <span class="subtitle">
          Rules: {policy?.triggers.cooldown_days ?? 30}d cooldown ·
          Min trade {fmtMoney(policy?.triggers.min_trade_paise ?? 100000)} ·
          Liquid cap {((policy?.triggers.liquid_hard_cap_bps ?? 1500) / 100).toFixed(0)}% ·
          Taxable trim {((policy?.triggers.taxable_trim_fraction_bps ?? 5000) / 100).toFixed(0)}%
        </span>
      </div>

      <div class="flow-steps">
        <div class="flow-step flow-cyan">
          <span class="flow-num">1 · Check Bands</span>
          <p>
            Compare each active bucket against its allowed safe band. Legacy &amp; excluded
            buckets never distort these percentages.
          </p>
        </div>
        <span class="flow-arrow" aria-hidden="true">→</span>
        <div class="flow-step flow-emerald">
          <span class="flow-num">2 · Fresh Cash First</span>
          <p>
            Route your new investment into the most underweight buckets first — zero sells,
            zero taxes, zero exit load.
          </p>
        </div>
        <span class="flow-arrow" aria-hidden="true">→</span>
        <div class="flow-step flow-amber">
          <span class="flow-num">3 · Tax-Aware Trim Only If Needed</span>
          <p>
            If a bucket still breaches its upper ceiling, sell strictly FIFO in order:
            <strong>Legacy → Losses → ₹1.25L Exempt LTCG → 50% Taxable LTCG → Urgent STCG</strong>.
          </p>
        </div>
      </div>

      <ul class="why-list">
        {#each plan.rows as row (row.bucket_id)}
          {@const cfg = policy?.buckets.find((b) => b.id === row.bucket_id)}
          {@const lowBps = Math.max(0, row.target_bps - (cfg?.band_lower_bps ?? 0))}
          {@const highBps = row.target_bps + (cfg?.band_upper_bps ?? 0)}
          <li
            class:why-under={row.status === 'UNDERWEIGHT'}
            class:why-over={row.status === 'OVERWEIGHT'}
            class:why-ok={row.status === 'BALANCED'}
          >
            <div class="why-head">
              <strong>{row.name}</strong>
              <span
                class="pill"
                class:pill-harvest={row.status === 'UNDERWEIGHT'}
                class:pill-stcg={row.status === 'OVERWEIGHT'}
                class:pill-ltcg={row.status === 'BALANCED'}
              >
                {row.status}
              </span>
            </div>
            <div class="why-detail">
              Currently <strong>{fmtPct(row.current_bps)}</strong> (safe band {fmtPct(lowBps)}–{fmtPct(highBps)}, target {fmtPct(row.target_bps)}).
              {#if row.suggested_buy_paise > 0}
                Suggested buy: <strong class="val-pos">+{fmtMoney(row.suggested_buy_paise)}</strong> → moves to <strong>{fmtPct(row.after_inflow_bps)}</strong>.
              {:else if row.suggested_sell_paise > 0}
                Still above ceiling after inflow — suggested trim: <strong class="val-neg">−{fmtMoney(row.suggested_sell_paise)}</strong>.
              {:else}
                No trade needed right now.
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    </div>

    {#if plan.trim_routes && plan.trim_routes.length > 0}
      <div class="trim-routes">
        <h4>Where Excess Trim Proceeds Should Go</h4>
        <p class="preview-summary">
          When you sell overweight buckets above their ceiling, move that money here in
          priority order (underweight deficits first, then your liquid/arbitrage sink up to its
          cap):
        </p>
        <ul class="scheme-list">
          {#each plan.trim_routes as route, idx (`${idx}-${route.target_bucket_id}-${route.reason}`)}
            <li>
              <span class="pill pill-harvest">Move #{idx + 1}</span>
              <span class="scheme-name">
                Move into <strong>{route.target_bucket_name}</strong> — {route.reason}
              </span>
              <span class="val-pos num"><strong>{fmtMoney(route.amount_paise)}</strong></span>
            </li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if waterfall && waterfall.steps.length > 0}
      <div class="trim-routes">
        <div class="card-head-row">
          <h4>v3.0 Tax-Aware Trim Waterfall</h4>
          <span class="subtitle">
            Tax drag (incl. 4% cess):
            <strong class={waterfall.total_tax_drag_paise > 0 ? 'val-neg' : 'val-pos'}>
              {fmtMoney(waterfall.total_tax_drag_paise)}
            </strong>
            · Sec 112A used: {fmtMoney(waterfall.ltcg_exemption_consumed_paise)}
          </span>
        </div>
        <div class="table-wrap">
          <table>
            <thead>
              <tr>
                <th>Tier</th>
                <th>ISIN</th>
                <th>Acquired</th>
                <th class="num">Proceeds</th>
                <th class="num">Gain</th>
                <th class="num">Tax Drag</th>
              </tr>
            </thead>
            <tbody>
              {#each waterfall.steps as step, idx (`${idx}-${step.folio_no}-${step.isin}-${step.acquired_date}-${step.tier}`)}
                <tr>
                  <td>
                    <span
                      class="pill"
                      class:pill-stcg={step.tier === 'LEGACY_PHASE_OUT' || step.tier === 'STCG_URGENT'}
                      class:pill-ltcg={step.tier === 'LTCG_WITHIN_EXEMPTION'}
                      class:pill-harvest={step.tier === 'LOSS_HARVEST' || step.tier === 'LTCG_BEYOND_EXEMPTION'}
                    >
                      {step.tier}
                    </span>
                  </td>
                  <td class="mono">{step.isin}</td>
                  <td>{step.acquired_date}</td>
                  <td class="num">{fmtMoney(step.proceeds_paise)}</td>
                  <td
                    class="num"
                    class:val-pos={step.realized_gain_paise >= 0}
                    class:val-neg={step.realized_gain_paise < 0}
                  >
                    {fmtMoney(step.realized_gain_paise)}
                  </td>
                  <td
                    class="num"
                    class:val-neg={step.tax_drag_paise > 0}
                    class:val-pos={step.tax_drag_paise === 0}
                  >
                    {fmtMoney(step.tax_drag_paise)}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        {#if waterfall.deferral_reason}
          <p class="preview-summary">{waterfall.deferral_reason}</p>
        {/if}
      </div>
    {/if}
  </div>
{:else}
  <div class="card empty-state">
    <h3>Overview needs a valid bucket policy</h3>
    <p class="subtitle">
      Make sure your active buckets sum to 100.0% and are saved in Buckets &amp; Schemes, then
      come back here.
    </p>
    <div class="chips">
      <button type="button" class="btn-primary" onclick={() => onNavigate('buckets')}>
        Open Buckets &amp; Schemes
      </button>
      <button type="button" class="btn-secondary" onclick={onRefreshPlan}>Retry</button>
    </div>
  </div>
{/if}

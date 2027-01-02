<script lang="ts">
  import { ChevronRight } from '@lucide/svelte';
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
  const sliderMax = $derived(
    Math.max(200_000, Math.ceil((detectedSip.totalMonthlyPaise / 100) * 6 / 50_000) * 50_000)
  );
  const inflowChips = $derived([10000, 25000, 50000, 100000, 200000]);
  const verdictText = $derived(
    plan
      ? zenMode
        ? plan.verdict.replace(/₹\s?[\d,]+(?:\.\d+)?/g, '••••••')
        : plan.verdict
      : ''
  );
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

  <!-- 1. Hero Bento: Net Worth Pulse + 240px Interactive Donut -->
  <DashboardCharts
    rows={plan.rows}
    investedPaise={hasRealHoldings ? (fifoSummary?.total_invested_paise ?? 0) : 0}
    currentTotalPaise={hasRealHoldings ? (fifoSummary?.total_current_value_paise ?? 0) : 0}
    xirrBps={hasRealHoldings ? (fifoSummary?.xirr_bps ?? null) : null}
    sec112aRemainingPaise={hasRealHoldings ? (fifoSummary?.exemption_remaining_paise ?? null) : null}
    activeSipPaise={hasRealHoldings ? detectedSip.totalMonthlyPaise : 0}
    {currency}
    {zenMode}
  />

  <!-- 2. Playable Rebalance Sandbox -->
  <div class="card sandbox-card">
    <div
      class="verdict-banner"
      class:verdict-ok={plan.verdict.startsWith('Balanced')}
      class:verdict-action={!plan.verdict.startsWith('Balanced')}
    >
      {verdictText}
    </div>

    {#if hasRealHoldings && detectedSip.totalMonthlyPaise > 0}
      <div class="sip-strip">
        <div style="flex:1;min-width:220px;">
          <div>
            <span class="subtitle" style="margin:0;">
              Recurring SIP ({detectedSip.byScheme.length} scheme{detectedSip.byScheme.length === 1 ? '' : 's'}):
            </span>
            <strong class="val-cyan mono" style="margin-left:0.4rem;" data-sensitive="currency">
              {fmtMoney(detectedSip.totalMonthlyPaise)} / month
            </strong>
          </div>
          {#if detectedSip.recentLumpSumPaise > 0}
            <div class="subtitle" style="margin-top:0.15rem;">
              Other non-SIP inflows (last {detectedSip.monthsCount} active months, excluded):
              <span class="mono" data-sensitive="currency">{fmtMoney(detectedSip.recentLumpSumPaise)}</span>
            </div>
          {/if}
          {#if showSipBreakdown}
            <ul class="scheme-list" style="margin-top:0.45rem;">
              {#each detectedSip.byScheme as s (s.isin)}
                <li>
                  <span class="mono">{s.isin}</span>
                  <span class="scheme-name">{s.name} ({s.monthsHit}/{detectedSip.monthsCount} mo)</span>
                  <strong class="val-cyan num mono" data-sensitive="currency">{fmtMoney(s.monthlyPaise)}</strong>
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
            Use Detected SIP
          </button>
        </div>
      </div>
    {/if}

    <div class="inflow-controls">
      <div class="inflow-head">
        <label for="inflow-slider">Plan next fresh-cash investment</label>
        <div class="inflow-num-wrap">
          <span class="inflow-prefix">₹</span>
          <input
            id="inflow-number"
            type="number"
            min="0"
            step="1000"
            class="mono inflow-number"
            data-sensitive="currency"
            aria-label="Exact investment amount in INR"
            value={inflowInr}
            oninput={(e) => {
              const v = Number((e.currentTarget as HTMLInputElement).value);
              if (Number.isFinite(v) && v >= 0) onInflowChange(Math.round(v));
            }}
          />
        </div>
      </div>

      <input
        id="inflow-slider"
        type="range"
        min="0"
        max={sliderMax}
        step="1000"
        value={Math.min(inflowInr, sliderMax)}
        oninput={(e) => onInflowChange(Number((e.currentTarget as HTMLInputElement).value))}
      />

      <div class="chips">
        {#each inflowChips as amt}
          <button
            type="button"
            class="chip mono"
            class:chip-active={inflowInr === amt}
            data-sensitive="currency"
            onclick={() => onInflowChange(amt)}
          >
            {fmtMoney(amt * 100)}
          </button>
        {/each}
        {#if inflowInr > 0}
          <button type="button" class="chip" onclick={() => onInflowChange(0)}>Clear</button>
        {/if}
      </div>
    </div>

    <RebalanceWaterfall
      rows={plan.rows}
      buckets={policy?.buckets ?? []}
      openLots={hasRealHoldings ? (fifoSummary?.open_lots ?? []) : []}
      inflowPaise={plan.inflow_paise}
      unallocatedCashPaise={plan.unallocated_cash_paise}
      {currency}
      {zenMode}
    />

    {#if plan.trim_routes && plan.trim_routes.length > 0}
      <div class="trim-routes">
        <h4>Where Excess Trim Proceeds Should Go</h4>
        <p class="preview-summary">
          When selling overweight buckets above their ceiling, route proceeds in priority order
          (underweight deficits first, then liquid/arbitrage sink up to its cap):
        </p>
        <ul class="scheme-list">
          {#each plan.trim_routes as route, idx (`${idx}-${route.target_bucket_id}-${route.reason}`)}
            <li>
              <span class="pill pill-harvest">Move #{idx + 1}</span>
              <span class="scheme-name">
                Move into <strong>{route.target_bucket_name}</strong> — {route.reason}
              </span>
              <span class="val-pos num mono" data-sensitive="currency">
                <strong>{fmtMoney(route.amount_paise)}</strong>
              </span>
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
            Tax drag (incl. 4% cess, excl. surcharge):
            <strong
              class={waterfall.total_tax_drag_paise > 0 ? 'val-neg mono' : 'val-pos mono'}
              data-sensitive="currency"
            >
              {fmtMoney(waterfall.total_tax_drag_paise)}
            </strong>
            · Sec 112A used:
            <span class="mono" data-sensitive="currency">{fmtMoney(waterfall.ltcg_exemption_consumed_paise)}</span>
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
                  <td class="mono">{step.acquired_date}</td>
                  <td class="num mono" data-sensitive="currency">{fmtMoney(step.proceeds_paise)}</td>
                  <td
                    class="num mono"
                    class:val-pos={step.realized_gain_paise >= 0}
                    class:val-neg={step.realized_gain_paise < 0}
                    data-sensitive="currency"
                  >
                    {fmtMoney(step.realized_gain_paise)}
                  </td>
                  <td
                    class="num mono"
                    class:val-neg={step.tax_drag_paise > 0}
                    class:val-pos={step.tax_drag_paise === 0}
                    data-sensitive="currency"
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

    <details class="explain-details">
      <summary class="explain-summary">
        <span class="exp-chev" aria-hidden="true">
          <ChevronRight size={15} strokeWidth={2} />
        </span>
        <span>How v3.0 decides (Bands → Fresh Cash → FIFO Trim)</span>
        <span class="subtitle exp-rules">
          {policy?.triggers.cooldown_days ?? 30}d cooldown ·
          Min <span class="mono" data-sensitive="currency">{fmtMoney(policy?.triggers.min_trade_paise ?? 100000)}</span> ·
          Liquid cap {((policy?.triggers.liquid_hard_cap_bps ?? 1500) / 100).toFixed(0)}% ·
          Taxable trim {((policy?.triggers.taxable_trim_fraction_bps ?? 5000) / 100).toFixed(0)}%
        </span>
      </summary>

      <div class="explain-body">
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
                  Suggested buy: <strong class="val-pos mono" data-sensitive="currency">+{fmtMoney(row.suggested_buy_paise)}</strong> → moves to <strong>{fmtPct(row.after_inflow_bps)}</strong>.
                {:else if row.suggested_sell_paise > 0}
                  Still above ceiling after inflow — suggested trim: <strong class="val-neg mono" data-sensitive="currency">−{fmtMoney(row.suggested_sell_paise)}</strong>.
                {:else}
                  No trade needed right now.
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      </div>
    </details>
  </div>

  <!-- 3. Full-Width Fund Performance & Tonal Bucket Breakdown -->
  {#if hasRealHoldings && fifoSummary && fifoSummary.open_lots.length > 0}
    <FundPerformanceCharts
      lots={fifoSummary.open_lots}
      {policy}
      schemeNames={schemeNameByIsin}
      {zenMode}
    />
  {/if}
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

<style>
  .sandbox-card {
    border-radius: var(--radius-lg);
    padding: 1.35rem 1.5rem;
    gap: 1.15rem;
  }

  .inflow-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    flex-wrap: wrap;
    font-size: 0.92rem;
    font-weight: 500;
    color: var(--ink-primary);
  }

  .inflow-num-wrap {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    background: var(--bg-elevated);
    border: 1px solid var(--border-input);
    border-radius: var(--radius-sm);
    padding: 0.1rem 0.55rem;
  }

  .inflow-prefix {
    color: var(--ink-muted);
    font-size: 0.9rem;
  }

  .inflow-num-wrap .inflow-number {
    border: none;
    background: transparent;
    padding: 0.3rem 0.15rem 0.3rem 0;
    width: 122px;
    text-align: right;
    font-size: 0.95rem;
    font-weight: 600;
    outline: none;
    appearance: textfield;
    -moz-appearance: textfield;
  }

  .inflow-num-wrap .inflow-number::-webkit-outer-spin-button,
  .inflow-num-wrap .inflow-number::-webkit-inner-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  .chip-active {
    background: var(--state-action-soft) !important;
    border-color: color-mix(in oklch, var(--state-action) 42%, transparent) !important;
    color: var(--state-action) !important;
  }

  .explain-details {
    margin-top: 0.25rem;
    border-top: 1px solid var(--border-hair);
    padding-top: 0.85rem;
  }

  .explain-summary {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    cursor: pointer;
    list-style: none;
    font-size: 0.9rem;
    font-weight: 600;
    color: var(--ink-secondary);
    flex-wrap: wrap;
  }

  .explain-summary::-webkit-details-marker {
    display: none;
  }

  .exp-chev {
    display: grid;
    place-items: center;
    transition: transform var(--dur-micro) var(--ease-snappy);
    color: var(--ink-muted);
  }

  .explain-details[open] .exp-chev {
    transform: rotate(90deg);
  }

  .exp-rules {
    margin: 0 0 0 auto !important;
    font-weight: 400;
  }

  .explain-body {
    margin-top: 0.85rem;
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
  }
</style>

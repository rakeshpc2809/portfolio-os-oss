<script lang="ts">
  import { ChevronDown, ChevronRight } from '@lucide/svelte';
  import { fmtUnits, type GroupedTaxLot } from '../../state/portfolio-helpers';
  import { fmtMoney as formatCachedMoney } from '../../formatters';
  import type { FifoTaxSummary } from '../../desktop-api';

  interface Props {
    fifoSummary: FifoTaxSummary;
    groupedTaxLots: GroupedTaxLot[];
    currency: string;
    zenMode: boolean;
  }

  let { fifoSummary, groupedTaxLots, currency, zenMode }: Props = $props();

  let expandedGroups = $state<Record<string, boolean>>({});
  const fmtMoney = (paise: number) => formatCachedMoney(paise, currency, zenMode);
  const fmtQty = (micros: number) => fmtUnits(micros, zenMode);

  const exemptionLimit = $derived(Math.max(1, fifoSummary.exemption_limit_paise));
  const usedPct = $derived(
    Math.min(100, Math.max(0, (fifoSummary.exemption_used_paise / exemptionLimit) * 100))
  );
  const harvestableOpenLtcgPaise = $derived(
    fifoSummary.open_lots
      .filter((l) => l.is_ltcg && l.harvest_eligible && (l.unrealized_gain_paise ?? 0) > 0)
      .reduce((acc, l) => acc + (l.unrealized_gain_paise ?? 0), 0)
  );
  const harvestPct = $derived(
    Math.min(
      100 - usedPct,
      Math.max(0, (harvestableOpenLtcgPaise / exemptionLimit) * 100)
    )
  );
  const stclCarry = $derived(fifoSummary.unabsorbed_stcl_paise ?? 0);
  const ltclCarry = $derived(fifoSummary.unabsorbed_ltcl_paise ?? 0);

  function toggleGroup(key: string) {
    expandedGroups = { ...expandedGroups, [key]: !expandedGroups[key] };
  }
</script>

<div class="kpi-grid">
  <div class="kpi-card kpi-emerald">
    <span class="subtitle">Realized LTCG (FY)</span>
    <strong
      class:val-pos={fifoSummary.realized_ltcg_paise > 0}
      class:val-neg={fifoSummary.realized_ltcg_paise < 0}
    >
      {fmtMoney(fifoSummary.realized_ltcg_paise)}
    </strong>
  </div>
  <div class="kpi-card kpi-amber">
    <span class="subtitle">Realized STCG (FY)</span>
    <strong
      class:val-pos={fifoSummary.realized_stcg_paise > 0}
      class:val-neg={fifoSummary.realized_stcg_paise < 0}
    >
      {fmtMoney(fifoSummary.realized_stcg_paise)}
    </strong>
  </div>
  <div class="kpi-card kpi-cyan">
    <span class="subtitle">Sec 112A Remaining</span>
    <strong class="val-cyan">{fmtMoney(fifoSummary.exemption_remaining_paise)}</strong>
  </div>
  <div class="kpi-card kpi-violet">
    <span class="subtitle">Dividends (FY)</span>
    <strong>{fmtMoney(fifoSummary.realized_dividend_paise)}</strong>
  </div>
</div>

<div class="card exemption-gauge-card">
  <div class="gauge-head">
    <strong>Section 112A Exemption Gauge</strong>
    <span class="subtitle tnum" data-sensitive="currency">
      {fmtMoney(fifoSummary.exemption_used_paise)} used · {fmtMoney(fifoSummary.exemption_remaining_paise)} remaining
    </span>
  </div>
  <div class="gauge-track" role="img" aria-label="Section 112A exemption usage gauge">
    <div class="gauge-used" style="width: {usedPct}%"></div>
    <div class="gauge-harvest" style="width: {harvestPct}%"></div>
  </div>
  <div class="gauge-legend">
    <span><i class="g-dot g-used"></i> Used ({usedPct.toFixed(0)}%)</span>
    <span><i class="g-dot g-harvest"></i> Harvestable Open LTCG (<span data-sensitive="currency">{fmtMoney(harvestableOpenLtcgPaise)}</span>)</span>
    <span><i class="g-dot g-rem"></i> Unused Headroom</span>
    {#if stclCarry > 0}
      <span class="pill pill-stcg tnum">STCL carry-forward: {fmtMoney(stclCarry)}</span>
    {/if}
    {#if ltclCarry > 0}
      <span class="pill pill-ltcg tnum">LTCL carry-forward: {fmtMoney(ltclCarry)}</span>
    {/if}
  </div>
</div>

<div class="card">
  <div class="card-head-row">
    <h3>Grouped Tax Lots ({groupedTaxLots.length} schemes · {fifoSummary.open_lots.length} lots)</h3>
    <span class="subtitle">Click any scheme row to expand individual FIFO lots</span>
  </div>
  {#if groupedTaxLots.length === 0}
    <p class="subtitle">No open tax lots yet. Import your CAS PDF or CSV in the Import tab.</p>
  {:else}
    <div class="group-list">
      {#each groupedTaxLots as group (group.key)}
        {@const isOpen = Boolean(expandedGroups[group.key])}
        <div class="lot-group">
          <button
            type="button"
            class="lot-group-head"
            aria-expanded={isOpen}
            onclick={() => toggleGroup(group.key)}
          >
            <div class="lg-title">
              <span class="lg-chev" aria-hidden="true">
                {#if isOpen}
                  <ChevronDown size={15} strokeWidth={1.75} />
                {:else}
                  <ChevronRight size={15} strokeWidth={1.75} />
                {/if}
              </span>
              <div>
                <strong>{group.scheme_name}</strong>
                <div class="lg-meta">
                  <span class="mono">{group.isin}</span>
                  {#if group.folio_no}
                    <span data-sensitive="pii" aria-label={zenMode ? 'Folio hidden in Zen Blur' : undefined}>
                      · Folio {zenMode ? '••••••' : group.folio_no}
                    </span>
                  {/if}
                  <span>· {group.lots.length} lot{group.lots.length === 1 ? '' : 's'}</span>
                </div>
              </div>
            </div>
            <div class="lg-pills">
              {#if group.ltcg_count > 0}
                <span class="pill pill-ltcg">{group.ltcg_count} LTCG</span>
              {/if}
              {#if group.stcg_count > 0}
                <span class="pill pill-stcg">{group.stcg_count} STCG</span>
              {/if}
              {#if group.harvest_count > 0}
                <span class="pill pill-harvest">{group.harvest_count} Harvest</span>
              {/if}
            </div>
            <div class="lg-nums">
              <span class="lg-val">
                {group.current_value_paise !== null
                  ? fmtMoney(group.current_value_paise)
                  : fmtMoney(group.cost_basis_paise)}
              </span>
              {#if group.unrealized_gain_paise !== null}
                <span
                  class="lg-gain"
                  class:val-pos={group.unrealized_gain_paise >= 0}
                  class:val-neg={group.unrealized_gain_paise < 0}
                >
                  {group.unrealized_gain_paise >= 0 ? '+' : ''}{fmtMoney(group.unrealized_gain_paise)}
                </span>
              {:else}
                <span class="subtitle">No NAV</span>
              {/if}
            </div>
          </button>

          {#if isOpen}
            <div class="table-wrap lot-group-body">
              <table>
                <thead>
                  <tr>
                    <th>Acquired</th>
                    <th>Days</th>
                    <th class="num">Units</th>
                    <th class="num">Cost Basis</th>
                    <th class="num">Current Value</th>
                    <th class="num">Gain</th>
                    <th>Class</th>
                  </tr>
                </thead>
                <tbody>
                  {#each group.lots as lot, idx (`${idx}-${lot.acquired_date}-${lot.units_micros}-${lot.cost_basis_paise}`)}
                    <tr>
                      <td class="mono">{lot.acquired_date}</td>
                      <td class="num mono">{lot.holding_days}d</td>
                      <td class="num mono" data-sensitive="currency">{fmtQty(lot.units_micros)}</td>
                      <td class="num mono" data-sensitive="currency">{fmtMoney(lot.cost_basis_paise)}</td>
                      <td class="num mono" data-sensitive="currency">
                        {lot.current_value_paise !== null ? fmtMoney(lot.current_value_paise) : 'No NAV'}
                      </td>
                      <td
                        class="num mono"
                        data-sensitive="currency"
                        class:val-pos={lot.unrealized_gain_paise !== null && lot.unrealized_gain_paise >= 0}
                        class:val-neg={lot.unrealized_gain_paise !== null && lot.unrealized_gain_paise < 0}
                      >
                        {lot.unrealized_gain_paise !== null
                          ? `${lot.unrealized_gain_paise >= 0 ? '+' : ''}${fmtMoney(lot.unrealized_gain_paise)}`
                          : '—'}
                      </td>
                      <td>
                        <span class="pill" class:pill-ltcg={lot.is_ltcg} class:pill-stcg={!lot.is_ltcg}>
                          {lot.is_ltcg ? 'LTCG' : 'STCG'}
                        </span>
                        {#if !lot.is_ltcg && lot.holding_days >= 275 && lot.holding_days < 366}
                          <span class="pill pill-harvest mono">{Math.max(1, 366 - lot.holding_days)}d → LTCG</span>
                        {/if}
                        {#if lot.harvest_eligible}
                          <span class="pill pill-harvest">Harvest</span>
                        {/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .exemption-gauge-card {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
  }
  .gauge-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .gauge-track {
    display: flex;
    height: 10px;
    border-radius: var(--radius-pill);
    background: color-mix(in oklch, var(--ink-primary) 8%, transparent);
    overflow: hidden;
  }
  .gauge-used {
    background: var(--state-ok);
    transition: width 260ms var(--ease-snappy);
  }
  .gauge-harvest {
    background: repeating-linear-gradient(
      -45deg,
      var(--state-action),
      var(--state-action) 4px,
      color-mix(in oklch, var(--state-action) 45%, transparent) 4px,
      color-mix(in oklch, var(--state-action) 45%, transparent) 8px
    );
    transition: width 260ms var(--ease-snappy);
  }
  .gauge-legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.8rem;
    font-size: 0.76rem;
    color: var(--ink-secondary);
  }
  .g-dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 2px;
    margin-right: 0.25rem;
  }
  .g-used { background: var(--state-ok); }
  .g-harvest { background: var(--state-action); }
  .g-rem { background: color-mix(in oklch, var(--ink-primary) 16%, transparent); }
  .lg-chev {
    display: inline-flex;
    align-items: center;
    color: var(--ink-muted);
  }
</style>

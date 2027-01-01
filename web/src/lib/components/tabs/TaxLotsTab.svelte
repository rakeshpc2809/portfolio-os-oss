<script lang="ts">
  import { fmtCurrency, fmtUnits, type GroupedTaxLot } from '../../state/portfolio-helpers';
  import type { FifoTaxSummary } from '../../desktop-api';

  interface Props {
    fifoSummary: FifoTaxSummary;
    groupedTaxLots: GroupedTaxLot[];
    currency: string;
    zenMode: boolean;
  }

  let { fifoSummary, groupedTaxLots, currency, zenMode }: Props = $props();

  let expandedGroups = $state<Record<string, boolean>>({});
  const fmtMoney = (paise: number) => fmtCurrency(paise, currency, zenMode);
  const fmtQty = (micros: number) => fmtUnits(micros, zenMode);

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
              <span class="lg-chev" aria-hidden="true">{isOpen ? '▼' : '▶'}</span>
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
                      <td>{lot.acquired_date}</td>
                      <td class="num">{lot.holding_days}d</td>
                      <td class="num">{fmtQty(lot.units_micros)}</td>
                      <td class="num">{fmtMoney(lot.cost_basis_paise)}</td>
                      <td class="num">
                        {lot.current_value_paise !== null ? fmtMoney(lot.current_value_paise) : 'No NAV'}
                      </td>
                      <td
                        class="num"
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

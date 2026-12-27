<script lang="ts">
  import type { OpenTaxLot, PolicyConfig } from '../desktop-api';

  interface Props {
    lots: OpenTaxLot[];
    policy: PolicyConfig | null;
    schemeNames: Map<string, string>;
    zenMode?: boolean;
  }

  interface FundPerfRow {
    isin: string;
    name: string;
    bucketId: string;
    bucketName: string;
    bucketColor: string;
    investedPaise: number;
    currentPaise: number;
    gainPaise: number;
    gainPct: number | null;
    portfolioPct: number;
    hasNav: boolean;
  }

  const FALLBACK_COLORS = ['#7dcfff', '#9d7cd8', '#e0af68', '#73dac6', '#f7768e', '#7aa2f7'];

  let { lots = [], policy = null, schemeNames, zenMode = false }: Props = $props();

  const fundRows = $derived.by<FundPerfRow[]>(() => {
    const bucketByIsin = new Map<string, { id: string; name: string; color: string }>();
    for (const [idx, b] of (policy?.buckets ?? []).entries()) {
      const color = b.color || FALLBACK_COLORS[idx % FALLBACK_COLORS.length];
      for (const s of b.schemes) {
        bucketByIsin.set(s.isin, { id: b.id, name: b.name, color });
      }
    }

    const agg = new Map<
      string,
      { invested: number; current: number; hasNav: boolean; hasGain: boolean; gain: number }
    >();
    let grandTotal = 0;

    for (const lot of lots) {
      const cur = lot.current_value_paise ?? lot.cost_basis_paise;
      grandTotal += cur;
      let a = agg.get(lot.isin);
      if (!a) {
        a = { invested: 0, current: 0, hasNav: false, hasGain: false, gain: 0 };
        agg.set(lot.isin, a);
      }
      a.invested += lot.cost_basis_paise;
      a.current += cur;
      if (lot.current_value_paise !== null) {
        a.hasNav = true;
        a.hasGain = true;
        a.gain += lot.current_value_paise - lot.cost_basis_paise;
      }
    }

    const rows: FundPerfRow[] = [];
    for (const [isin, a] of agg.entries()) {
      const b = bucketByIsin.get(isin) ?? {
        id: 'unmapped',
        name: 'Unmapped',
        color: '#e0af68'
      };
      const gainPaise = a.hasGain ? a.gain : 0;
      const gainPct = a.hasGain && a.invested > 0 ? (gainPaise / a.invested) * 100 : null;
      rows.push({
        isin,
        name: schemeNames.get(isin) ?? isin,
        bucketId: b.id,
        bucketName: b.name,
        bucketColor: b.color,
        investedPaise: a.invested,
        currentPaise: a.current,
        gainPaise,
        gainPct,
        portfolioPct: grandTotal > 0 ? (a.current / grandTotal) * 100 : 0,
        hasNav: a.hasNav
      });
    }

    return rows;
  });

  // Sorted best-to-worst return % for Leaders vs Laggards chart.
  const rankedByReturn = $derived(
    [...fundRows].sort((a, b) => (b.gainPct ?? -9999) - (a.gainPct ?? -9999))
  );

  const maxAbsPct = $derived(
    Math.max(
      ...rankedByReturn.map((r) => Math.abs(r.gainPct ?? 0)),
      5 // Minimum scale 5% so small gains don't look artificially huge
    )
  );

  // Grouped by bucket for intra-bucket allocation breakdown.
  const bucketGroups = $derived.by(() => {
    const map = new Map<
      string,
      { id: string; name: string; color: string; totalPaise: number; totalPct: number; funds: FundPerfRow[] }
    >();
    for (const row of fundRows) {
      let g = map.get(row.bucketId);
      if (!g) {
        g = {
          id: row.bucketId,
          name: row.bucketName,
          color: row.bucketColor,
          totalPaise: 0,
          totalPct: 0,
          funds: []
        };
        map.set(row.bucketId, g);
      }
      g.totalPaise += row.currentPaise;
      g.totalPct += row.portfolioPct;
      g.funds.push(row);
    }
    const groups = Array.from(map.values());
    for (const g of groups) {
      g.funds.sort((a, b) => b.currentPaise - a.currentPaise);
    }
    return groups.sort((a, b) => b.totalPaise - a.totalPaise);
  });

  function fmtMoney(paise: number): string {
    if (zenMode) return '₹ ••••••';
    return new Intl.NumberFormat('en-IN', {
      style: 'currency',
      currency: policy?.base_currency || 'INR',
      maximumFractionDigits: 0
    }).format(paise / 100);
  }

  function shortName(name: string): string {
    return name.length > 34 ? name.slice(0, 32) + '…' : name;
  }
</script>

{#if fundRows.length > 0}
  <div class="fund-viz-grid" aria-label="Fund performance and allocation breakdown">
    <!-- 1. Leaders vs Laggards Diverging Bar Chart -->
    <div class="viz-card">
      <div class="viz-head">
        <div>
          <h4>Fund Performance (Leaders vs. Laggards)</h4>
          <p class="viz-sub">Unrealized return % per fund from open FIFO cost basis</p>
        </div>
      </div>

      <div class="div-bars">
        {#each rankedByReturn as row (row.isin)}
          {@const pct = row.gainPct ?? 0}
          {@const widthPct = Math.min(100, (Math.abs(pct) / maxAbsPct) * 100)}
          <div class="div-row">
            <div class="div-info">
              <span class="div-name" title={row.name}>{shortName(row.name)}</span>
              <span class="bucket-tag" style="border-color: {row.bucketColor}; color: {row.bucketColor};">
                {row.bucketName}
              </span>
            </div>

            <div class="div-track">
              <div class="div-half div-neg-side">
                {#if row.hasNav && pct < 0}
                  <div class="div-bar bar-neg" style="width: {widthPct}%"></div>
                {/if}
              </div>
              <div class="div-zero"></div>
              <div class="div-half div-pos-side">
                {#if row.hasNav && pct >= 0}
                  <div class="div-bar bar-pos" style="width: {widthPct}%"></div>
                {/if}
              </div>
            </div>

            <div class="div-val">
              {#if row.gainPct !== null}
                <strong class:val-pos={pct >= 0} class:val-neg={pct < 0}>
                  {pct >= 0 ? '+' : ''}{pct.toFixed(2)}%
                </strong>
                <span class="div-amt" class:val-pos={row.gainPaise >= 0} class:val-neg={row.gainPaise < 0}>
                  {row.gainPaise >= 0 ? '+' : ''}{fmtMoney(row.gainPaise)}
                </span>
              {:else}
                <span class="viz-sub">No NAV</span>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </div>

    <!-- 2. Bucket -> Individual Fund Breakdown -->
    <div class="viz-card">
      <div class="viz-head">
        <div>
          <h4>Bucket &amp; Individual Fund Breakdown</h4>
          <p class="viz-sub">Share of portfolio inside each bucket</p>
        </div>
      </div>

      <div class="bucket-bars">
        {#each bucketGroups as group (group.id)}
          <div class="bg-card" style="border-left: 3px solid {group.color};">
            <div class="bg-head">
              <strong>{group.name}</strong>
              <span class="bg-total">
                {group.totalPct.toFixed(1)}% · {fmtMoney(group.totalPaise)}
              </span>
            </div>

            <div class="seg-track" role="img" aria-label="{group.name} fund split">
              {#each group.funds as f, fi (f.isin)}
                {@const share = group.totalPaise > 0 ? (f.currentPaise / group.totalPaise) * 100 : 0}
                <div
                  class="seg-fill"
                  style="width: {share}%; background: {FALLBACK_COLORS[fi % FALLBACK_COLORS.length]};"
                  title="{f.name}: {share.toFixed(1)}% of bucket ({f.portfolioPct.toFixed(1)}% of portfolio)"
                ></div>
              {/each}
            </div>

            <ul class="bg-list">
              {#each group.funds as f, fi (f.isin)}
                {@const bucketShare = group.totalPaise > 0 ? (f.currentPaise / group.totalPaise) * 100 : 0}
                <li>
                  <span class="swatch" style="background: {FALLBACK_COLORS[fi % FALLBACK_COLORS.length]};"></span>
                  <span class="bg-fname" title={f.name}>{shortName(f.name)}</span>
                  <span class="bg-fnum">{f.portfolioPct.toFixed(1)}% port.</span>
                  <span class="bg-fnum muted">({bucketShare.toFixed(0)}% bkt)</span>
                  {#if f.gainPct !== null}
                    <span class="bg-fnum" class:val-pos={f.gainPct >= 0} class:val-neg={f.gainPct < 0}>
                      {f.gainPct >= 0 ? '+' : ''}{f.gainPct.toFixed(1)}%
                    </span>
                  {/if}
                </li>
              {/each}
            </ul>
          </div>
        {/each}
      </div>
    </div>
  </div>
{/if}

<style>
  .fund-viz-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(340px, 1fr));
    gap: 1rem;
  }
  .viz-card {
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 0.75rem;
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .viz-head h4 {
    margin: 0;
    font-size: 0.96rem;
  }
  .viz-sub {
    margin: 0.15rem 0 0;
    font-size: 0.76rem;
    opacity: 0.72;
  }
  .div-bars {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
  }
  .div-row {
    display: grid;
    grid-template-columns: minmax(130px, 1.4fr) 1fr auto;
    gap: 0.65rem;
    align-items: center;
    padding: 0.35rem 0.45rem;
    border-radius: 0.45rem;
    background: rgba(255, 255, 255, 0.03);
  }
  .div-info {
    display: flex;
    flex-direction: column;
    gap: 0.18rem;
    min-width: 0;
  }
  .div-name {
    font-size: 0.8rem;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bucket-tag {
    width: fit-content;
    font-size: 0.64rem;
    padding: 0.04rem 0.38rem;
    border-radius: 999px;
    border: 1px solid;
    opacity: 0.9;
  }
  .div-track {
    display: flex;
    align-items: center;
    height: 0.7rem;
    background: rgba(255, 255, 255, 0.05);
    border-radius: 999px;
    overflow: hidden;
  }
  .div-half {
    flex: 1;
    height: 100%;
    display: flex;
  }
  .div-neg-side {
    justify-content: flex-end;
  }
  .div-pos-side {
    justify-content: flex-start;
  }
  .div-zero {
    width: 1px;
    height: 100%;
    background: rgba(255, 255, 255, 0.35);
    flex-shrink: 0;
  }
  .div-bar {
    height: 100%;
  }
  .bar-pos {
    background: #73dac6;
    border-radius: 0 999px 999px 0;
  }
  .bar-neg {
    background: #f7768e;
    border-radius: 999px 0 0 999px;
  }
  .div-val {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    font-variant-numeric: tabular-nums;
    font-size: 0.78rem;
    min-width: 72px;
  }
  .div-amt {
    font-size: 0.7rem;
    opacity: 0.85;
  }
  .val-pos {
    color: #73dac6;
  }
  .val-neg {
    color: #f7768e;
  }
  .bucket-bars {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }
  .bg-card {
    padding: 0.65rem 0.75rem;
    border-radius: 0.55rem;
    background: rgba(255, 255, 255, 0.03);
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }
  .bg-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.84rem;
  }
  .bg-total {
    font-size: 0.78rem;
    font-variant-numeric: tabular-nums;
    opacity: 0.88;
  }
  .seg-track {
    height: 0.6rem;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    overflow: hidden;
    display: flex;
    gap: 1px;
  }
  .seg-fill {
    height: 100%;
  }
  .bg-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.28rem;
    font-size: 0.76rem;
  }
  .bg-list li {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .swatch {
    width: 7px;
    height: 7px;
    border-radius: 999px;
    flex-shrink: 0;
  }
  .bg-fname {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bg-fnum {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .muted {
    opacity: 0.65;
  }
  @media (max-width: 640px) {
    .div-row {
      grid-template-columns: 1fr auto;
    }
    .div-track {
      grid-column: 1 / -1;
      order: 3;
    }
  }
</style>

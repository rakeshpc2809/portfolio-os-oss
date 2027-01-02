<script lang="ts">
  import type { OpenTaxLot, PolicyConfig } from '../desktop-api';
  import { fmtMoney as formatCachedMoney } from '../formatters';

  interface Props {
    lots: OpenTaxLot[];
    policy: PolicyConfig | null;
    schemeNames: Map<string, string>;
    zenMode?: boolean;
  }

  type SortKey = 'pct' | 'gain' | 'value';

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

  const FALLBACK_COLORS = [
    'var(--bucket-core)',
    'var(--bucket-satellite)',
    'var(--bucket-gold)',
    'var(--bucket-liquid)',
    'var(--bucket-legacy)',
    'var(--state-action)'
  ];

  let { lots = [], policy = null, schemeNames, zenMode = false }: Props = $props();
  let sortBy = $state<SortKey>('pct');

  const fmtMoney = (paise: number) =>
    formatCachedMoney(paise, policy?.base_currency || 'INR', zenMode);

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
        color: 'var(--state-warn)'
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

  const pricedRows = $derived(fundRows.filter((r) => r.hasNav));
  const missingNavRows = $derived(fundRows.filter((r) => !r.hasNav));

  const rankedRows = $derived.by(() => {
    const list = [...pricedRows];
    if (sortBy === 'gain') list.sort((a, b) => b.gainPaise - a.gainPaise);
    else if (sortBy === 'value') list.sort((a, b) => b.currentPaise - a.currentPaise);
    else list.sort((a, b) => (b.gainPct ?? 0) - (a.gainPct ?? 0));
    return list;
  });

  const maxBarScale = $derived.by(() => {
    if (sortBy === 'gain') return Math.max(...rankedRows.map((r) => Math.abs(r.gainPaise)), 1);
    if (sortBy === 'value') return Math.max(...rankedRows.map((r) => r.currentPaise), 1);
    return Math.max(...rankedRows.map((r) => Math.abs(r.gainPct ?? 0)), 5);
  });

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
</script>

{#if fundRows.length > 0}
  <section class="fund-viz-grid" aria-label="Fund performance and allocation breakdown">
    <!-- 1. Leaders vs Laggards Diverging Bar Chart -->
    <div class="viz-card">
      <div class="viz-head">
        <div>
          <h4>Fund Performance</h4>
          <p class="viz-sub">Open FIFO lots · ranked by unrealized performance</p>
        </div>
        <div class="sort-tabs" role="group" aria-label="Sort funds by">
          <button type="button" class:active={sortBy === 'pct'} onclick={() => (sortBy = 'pct')}>Return %</button>
          <button type="button" class:active={sortBy === 'gain'} onclick={() => (sortBy = 'gain')}>Gain ₹</button>
          <button type="button" class:active={sortBy === 'value'} onclick={() => (sortBy = 'value')}>Value ₹</button>
        </div>
      </div>

      <div class="div-bars">
        {#each rankedRows as row (row.isin)}
          {@const pct = row.gainPct ?? 0}
          {@const metric = sortBy === 'gain' ? row.gainPaise : sortBy === 'value' ? row.currentPaise : pct}
          {@const widthPct = Math.min(100, (Math.abs(metric) / maxBarScale) * 100)}
          {@const isPos = sortBy === 'value' ? true : metric >= 0}
          <div class="div-row">
            <div class="div-info">
              <span class="div-name" title="{row.name} ({row.isin})">{row.name}</span>
              <span class="div-meta">
                <i class="b-dot" style="background: {row.bucketColor}"></i>
                <span>{row.bucketName}</span>
                <span class="mono">{row.isin}</span>
              </span>
            </div>

            <div class="div-track" class:value-mode={sortBy === 'value'}>
              {#if sortBy === 'value'}
                <div class="div-fill fill-val" style="width: {widthPct}%"></div>
              {:else}
                <div class="div-half div-neg">
                  {#if !isPos}
                    <div class="div-fill fill-neg" style="width: {widthPct}%"></div>
                  {/if}
                </div>
                <div class="div-zero"></div>
                <div class="div-half div-pos">
                  {#if isPos}
                    <div class="div-fill fill-pos" style="width: {widthPct}%"></div>
                  {/if}
                </div>
              {/if}
            </div>

            <div class="div-nums mono">
              <strong
                class:pos={sortBy !== 'value' && isPos}
                class:neg={sortBy !== 'value' && !isPos}
                data-sensitive={sortBy === 'pct' ? undefined : 'currency'}
              >
                {#if sortBy === 'pct'}
                  {pct >= 0 ? '+' : ''}{pct.toFixed(1)}%
                {:else if sortBy === 'gain'}
                  {row.gainPaise >= 0 ? '+' : ''}{fmtMoney(row.gainPaise)}
                {:else}
                  {fmtMoney(row.currentPaise)}
                {/if}
              </strong>
              <span class="div-subval" data-sensitive="currency">
                {sortBy === 'pct' ? fmtMoney(row.gainPaise) : `${pct >= 0 ? '+' : ''}${pct.toFixed(1)}%`}
              </span>
            </div>
          </div>
        {/each}
      </div>

      {#if missingNavRows.length > 0}
        <div class="missing-nav-footer">
          <strong>Missing live NAV ({missingNavRows.length}):</strong>
          <span>{missingNavRows.map((r) => r.name).join(', ')} — excluded from return ranking.</span>
        </div>
      {/if}
    </div>

    <!-- 2. Tonal Intra-Bucket Breakdown -->
    <div class="viz-card">
      <div class="viz-head">
        <div>
          <h4>Bucket Weight Breakdown</h4>
          <p class="viz-sub">Intra-bucket fund concentration (tonal OKLCH shades)</p>
        </div>
      </div>

      <div class="bg-list">
        {#each bucketGroups as group (group.id)}
          <div class="bg-card" style="--bucket-color: {group.color}">
            <div class="bg-head">
              <span class="bg-title">
                <i class="b-dot" style="background: var(--bucket-color)"></i>
                <strong>{group.name}</strong>
              </span>
              <span class="bg-totals mono">
                <strong data-sensitive="currency">{fmtMoney(group.totalPaise)}</strong>
                <span class="bg-pct">{group.totalPct.toFixed(1)}%</span>
              </span>
            </div>

            <div class="seg-track" role="img" aria-label={`${group.name} fund weights`}>
              {#each group.funds as fund, i (fund.isin)}
                {@const share = group.totalPaise > 0 ? (fund.currentPaise / group.totalPaise) * 100 : 0}
                <div
                  class="seg-fill"
                  data-shade={i % 4}
                  style="width: {share}%"
                  title="{fund.name}: {share.toFixed(1)}% of bucket"
                ></div>
              {/each}
            </div>

            <ul class="bg-funds">
              {#each group.funds as fund, i (fund.isin)}
                {@const share = group.totalPaise > 0 ? (fund.currentPaise / group.totalPaise) * 100 : 0}
                <li>
                  <i class="swatch" data-shade={i % 4}></i>
                  <span class="bf-name" title={fund.name}>{fund.name}</span>
                  <span class="bf-share mono">{share.toFixed(0)}%</span>
                  <span class="bf-val mono" data-sensitive="currency">{fmtMoney(fund.currentPaise)}</span>
                </li>
              {/each}
            </ul>
          </div>
        {/each}
      </div>
    </div>
  </section>
{/if}

<style>
  .fund-viz-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(460px, 1fr));
    gap: 1.25rem;
  }

  .viz-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-hair);
    border-radius: var(--radius-lg);
    padding: 1.25rem 1.35rem;
    box-shadow: var(--edge-highlight);
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-width: 0;
  }

  .viz-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 0.75rem;
    flex-wrap: wrap;
  }

  .viz-head h4 {
    margin: 0;
    font-size: 1.02rem;
    color: var(--ink-primary);
  }

  .viz-sub {
    margin: 0.15rem 0 0;
    font-size: 0.8rem;
    color: var(--ink-muted);
  }

  .sort-tabs {
    display: inline-flex;
    background: var(--bg-canvas);
    border: 1px solid var(--border-hair);
    border-radius: var(--radius-sm);
    padding: 0.18rem;
    gap: 0.15rem;
  }

  .sort-tabs button {
    border: none;
    background: transparent;
    color: var(--ink-muted);
    font-size: 0.78rem;
    font-weight: 500;
    padding: 0.28rem 0.58rem;
    border-radius: var(--radius-xs);
  }

  .sort-tabs button.active {
    background: var(--bg-elevated);
    color: var(--ink-primary);
    font-weight: 600;
  }

  .div-bars {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .div-row {
    display: grid;
    grid-template-columns: minmax(150px, 1.35fr) minmax(120px, 1fr) minmax(92px, auto);
    gap: 0.8rem;
    align-items: center;
  }

  .div-info {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
  }

  .div-name {
    font-size: 0.88rem;
    font-weight: 500;
    color: var(--ink-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .div-meta {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.75rem;
    color: var(--ink-muted);
    overflow: hidden;
    white-space: nowrap;
  }

  .b-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .div-track {
    display: flex;
    align-items: center;
    height: 0.62rem;
    background: color-mix(in oklch, var(--ink-primary) 6%, transparent);
    border-radius: var(--radius-pill);
    overflow: hidden;
  }

  .div-half {
    flex: 1;
    height: 100%;
    display: flex;
  }

  .div-neg {
    justify-content: flex-end;
  }

  .div-pos {
    justify-content: flex-start;
  }

  .div-zero {
    width: 1px;
    height: 100%;
    background: var(--border-strong);
    flex-shrink: 0;
  }

  .div-fill {
    height: 100%;
    transition: width var(--dur-short) var(--ease-snappy);
  }

  .fill-pos {
    background: var(--state-ok);
    border-radius: 0 var(--radius-pill) var(--radius-pill) 0;
  }

  .fill-neg {
    background: var(--state-danger);
    border-radius: var(--radius-pill) 0 0 var(--radius-pill);
  }

  .fill-val {
    background: var(--bucket-core);
    border-radius: var(--radius-pill);
  }

  .div-nums {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    font-size: 0.86rem;
    white-space: nowrap;
  }

  .div-subval {
    font-size: 0.75rem;
    color: var(--ink-muted);
  }

  .pos {
    color: var(--state-ok);
  }

  .neg {
    color: var(--state-danger);
  }

  .missing-nav-footer {
    margin-top: auto;
    padding: 0.6rem 0.75rem;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-hair);
    font-size: 0.8rem;
    color: var(--ink-muted);
  }

  .missing-nav-footer strong {
    color: var(--state-warn);
    margin-right: 0.3rem;
  }

  .bg-list {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
  }

  .bg-card {
    background: var(--bg-canvas);
    border: 1px solid var(--border-hair);
    border-radius: var(--radius-md);
    padding: 0.85rem 0.95rem;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }

  .bg-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.6rem;
  }

  .bg-title {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    font-size: 0.92rem;
    color: var(--ink-primary);
  }

  .bg-totals {
    display: flex;
    align-items: baseline;
    gap: 0.45rem;
    font-size: 0.88rem;
    color: var(--ink-primary);
  }

  .bg-pct {
    font-size: 0.78rem;
    color: var(--ink-muted);
  }

  .seg-track {
    display: flex;
    height: 0.58rem;
    border-radius: var(--radius-pill);
    overflow: hidden;
    background: color-mix(in oklch, var(--ink-primary) 7%, transparent);
    gap: 1px;
  }

  .seg-fill[data-shade='0'], .swatch[data-shade='0'] { background: var(--bucket-color); }
  .seg-fill[data-shade='1'], .swatch[data-shade='1'] { background: oklch(from var(--bucket-color) calc(l - 0.10) calc(c * 0.88) h); }
  .seg-fill[data-shade='2'], .swatch[data-shade='2'] { background: oklch(from var(--bucket-color) calc(l - 0.19) calc(c * 0.76) h); }
  .seg-fill[data-shade='3'], .swatch[data-shade='3'] { background: oklch(from var(--bucket-color) calc(l + 0.08) calc(c * 0.65) h); }

  .bg-funds {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .bg-funds li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.82rem;
    color: var(--ink-secondary);
  }

  .swatch {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    flex-shrink: 0;
  }

  .bf-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bf-share {
    color: var(--ink-muted);
    font-size: 0.78rem;
  }

  .bf-val {
    color: var(--ink-primary);
    font-weight: 500;
    white-space: nowrap;
  }

  @media (max-width: 640px) {
    .fund-viz-grid {
      grid-template-columns: 1fr;
    }
    .div-row {
      grid-template-columns: 1fr;
      gap: 0.35rem;
    }
    .div-nums {
      flex-direction: row;
      justify-content: space-between;
      align-items: center;
    }
  }
</style>

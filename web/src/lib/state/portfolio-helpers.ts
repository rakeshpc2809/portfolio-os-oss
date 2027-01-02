/**
 * Pure TypeScript helpers for Portfolio OS workspace calculations and formatting.
 * Zero Svelte or DOM imports so every helper can be unit-tested directly in Vitest.
 */

import type {
  BucketConfig,
  BucketValuation,
  OpenTaxLot,
  ParsedCasText,
  PolicyConfig
} from '../desktop-api';

export interface GroupedTaxLot {
  key: string;
  folio_no: string;
  isin: string;
  scheme_name: string;
  units_micros: number;
  cost_basis_paise: number;
  current_value_paise: number | null;
  unrealized_gain_paise: number | null;
  ltcg_count: number;
  stcg_count: number;
  harvest_count: number;
  lots: OpenTaxLot[];
}

export interface DetectedSipScheme {
  isin: string;
  name: string;
  monthlyPaise: number;
  monthsHit: number;
}

export interface DetectedSipSummary {
  totalMonthlyPaise: number;
  recentLumpSumPaise: number;
  monthsCount: number;
  byScheme: DetectedSipScheme[];
}

import { fmtMoney, fmtUnits, fmtPct } from '../formatters';

export { fmtUnits, fmtPct };

export function fmtCurrency(paise: number, currency = 'INR', zenMode = false): string {
  return fmtMoney(paise, currency, zenMode);
}

export function computeRealValuations(
  policy: PolicyConfig | null,
  openLots: OpenTaxLot[],
  initialValuations: BucketValuation[] = []
): BucketValuation[] {
  if (!policy) return [];
  if (initialValuations.length > 0) return initialValuations;

  const bucketByIsin = new Map<string, string>();
  for (const bucket of policy.buckets) {
    for (const scheme of bucket.schemes) {
      bucketByIsin.set(scheme.isin, bucket.id);
    }
  }

  const totals = new Map<string, number>();
  for (const lot of openLots) {
    const bucketId = bucketByIsin.get(lot.isin);
    if (!bucketId) continue;
    const value = lot.current_value_paise ?? lot.cost_basis_paise;
    totals.set(bucketId, (totals.get(bucketId) ?? 0) + value);
  }

  return policy.buckets
    .filter((b) => b.role === 'ACTIVE')
    .map((b) => ({
      bucket_id: b.id,
      name: b.name,
      current_value_paise: totals.get(b.id) ?? 0
    }));
}

export function groupTaxLots(
  openLots: OpenTaxLot[],
  schemeNameByIsin: Map<string, string>
): GroupedTaxLot[] {
  const groups = new Map<string, GroupedTaxLot>();

  for (const lot of openLots) {
    const key = `${lot.folio_no}||${lot.isin}`;
    let g = groups.get(key);
    if (!g) {
      g = {
        key,
        folio_no: lot.folio_no,
        isin: lot.isin,
        scheme_name: schemeNameByIsin.get(lot.isin) ?? lot.isin,
        units_micros: 0,
        cost_basis_paise: 0,
        current_value_paise: null,
        unrealized_gain_paise: null,
        ltcg_count: 0,
        stcg_count: 0,
        harvest_count: 0,
        lots: []
      };
      groups.set(key, g);
    }
    g.units_micros += lot.units_micros;
    g.cost_basis_paise += lot.cost_basis_paise;
    if (lot.current_value_paise !== null) {
      g.current_value_paise = (g.current_value_paise ?? 0) + lot.current_value_paise;
    }
    if (lot.unrealized_gain_paise !== null) {
      g.unrealized_gain_paise = (g.unrealized_gain_paise ?? 0) + lot.unrealized_gain_paise;
    }
    if (lot.is_ltcg) g.ltcg_count += 1;
    else g.stcg_count += 1;
    if (lot.harvest_eligible) g.harvest_count += 1;
    g.lots.push(lot);
  }

  return Array.from(groups.values()).sort(
    (a, b) =>
      (b.current_value_paise ?? b.cost_basis_paise) -
      (a.current_value_paise ?? a.cost_basis_paise)
  );
}

/**
 * Detect recurring monthly SIP strictly separately from one-off lump-sum inflows.
 * For each ISIN, finds the modal individual lot amount across distinct calendar months
 * (rounded to nearest ₹100 / 10_000 paise to absorb 0.005% stamp duty).
 */
export function detectRecurringSip(
  openLots: OpenTaxLot[],
  schemeNameByIsin: Map<string, string>
): DetectedSipSummary {
  if (openLots.length === 0) {
    return { totalMonthlyPaise: 0, recentLumpSumPaise: 0, monthsCount: 0, byScheme: [] };
  }

  const allMonths = new Set<string>();
  const lotsByIsin = new Map<string, Array<{ ym: string; paise: number }>>();
  for (const lot of openLots) {
    const ym = lot.acquired_date.slice(0, 7);
    if (!/^\d{4}-\d{2}$/.test(ym) || lot.cost_basis_paise <= 0) continue;
    allMonths.add(ym);
    let list = lotsByIsin.get(lot.isin);
    if (!list) {
      list = [];
      lotsByIsin.set(lot.isin, list);
    }
    list.push({ ym, paise: lot.cost_basis_paise });
  }

  const recentMonths = Array.from(allMonths).sort().slice(-4);
  const recentSet = new Set(recentMonths);
  const byScheme: DetectedSipScheme[] = [];
  let recentLumpSumPaise = 0;

  for (const [isin, list] of lotsByIsin.entries()) {
    const recent = list.filter((x) => recentSet.has(x.ym));
    if (recent.length === 0) continue;

    const bucketMonths = new Map<number, Set<string>>();
    const bucketSample = new Map<number, number>();
    for (const item of recent) {
      const bucket = Math.round(item.paise / 10_000) * 10_000;
      let ms = bucketMonths.get(bucket);
      if (!ms) {
        ms = new Set();
        bucketMonths.set(bucket, ms);
      }
      ms.add(item.ym);
      bucketSample.set(bucket, item.paise);
    }

    let bestBucket = 0;
    let bestMonths = 0;
    for (const [bucket, ms] of bucketMonths.entries()) {
      if (ms.size > bestMonths || (ms.size === bestMonths && bucket > bestBucket)) {
        bestBucket = bucket;
        bestMonths = ms.size;
      }
    }

    if (bestMonths >= 2 && bestBucket > 0) {
      const sipPaise = bucketSample.get(bestBucket) ?? bestBucket;
      byScheme.push({
        isin,
        name: schemeNameByIsin.get(isin) ?? isin,
        monthlyPaise: sipPaise,
        monthsHit: bestMonths
      });

      for (const item of recent) {
        const b = Math.round(item.paise / 10_000) * 10_000;
        if (b !== bestBucket) {
          recentLumpSumPaise += item.paise;
        }
      }
    } else {
      for (const item of recent) {
        recentLumpSumPaise += item.paise;
      }
    }
  }

  byScheme.sort((a, b) => b.monthlyPaise - a.monthlyPaise);
  const totalMonthlyPaise = byScheme.reduce((sum, s) => sum + s.monthlyPaise, 0);
  return { totalMonthlyPaise, recentLumpSumPaise, monthsCount: recentMonths.length, byScheme };
}

/**
 * Multiset merge across parsed CAS PDFs: preserves legitimate same-day SIPs
 * while deduplicating overlapping statements regardless of upload order.
 */
export function mergeParsedCasResults(parsedList: ParsedCasText[]): ParsedCasText {
  const schemeMap = new Map<string, ParsedCasText['schemes'][number]>();
  const txCounts = new Map<string, number>();
  const mergedTx: ParsedCasText['transactions'] = [];
  const warnings: string[] = [];

  for (const parsed of parsedList) {
    for (const s of parsed.schemes) {
      const sk = `${s.folio_no}||${s.isin}`;
      if (!schemeMap.has(sk)) schemeMap.set(sk, { ...s });
    }
    const fileOcc = new Map<string, number>();
    for (const tx of parsed.transactions) {
      const tk = `${tx.folio_no}||${tx.isin}||${tx.tx_date}||${tx.tx_type}||${tx.units_micros}||${tx.amount_paise}`;
      const occ = (fileOcc.get(tk) ?? 0) + 1;
      fileOcc.set(tk, occ);
      const have = txCounts.get(tk) ?? 0;
      if (occ > have) {
        txCounts.set(tk, occ);
        mergedTx.push(tx);
      }
    }
    warnings.push(...parsed.warnings);
  }

  return {
    schemes: Array.from(schemeMap.values()),
    transactions: mergedTx,
    warnings
  };
}

export interface FundBuyAllocation {
  isin: string;
  name: string;
  buyPaise: number;
  currentValuePaise: number;
  currentShareBps: number;
  targetWeightBps: number;
  afterShareBps: number;
  bandLowerBps: number;
  bandUpperBps: number;
  usesEqualFallback: boolean;
}

/**
 * Splits a bucket's suggested buy amount across its configured funds using exact integer paise math.
 * - If fund weights (`weight_bps`) are configured, routes buys to the most underweight funds first
 *   (deficit-proportional) so allocations move back inside each fund's tolerance band.
 * - If no weights are configured (`sum == 0`), splits equally across funds in the bucket.
 * - Guarantees `sum(buyPaise) === bucketBuyPaise` whenever at least one fund exists in the bucket.
 */
export function allocateBucketBuyToFunds(
  bucket: BucketConfig | undefined,
  bucketBuyPaise: number,
  valueByIsin: Map<string, number>
): FundBuyAllocation[] {
  const buy = Math.round(bucketBuyPaise);
  if (!bucket || buy <= 0 || bucket.schemes.length === 0) return [];

  const schemes = bucket.schemes;
  const currentVals = schemes.map((s) => Math.max(0, Math.round(valueByIsin.get(s.isin) ?? 0)));
  const currentTotal = currentVals.reduce((sum, v) => sum + v, 0);
  const postTotal = currentTotal + buy;

  const rawWeights = schemes.map((s) => Math.max(0, Math.round(s.weight_bps || 0)));
  const totalWeight = rawWeights.reduce((sum, w) => sum + w, 0);
  const usesEqualFallback = totalWeight === 0;
  const effWeights = usesEqualFallback ? schemes.map(() => 1) : rawWeights;
  const effTotal = effWeights.reduce((sum, w) => sum + w, 0);

  const allocs = new Array<number>(schemes.length).fill(0);
  if (schemes.length === 1) {
    allocs[0] = buy;
  } else if (usesEqualFallback) {
    const base = Math.floor(buy / schemes.length);
    let rem = buy - base * schemes.length;
    for (let i = 0; i < schemes.length; i += 1) {
      allocs[i] = base + (rem > 0 ? 1 : 0);
      if (rem > 0) rem -= 1;
    }
  } else {
    const deficits = schemes.map((_, i) => {
      const targetVal = Math.round((postTotal * effWeights[i]) / effTotal);
      return Math.max(0, targetVal - currentVals[i]);
    });
    const totalDeficit = deficits.reduce((sum, d) => sum + d, 0);
    const basis = totalDeficit > 0 ? deficits : effWeights;
    const basisSum = basis.reduce((sum, v) => sum + v, 0);

    let allocated = 0;
    for (let i = 0; i < schemes.length; i += 1) {
      if (basis[i] === 0) continue;
      const share = Math.floor((buy * basis[i]) / basisSum);
      allocs[i] = share;
      allocated += share;
    }
    let rem = buy - allocated;
    if (rem > 0) {
      // Assign integer paise remainder to the largest-deficit (or largest-weight) fund.
      let bestIdx = 0;
      for (let i = 1; i < basis.length; i += 1) {
        if (basis[i] > basis[bestIdx]) bestIdx = i;
      }
      allocs[bestIdx] += rem;
    }
  }

  return schemes.map((s, i) => {
    const curVal = currentVals[i];
    const currentShareBps = currentTotal > 0 ? Math.round((curVal * 10000) / currentTotal) : 0;
    const afterShareBps = postTotal > 0 ? Math.round(((curVal + allocs[i]) * 10000) / postTotal) : 0;
    const targetWeightBps = usesEqualFallback
      ? Math.round(10000 / schemes.length)
      : Math.round((effWeights[i] * 10000) / effTotal);
    return {
      isin: s.isin,
      name: s.name || s.isin,
      buyPaise: allocs[i],
      currentValuePaise: curVal,
      currentShareBps,
      targetWeightBps,
      afterShareBps,
      bandLowerBps: s.band_lower_bps ?? 0,
      bandUpperBps: s.band_upper_bps ?? 0,
      usesEqualFallback
    };
  });
}

/**
 * Pure TypeScript helpers for Portfolio OS workspace calculations and formatting.
 * Zero Svelte or DOM imports so every helper can be unit-tested directly in Vitest.
 */

import type {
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

export function fmtCurrency(paise: number, currency = 'INR', zenMode = false): string {
  if (zenMode) return '••••••';
  return new Intl.NumberFormat('en-IN', {
    style: 'currency',
    currency: currency || 'INR',
    maximumFractionDigits: 0
  }).format(paise / 100);
}

export function fmtUnits(micros: number, zenMode = false): string {
  if (zenMode) return '••••';
  return (micros / 1_000_000).toFixed(3);
}

export function fmtPct(bps: number): string {
  return `${(bps / 100).toFixed(1)}%`;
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

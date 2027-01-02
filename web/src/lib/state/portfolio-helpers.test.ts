import { describe, expect, it } from 'vitest';
import {
  allocateBucketBuyToFunds,
  computeRealValuations,
  detectRecurringSip,
  groupTaxLots,
  mergeParsedCasResults
} from './portfolio-helpers';
import type { OpenTaxLot, ParsedCasText, PolicyConfig } from '../desktop-api';

const basePolicy: PolicyConfig = {
  preset_id: 'default',
  base_currency: 'INR',
  tax_jurisdiction: 'IN',
  triggers: {
    mode: 'ABSOLUTE_BAND',
    relative_band_bps: 2500,
    cooldown_days: 30,
    min_trade_paise: 100000,
    harmful_loss_harvest_guard: true,
    scheduled_harvest_months: [3]
  },
  buckets: [
    {
      id: 'core',
      name: 'Core Equity',
      color: '#7DCFFF',
      role: 'ACTIVE',
      target_bps: 6000,
      band_lower_bps: 500,
      band_upper_bps: 500,
      is_liquid_sink: false,
      schemes: [
        { isin: 'INF_CORE', name: 'Core Fund', weight_bps: 10000, tax_category: 'EQUITY_DOMESTIC', exit_load_days: 0 }
      ]
    },
    {
      id: 'debt',
      name: 'Debt',
      color: '#73DAC6',
      role: 'ACTIVE',
      target_bps: 4000,
      band_lower_bps: 500,
      band_upper_bps: 500,
      is_liquid_sink: true,
      schemes: [
        { isin: 'INF_DEBT', name: 'Debt Fund', weight_bps: 10000, tax_category: 'DEBT50_AA', exit_load_days: 0 }
      ]
    },
    {
      id: 'legacy',
      name: 'Legacy',
      color: '#E0AF68',
      role: 'LEGACY_PHASE_OUT',
      target_bps: 0,
      band_lower_bps: 0,
      band_upper_bps: 0,
      is_liquid_sink: false,
      schemes: [
        { isin: 'INF_OLD', name: 'Old Fund', weight_bps: 10000, tax_category: 'EQUITY_DOMESTIC', exit_load_days: 0 }
      ]
    }
  ]
};

describe('portfolio-helpers', () => {
  it('detectRecurringSip separates monthly SIP (absorbing stamp duty) from lump sums', () => {
    const lots: OpenTaxLot[] = [
      { folio_no: 'F1', isin: 'INF_CORE', acquired_date: '2026-09-10', units_micros: 1000000, cost_basis_paise: 999950, current_value_paise: 1050000, unrealized_gain_paise: 50050, holding_days: 100, is_ltcg: false, harvest_eligible: false },
      { folio_no: 'F1', isin: 'INF_CORE', acquired_date: '2026-10-10', units_micros: 1000000, cost_basis_paise: 1000000, current_value_paise: 1050000, unrealized_gain_paise: 50000, holding_days: 70, is_ltcg: false, harvest_eligible: false },
      { folio_no: 'F1', isin: 'INF_CORE', acquired_date: '2026-11-10', units_micros: 1000000, cost_basis_paise: 999950, current_value_paise: 1050000, unrealized_gain_paise: 50050, holding_days: 40, is_ltcg: false, harvest_eligible: false },
      // One-off lump sum in same period
      { folio_no: 'F1', isin: 'INF_CORE', acquired_date: '2026-11-20', units_micros: 5000000, cost_basis_paise: 5000000, current_value_paise: 5100000, unrealized_gain_paise: 100000, holding_days: 30, is_ltcg: false, harvest_eligible: false }
    ];
    const names = new Map([['INF_CORE', 'Core Fund']]);
    const res = detectRecurringSip(lots, names);
    expect(res.byScheme).toHaveLength(1);
    expect(res.byScheme[0].monthsHit).toBe(3);
    expect(Math.round(res.totalMonthlyPaise / 10000) * 10000).toBe(1000000);
    expect(res.recentLumpSumPaise).toBe(5000000);
  });

  it('groupTaxLots aggregates units, basis, value, counts, and handles null NAVs', () => {
    const lots: OpenTaxLot[] = [
      { folio_no: 'F1', isin: 'INF_CORE', acquired_date: '2024-01-01', units_micros: 1000000, cost_basis_paise: 100000, current_value_paise: 150000, unrealized_gain_paise: 50000, holding_days: 700, is_ltcg: true, harvest_eligible: true },
      { folio_no: 'F1', isin: 'INF_CORE', acquired_date: '2026-06-01', units_micros: 2000000, cost_basis_paise: 200000, current_value_paise: null, unrealized_gain_paise: null, holding_days: 100, is_ltcg: false, harvest_eligible: false }
    ];
    const groups = groupTaxLots(lots, new Map([['INF_CORE', 'Core Fund']]));
    expect(groups).toHaveLength(1);
    expect(groups[0].units_micros).toBe(3000000);
    expect(groups[0].cost_basis_paise).toBe(300000);
    expect(groups[0].current_value_paise).toBe(150000);
    expect(groups[0].unrealized_gain_paise).toBe(50000);
    expect(groups[0].ltcg_count).toBe(1);
    expect(groups[0].stcg_count).toBe(1);
    expect(groups[0].harvest_count).toBe(1);
  });

  it('computeRealValuations sums only active buckets and ignores legacy/unmapped', () => {
    const lots: OpenTaxLot[] = [
      { folio_no: 'F1', isin: 'INF_CORE', acquired_date: '2025-01-01', units_micros: 1000000, cost_basis_paise: 100000, current_value_paise: 120000, unrealized_gain_paise: 20000, holding_days: 300, is_ltcg: false, harvest_eligible: false },
      { folio_no: 'F2', isin: 'INF_OLD', acquired_date: '2020-01-01', units_micros: 1000000, cost_basis_paise: 100000, current_value_paise: 900000, unrealized_gain_paise: 800000, holding_days: 2000, is_ltcg: true, harvest_eligible: false },
      { folio_no: 'F3', isin: 'INF_UNMAPPED', acquired_date: '2025-01-01', units_micros: 1000000, cost_basis_paise: 50000, current_value_paise: 50000, unrealized_gain_paise: 0, holding_days: 300, is_ltcg: false, harvest_eligible: false }
    ];
    const vals = computeRealValuations(basePolicy, lots);
    expect(vals).toEqual([
      { bucket_id: 'core', name: 'Core Equity', current_value_paise: 120000 },
      { bucket_id: 'debt', name: 'Debt', current_value_paise: 0 }
    ]);
  });

  it('mergeParsedCasResults performs order-independent multiset merge', () => {
    const tx = { folio_no: 'F1', isin: 'INF_CORE', tx_date: '2026-01-10', tx_type: 'BUY', units_micros: 1000000, amount_paise: 100000 };
    const pdfA: ParsedCasText = {
      schemes: [{ folio_no: 'F1', isin: 'INF_CORE', scheme_name: 'Core', suggestion: { suggested_bucket_id: 'core', confidence: 'HIGH', reason: 'test' }, transaction_count: 2 }],
      transactions: [tx, tx],
      warnings: ['w1']
    };
    const pdfB: ParsedCasText = {
      schemes: [{ folio_no: 'F1', isin: 'INF_CORE', scheme_name: 'Core', suggestion: { suggested_bucket_id: 'core', confidence: 'HIGH', reason: 'test' }, transaction_count: 1 }],
      transactions: [tx],
      warnings: ['w2']
    };
    const mergedAB = mergeParsedCasResults([pdfA, pdfB]);
    const mergedBA = mergeParsedCasResults([pdfB, pdfA]);
    expect(mergedAB.transactions).toHaveLength(2);
    expect(mergedBA.transactions).toHaveLength(2);
    expect(mergedAB.schemes).toHaveLength(1);
    expect(mergedAB.warnings).toEqual(['w1', 'w2']);
  });

  it('allocates bucket buys fund-wise using deficits and conserves total paise', () => {
    const bucket = {
      id: 'core',
      name: 'Equity Core',
      color: '#7DCFFF',
      role: 'ACTIVE' as const,
      target_bps: 6000,
      band_lower_bps: 500,
      band_upper_bps: 500,
      is_liquid_sink: false,
      schemes: [
        { isin: 'INF1', name: 'Fund A', weight_bps: 6000, band_lower_bps: 500, band_upper_bps: 500, tax_category: 'EQUITY_DOMESTIC', exit_load_days: 0 },
        { isin: 'INF2', name: 'Fund B', weight_bps: 4000, band_lower_bps: 500, band_upper_bps: 500, tax_category: 'EQUITY_DOMESTIC', exit_load_days: 365 }
      ]
    };
    // Fund A already 70k (overweight vs 60%), Fund B 30k (underweight vs 40%).
    // Fresh 10k buy should go entirely into Fund B!
    const vals = new Map([['INF1', 7_000_000], ['INF2', 3_000_000]]);
    const plan = allocateBucketBuyToFunds(bucket, 1_000_000, vals);
    expect(plan).toHaveLength(2);
    expect(plan[0].buyPaise).toBe(0);
    expect(plan[1].buyPaise).toBe(1_000_000);
    expect(plan.reduce((s, x) => s + x.buyPaise, 0)).toBe(1_000_000);
    expect(plan[0].usesEqualFallback).toBe(false);

    // Equal split fallback when weights are all 0 (handles odd paise remainder cleanly)
    const noWt = {
      ...bucket,
      schemes: bucket.schemes.map((s) => ({ ...s, weight_bps: 0 }))
    };
    const eq = allocateBucketBuyToFunds(noWt, 101, new Map());
    expect(eq[0].usesEqualFallback).toBe(true);
    expect(eq.reduce((s, x) => s + x.buyPaise, 0)).toBe(101);
  });
});

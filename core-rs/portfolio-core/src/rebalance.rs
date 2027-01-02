use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::fifo::FifoTaxSummary;
use crate::models::BucketValuation;
use crate::policy::{BPS_TOTAL, BucketRole, DriftMode, PolicyConfig, TaxCategory, TaxJurisdiction};

/// Finance Act (No. 2) 2024 statutory rates in basis points + mandatory 4% cess.
pub const EQUITY_LTCG_BASE_BPS: i128 = 1_250; // 12.5% (from 2024-07-23)
pub const EQUITY_STCG_BASE_BPS: i128 = 2_000; // 20.0% (from 2024-07-23)
pub const EQUITY_LTCG_PRE_JUL23_BASE_BPS: i128 = 1_000; // 10.0% (< 2024-07-23)
pub const EQUITY_STCG_PRE_JUL23_BASE_BPS: i128 = 1_500; // 15.0% (< 2024-07-23)
pub const FOF_LTCG_BASE_BPS: i128 = 1_250; // 12.5% (>24m, no Sec 112A exemption)
pub const SLAB_RATE_BASE_BPS: i128 = 3_000; // 30.0% default (Sec 50AA debt / <24m FoF)
pub const CESS_MULTIPLIER_BPS: i128 = 10_400; // 1.04x Health & Education Cess

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BucketStatus {
    Underweight,
    Balanced,
    Overweight,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WaterfallTier {
    /// Step 0: Legacy phase-out lots liquidate first (not stalled at ₹1.25L cap).
    LegacyPhaseOut,
    /// Tier 1: Losing lots harvested to offset taxable gains.
    LossHarvest,
    /// Tier 2: Equity LTCG lots inside remaining Sec 112A ₹1.25L exemption (₹0 tax).
    LtcgWithinExemption,
    /// Tier 3: Taxable LTCG lots beyond exemption (dampened by taxable_trim_fraction_bps).
    LtcgBeyondExemption,
    /// Tier 4: Urgent-only STCG lots.
    StcgUrgent,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WaterfallStep {
    pub tier: WaterfallTier,
    pub folio_no: String,
    pub isin: String,
    pub acquired_date: String,
    pub units_sold_micros: i64,
    pub proceeds_paise: i64,
    pub realized_gain_paise: i64,
    pub is_ltcg: bool,
    pub exemption_applied_paise: i64,
    pub taxable_amount_paise: i64,
    pub tax_drag_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WaterfallResult {
    pub target_amount_paise: i64,
    pub satisfied_amount_paise: i64,
    pub deferred_amount_paise: i64,
    pub deferral_reason: Option<String>,
    pub total_tax_drag_paise: i64,
    pub ltcg_exemption_consumed_paise: i64,
    pub steps: Vec<WaterfallStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrimRouteAllocation {
    pub target_bucket_id: String,
    pub target_bucket_name: String,
    pub amount_paise: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BucketPlanRow {
    pub bucket_id: String,
    pub name: String,
    pub current_value_paise: i64,
    pub current_bps: u16,
    pub target_bps: u16,
    pub after_inflow_bps: u16,
    pub status: BucketStatus,
    pub suggested_buy_paise: i64,
    /// Safe-trim suggestion when a bucket breaches its upper ceiling.
    pub suggested_sell_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RebalancePlan {
    pub active_corpus_paise: i64,
    pub inflow_paise: i64,
    pub unallocated_cash_paise: i64,
    pub verdict: String,
    pub rows: Vec<BucketPlanRow>,
    #[serde(default)]
    pub trim_routes: Vec<TrimRouteAllocation>,
    #[serde(default)]
    pub trim_cash_overflow_paise: i64,
}

/// Computes tax drag in integer paise including 4% Health & Education Cess (excl. surcharge),
/// dispatching pre/post Finance Act (No. 2) 2024 (`2024-07-23`) rates by `sell_date`
/// and using the user's configured `marginal_slab_bps` for slab-taxed categories.
pub fn compute_tax_drag_paise_with_slab(
    taxable_gain_paise: i64,
    is_ltcg: bool,
    category: TaxCategory,
    marginal_slab_bps: u16,
    sell_date: &str,
) -> i64 {
    if taxable_gain_paise <= 0 {
        return 0;
    }
    let pre_jul23 = sell_date < crate::fifo::FINANCE_ACT_2024_CUTOFF_DATE;
    let base_bps = match (category, is_ltcg) {
        (TaxCategory::EquityDomestic, true) if pre_jul23 => EQUITY_LTCG_PRE_JUL23_BASE_BPS,
        (TaxCategory::EquityDomestic, true) => EQUITY_LTCG_BASE_BPS,
        (TaxCategory::EquityDomestic, false) if pre_jul23 => EQUITY_STCG_PRE_JUL23_BASE_BPS,
        (TaxCategory::EquityDomestic, false) => EQUITY_STCG_BASE_BPS,
        (TaxCategory::Debt50Aa, _) => i128::from(marginal_slab_bps),
        (_, true) => FOF_LTCG_BASE_BPS,
        (_, false) => i128::from(marginal_slab_bps),
    };
    let raw = (taxable_gain_paise as i128) * base_bps * CESS_MULTIPLIER_BPS;
    (raw / (BPS_TOTAL as i128 * BPS_TOTAL as i128)) as i64
}

/// Computes tax drag in integer paise including 4% Health & Education Cess (post-Jul-23, 30% slab).
pub fn compute_tax_drag_paise(
    taxable_gain_paise: i64,
    is_ltcg: bool,
    category: TaxCategory,
) -> i64 {
    compute_tax_drag_paise_with_slab(
        taxable_gain_paise,
        is_ltcg,
        category,
        SLAB_RATE_BASE_BPS as u16,
        crate::fifo::FINANCE_ACT_2024_CUTOFF_DATE,
    )
}

/// Mutable working lot for FIFO trim simulation so partial sells in one tier
/// decrement remaining units/value/gain and can NEVER be double-sold by a later tier.
#[derive(Debug, Clone)]
struct WorkingLot {
    folio_no: String,
    isin: String,
    acquired_date: String,
    holding_days: i64,
    is_ltcg: bool,
    units_micros: i64,
    current_value_paise: i64,
    unrealized_gain_paise: i64,
}

/// Strict RTA FIFO v3.0 4-tier tax-aware trim waterfall:
///   Step 0: Legacy phase-out lots (never stalled at Sec 112A cap)
///   Tier 1: Loss-harvest lots (guarded by `harmful_loss_harvest_guard`)
///   Tier 2: Equity LTCG within remaining Sec 112A exemption (₹0 tax)
///   Tier 3: Taxable LTCG beyond exemption (dampened by `taxable_trim_fraction_bps`)
///   Tier 4: STCG only when `urgent` is true
/// Respects `exit_load_days` on non-urgent trims, consumes strictly FIFO per `(folio_no, isin)`,
/// restricts active-bucket sells to `overweight_buckets` when supplied, and respects `TaxJurisdiction::None`.
pub fn build_trim_waterfall(
    policy: &PolicyConfig,
    summary: &FifoTaxSummary,
    target_trim_paise: i64,
    urgent: bool,
    allow_taxable: bool,
) -> WaterfallResult {
    build_trim_waterfall_for_buckets(
        policy,
        summary,
        target_trim_paise,
        urgent,
        allow_taxable,
        None,
    )
}

pub fn build_trim_waterfall_for_buckets(
    policy: &PolicyConfig,
    summary: &FifoTaxSummary,
    target_trim_paise: i64,
    urgent: bool,
    allow_taxable: bool,
    overweight_caps: Option<&HashMap<String, i64>>,
) -> WaterfallResult {
    let mut remaining = target_trim_paise.max(0);
    let mut bucket_rem: Option<HashMap<&str, i64>> =
        overweight_caps.map(|m| m.iter().map(|(k, &v)| (k.as_str(), v.max(0))).collect());
    let is_india_tax = policy.tax_jurisdiction == TaxJurisdiction::In;
    let mut exemption_left = if is_india_tax {
        summary.exemption_remaining_paise.max(0)
    } else {
        0
    };
    let initial_exemption = exemption_left;
    let mut total_tax_drag: i64 = 0;
    let mut satisfied: i64 = 0;
    let mut steps: Vec<WaterfallStep> = Vec::new();
    let mut skipped_exit_load = false;
    let mut dampened_taxable = false;

    let mut role_by_isin: HashMap<&str, BucketRole> = HashMap::new();
    let mut bucket_id_by_isin: HashMap<&str, &str> = HashMap::new();
    let mut cat_by_isin: HashMap<&str, TaxCategory> = HashMap::new();
    let mut exit_load_by_isin: HashMap<&str, u16> = HashMap::new();
    for b in &policy.buckets {
        for s in &b.schemes {
            role_by_isin.insert(s.isin.as_str(), b.role);
            bucket_id_by_isin.insert(s.isin.as_str(), b.id.as_str());
            cat_by_isin.insert(s.isin.as_str(), s.tax_category);
            exit_load_by_isin.insert(s.isin.as_str(), s.exit_load_days);
        }
    }

    // Group mutable working lots strictly FIFO per (folio_no, isin), skipping reconciled errors.
    let mut fifo_queues: BTreeMap<(String, String), Vec<WorkingLot>> = BTreeMap::new();
    for lot in &summary.open_lots {
        let cur_val = lot.current_value_paise.unwrap_or(0);
        if cur_val <= 0 || lot.units_micros <= 0 {
            continue;
        }
        let has_err = summary
            .reconciliation_errors
            .iter()
            .any(|e| e.contains(&lot.isin) && e.contains(&lot.folio_no));
        if has_err {
            continue;
        }
        fifo_queues
            .entry((lot.folio_no.clone(), lot.isin.clone()))
            .or_default()
            .push(WorkingLot {
                folio_no: lot.folio_no.clone(),
                isin: lot.isin.clone(),
                acquired_date: lot.acquired_date.clone(),
                holding_days: lot.holding_days,
                is_ltcg: lot.is_ltcg,
                units_micros: lot.units_micros,
                current_value_paise: cur_val,
                unrealized_gain_paise: lot.unrealized_gain_paise.unwrap_or(0),
            });
    }
    for lots in fifo_queues.values_mut() {
        lots.sort_by(|a, b| a.acquired_date.cmp(&b.acquired_date));
    }

    let mut next_idx: HashMap<(String, String), usize> = HashMap::new();

    let has_taxable_gains = is_india_tax
        && (summary.net_stcg_paise > 0
            || summary.net_non_112a_ltcg_paise > 0
            || summary.net_112a_ltcg_paise > summary.exemption_limit_paise);
    let dampen_bps = i128::from(policy.triggers.taxable_trim_fraction_bps.min(BPS_TOTAL));

    let tiers: &[WaterfallTier] = &[
        WaterfallTier::LegacyPhaseOut,
        WaterfallTier::LossHarvest,
        WaterfallTier::LtcgWithinExemption,
        WaterfallTier::LtcgBeyondExemption,
        WaterfallTier::StcgUrgent,
    ];

    for &tier in tiers {
        if remaining <= 0 {
            break;
        }
        if tier == WaterfallTier::LtcgBeyondExemption && !allow_taxable {
            continue;
        }
        if tier == WaterfallTier::StcgUrgent && (!urgent || !allow_taxable) {
            continue;
        }
        if tier == WaterfallTier::LossHarvest
            && policy.triggers.harmful_loss_harvest_guard
            && !has_taxable_gains
        {
            continue;
        }

        // Apply v3.0 taxable-trim dampening only on non-urgent trims (urgent exhausts
        // 13% LTCG before touching 20.8% STCG).
        let mut tier_budget = remaining;
        if tier == WaterfallTier::LtcgBeyondExemption
            && !urgent
            && dampen_bps < i128::from(BPS_TOTAL)
        {
            let dampened = ((remaining as i128) * dampen_bps / i128::from(BPS_TOTAL)) as i64;
            if dampened < policy.triggers.min_trade_paise {
                dampened_taxable = true;
                continue;
            }
            tier_budget = dampened;
        }

        let mut keys: Vec<(String, String)> = fifo_queues.keys().cloned().collect();
        if matches!(
            tier,
            WaterfallTier::LtcgBeyondExemption | WaterfallTier::StcgUrgent
        ) {
            keys.sort_by(|ka, kb| {
                let front = |k: &(String, String)| {
                    let idx = next_idx.get(k).copied().unwrap_or(0);
                    fifo_queues.get(k).and_then(|q| q.get(idx))
                };
                match (front(ka), front(kb)) {
                    (Some(a), Some(b)) => {
                        let lhs = (a.unrealized_gain_paise as i128)
                            * (b.current_value_paise.max(1) as i128);
                        let rhs = (b.unrealized_gain_paise as i128)
                            * (a.current_value_paise.max(1) as i128);
                        lhs.cmp(&rhs).then_with(|| ka.cmp(kb))
                    }
                    _ => ka.cmp(kb),
                }
            });
        }

        for key in keys {
            if tier_budget <= 0 {
                break;
            }
            let role = role_by_isin
                .get(key.1.as_str())
                .copied()
                .unwrap_or(BucketRole::Excluded);
            if role == BucketRole::Excluded {
                continue;
            }
            let active_bucket_id = if role == BucketRole::Active {
                bucket_id_by_isin.get(key.1.as_str()).copied()
            } else {
                None
            };
            // Only allow selling LegacyPhaseOut lots + overweight active buckets within their cap.
            if role == BucketRole::Active
                && let Some(ref caps) = bucket_rem
            {
                let cap_left = active_bucket_id
                    .and_then(|bid| caps.get(bid).copied())
                    .unwrap_or(0);
                if cap_left <= 0 {
                    continue;
                }
            }

            let category = cat_by_isin
                .get(key.1.as_str())
                .copied()
                .unwrap_or(TaxCategory::Unmapped);
            let required_exit_days = exit_load_by_isin.get(key.1.as_str()).copied().unwrap_or(0);

            loop {
                if tier_budget <= 0 {
                    break;
                }
                let idx = next_idx.get(&key).copied().unwrap_or(0);
                let Some(lot) = fifo_queues.get_mut(&key).and_then(|q| q.get_mut(idx)) else {
                    break;
                };
                if lot.current_value_paise <= 0 || lot.units_micros <= 0 {
                    next_idx.insert(key.clone(), idx + 1);
                    continue;
                }
                if !urgent && lot.holding_days < i64::from(required_exit_days) {
                    skipped_exit_load = true;
                    break;
                }

                let cur_val = lot.current_value_paise;
                let gain = lot.unrealized_gain_paise;
                let is_legacy = role == BucketRole::LegacyPhaseOut;

                let matches_tier = match tier {
                    WaterfallTier::LegacyPhaseOut => is_legacy && (lot.is_ltcg || gain <= 0),
                    WaterfallTier::LossHarvest => !is_legacy && gain < 0,
                    WaterfallTier::LtcgWithinExemption => {
                        is_india_tax
                            && !is_legacy
                            && category == TaxCategory::EquityDomestic
                            && lot.is_ltcg
                            && gain >= 0
                            && exemption_left > 0
                    }
                    WaterfallTier::LtcgBeyondExemption => !is_legacy && lot.is_ltcg && gain >= 0,
                    WaterfallTier::StcgUrgent => !is_legacy && !lot.is_ltcg,
                };
                if !matches_tier {
                    break;
                }

                let bucket_cap = if role == BucketRole::Active
                    && let Some(ref caps) = bucket_rem
                {
                    active_bucket_id
                        .and_then(|bid| caps.get(bid).copied())
                        .unwrap_or(0)
                } else {
                    i64::MAX
                };
                let mut take_val = cur_val.min(tier_budget).min(bucket_cap);
                // Inside exemption tier, cap slice so it doesn't spill into taxable gains.
                if tier == WaterfallTier::LtcgWithinExemption && gain > exemption_left && gain > 0 {
                    take_val = ((cur_val as i128) * (exemption_left as i128) / (gain as i128))
                        .min(take_val as i128) as i64;
                }
                if take_val <= 0
                    || (take_val < policy.triggers.min_trade_paise && take_val < cur_val)
                {
                    break;
                }

                let units_sold = if take_val == cur_val {
                    lot.units_micros
                } else {
                    ((lot.units_micros as i128) * (take_val as i128) / (cur_val as i128)) as i64
                };
                if units_sold <= 0 {
                    break;
                }
                let gain_slice = ((gain as i128) * (take_val as i128) / (cur_val as i128)) as i64;

                let (exemption_applied, taxable_amount, tax_drag) = if !is_india_tax {
                    (0, 0, 0)
                } else if category == TaxCategory::EquityDomestic && lot.is_ltcg && gain_slice > 0 {
                    let applied = gain_slice.min(exemption_left);
                    exemption_left -= applied;
                    let taxable = (gain_slice - applied).max(0);
                    (
                        applied,
                        taxable,
                        compute_tax_drag_paise_with_slab(
                            taxable,
                            true,
                            category,
                            policy.triggers.marginal_slab_bps,
                            &summary.as_of_date,
                        ),
                    )
                } else if gain_slice > 0 {
                    (
                        0,
                        gain_slice,
                        compute_tax_drag_paise_with_slab(
                            gain_slice,
                            lot.is_ltcg,
                            category,
                            policy.triggers.marginal_slab_bps,
                            &summary.as_of_date,
                        ),
                    )
                } else {
                    (0, 0, 0)
                };

                steps.push(WaterfallStep {
                    tier,
                    folio_no: lot.folio_no.clone(),
                    isin: lot.isin.clone(),
                    acquired_date: lot.acquired_date.clone(),
                    units_sold_micros: units_sold,
                    proceeds_paise: take_val,
                    realized_gain_paise: gain_slice,
                    is_ltcg: lot.is_ltcg,
                    exemption_applied_paise: exemption_applied,
                    taxable_amount_paise: taxable_amount,
                    tax_drag_paise: tax_drag,
                });
                if tier == WaterfallTier::LtcgBeyondExemption
                    && !urgent
                    && dampen_bps < i128::from(BPS_TOTAL)
                {
                    dampened_taxable = true;
                }

                // Mutate remaining lot state in-place so partial sales are NEVER double-sold.
                lot.current_value_paise -= take_val;
                lot.units_micros -= units_sold;
                lot.unrealized_gain_paise -= gain_slice;

                satisfied += take_val;
                remaining -= take_val;
                tier_budget -= take_val;
                total_tax_drag += tax_drag;
                if role == BucketRole::Active
                    && let Some(ref mut caps) = bucket_rem
                    && let Some(bid) = active_bucket_id
                    && let Some(c) = caps.get_mut(bid)
                {
                    *c = (*c - take_val).max(0);
                }

                if lot.current_value_paise <= 0 || lot.units_micros <= 0 {
                    next_idx.insert(key.clone(), idx + 1);
                } else {
                    break;
                }
            }
        }
    }

    let deferral_reason = if remaining > 0 {
        if !allow_taxable {
            Some("Deferred remaining trim to stay within ₹0 tax budget.".to_string())
        } else if skipped_exit_load && !urgent && !dampened_taxable {
            Some("Deferred remaining trim to avoid AMC exit load on recent FIFO lots.".to_string())
        } else if dampened_taxable {
            Some(
                "Deferred remaining taxable trim per taxable_trim_fraction_bps dampening."
                    .to_string(),
            )
        } else {
            Some("Deferred remaining trim (no eligible non-STCG lots available).".to_string())
        }
    } else {
        None
    };

    WaterfallResult {
        target_amount_paise: target_trim_paise.max(0),
        satisfied_amount_paise: satisfied,
        deferred_amount_paise: remaining,
        deferral_reason,
        total_tax_drag_paise: total_tax_drag,
        ltcg_exemption_consumed_paise: (initial_exemption - exemption_left).max(0),
        steps,
    }
}

/// Exact Rust port of `RebalanceWaterfallEngine.routeProceedsV24` (DRIFT / SCHEDULED path)
/// from `4eb181c`:
///   1. Compute each active bucket's exact deficit `max(0, target_val - cur_val)` (ignoring `< min_trade`).
///   2. Cap the liquid sink's total addition by `liquid_hard_cap_bps` headroom (default 15%).
///   3. If `pool >= total_deficit`: fill every bucket's deficit completely.
///   4. If `pool < total_deficit`: distribute **proportionally by deficit** (RoundingMode.DOWN),
///      suppress dust `< min_trade`, and sweep any remainder to buckets still in deficit.
///   5. Only AFTER all deficits are satisfied, spill remaining cash into the liquid sink up to its
///      `liquid_hard_cap_bps` ceiling; anything beyond stays as `cash_overflow`.
///   6. Emits at most ONE combined `TrimRouteAllocation` per bucket.
pub fn route_trim_proceeds(
    policy: &PolicyConfig,
    rows: &[BucketPlanRow],
    active_corpus_paise: i64,
    total_trim_paise: i64,
) -> (Vec<TrimRouteAllocation>, i64) {
    let min_trade = policy.triggers.min_trade_paise;
    let pool = total_trim_paise.max(0);
    if pool < min_trade || active_corpus_paise <= 0 {
        return (Vec::new(), pool);
    }

    let liquid_cap_val = ((active_corpus_paise as i128)
        * i128::from(policy.triggers.liquid_hard_cap_bps)
        / i128::from(BPS_TOTAL)) as i64;

    let mut is_liquid = vec![false; rows.len()];
    let mut deficits = vec![0i64; rows.len()];
    let mut buys = vec![0i64; rows.len()];
    let mut liquid_idx: Option<usize> = None;
    let mut max_liquid_headroom: i64 = 0;

    for (i, row) in rows.iter().enumerate() {
        let liq = policy
            .buckets
            .iter()
            .any(|b| b.id == row.bucket_id && b.is_liquid_sink);
        is_liquid[i] = liq;
        let eff_cur = row
            .current_value_paise
            .saturating_add(row.suggested_buy_paise);
        let target_val = ((active_corpus_paise as i128) * i128::from(row.target_bps)
            / i128::from(BPS_TOTAL)) as i64;
        let mut def = (target_val - eff_cur).max(0);
        if liq {
            liquid_idx = Some(i);
            max_liquid_headroom = (liquid_cap_val - eff_cur).max(0);
            def = def.min(max_liquid_headroom);
        }
        deficits[i] = if def >= min_trade { def } else { 0 };
    }

    let total_deficit: i64 = deficits.iter().sum();
    let mut rem_pool = pool;
    let mut liquid_used: i64 = 0;

    if total_deficit > 0 {
        if rem_pool >= total_deficit {
            for i in 0..rows.len() {
                if deficits[i] < min_trade {
                    continue;
                }
                let allowed = if is_liquid[i] {
                    deficits[i].min((max_liquid_headroom - liquid_used).max(0))
                } else {
                    deficits[i]
                };
                if allowed >= min_trade {
                    buys[i] += allowed;
                    rem_pool -= allowed;
                    deficits[i] -= allowed;
                    if is_liquid[i] {
                        liquid_used += allowed;
                    }
                }
            }
        } else {
            let mut allocated_sum: i64 = 0;
            for i in 0..rows.len() {
                if deficits[i] == 0 {
                    continue;
                }
                let mut share =
                    ((rem_pool as i128) * (deficits[i] as i128) / (total_deficit as i128)) as i64;
                if is_liquid[i] {
                    share = share.min((max_liquid_headroom - liquid_used).max(0));
                }
                if share >= min_trade {
                    buys[i] += share;
                    deficits[i] -= share;
                    allocated_sum += share;
                    if is_liquid[i] {
                        liquid_used += share;
                    }
                }
            }
            let mut remainder = rem_pool - allocated_sum;
            // Sweep dust/rounding remainder into buckets that still have deficit.
            for i in 0..rows.len() {
                if remainder < min_trade {
                    break;
                }
                if deficits[i] < min_trade {
                    continue;
                }
                let max_add = if is_liquid[i] {
                    deficits[i].min((max_liquid_headroom - liquid_used).max(0))
                } else {
                    deficits[i]
                };
                let add = max_add.min(remainder);
                if add >= min_trade {
                    buys[i] += add;
                    deficits[i] -= add;
                    remainder -= add;
                    if is_liquid[i] {
                        liquid_used += add;
                    }
                }
            }
            rem_pool = remainder;
        }
    }

    // Overflow step: only after deficits are filled, park excess in liquid sink up to cap.
    let mut extra_liquid_used: i64 = 0;
    if let Some(li) = liquid_idx {
        let final_headroom = (max_liquid_headroom - liquid_used).max(0);
        if rem_pool >= min_trade && final_headroom >= min_trade {
            let extra = rem_pool.min(final_headroom);
            buys[li] += extra;
            rem_pool -= extra;
            extra_liquid_used = extra;
        }
    }

    let mut routes = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if buys[i] < min_trade {
            continue;
        }
        let reason = if is_liquid[i] && extra_liquid_used > 0 && buys[i] == extra_liquid_used {
            "Liquid sink buffer (overflow up to cap)".to_string()
        } else if is_liquid[i] && extra_liquid_used > 0 {
            "Proportional deficit + overflow buffer (up to cap)".to_string()
        } else {
            "Proportional share of target deficit".to_string()
        };
        routes.push(TrimRouteAllocation {
            target_bucket_id: row.bucket_id.clone(),
            target_bucket_name: row.name.clone(),
            amount_paise: buys[i],
            reason,
        });
    }

    (routes, rem_pool)
}

/// Pure, deterministic integer-math water-filling fresh-inflow router + v3.0 trim routing.
/// Excludes `LegacyPhaseOut` and `Excluded` buckets from the active drift denominator.
pub fn plan_fresh_inflow(
    policy: &PolicyConfig,
    valuations: &[BucketValuation],
    inflow_paise: i64,
) -> Result<RebalancePlan, String> {
    policy.validate()?;
    let inflow = inflow_paise.max(0);
    // Bound the grand total once so every later i64 sum is safe.
    valuations
        .iter()
        .try_fold(inflow, |acc, v| {
            acc.checked_add(v.current_value_paise.max(0))
        })
        .ok_or_else(|| "Amounts are too large to process.".to_string())?;

    let active_buckets: Vec<_> = policy
        .buckets
        .iter()
        .filter(|b| b.role == BucketRole::Active)
        .collect();

    let mut current_values: Vec<i64> = Vec::with_capacity(active_buckets.len());
    let mut active_corpus: i64 = 0;

    for b in &active_buckets {
        let val = valuations
            .iter()
            .filter(|v| v.bucket_id == b.id)
            .map(|v| v.current_value_paise.max(0))
            .sum::<i64>();
        current_values.push(val);
        active_corpus += val;
    }

    let post_corpus = active_corpus + inflow;
    let mut deficits: Vec<i64> = Vec::with_capacity(active_buckets.len());
    let mut total_deficit: i64 = 0;

    for (b, &cur) in active_buckets.iter().zip(current_values.iter()) {
        let target_val =
            ((post_corpus as i128) * (b.target_bps as i128) / (BPS_TOTAL as i128)) as i64;
        let def = (target_val - cur).max(0);
        deficits.push(def);
        total_deficit += def;
    }

    let mut buys = vec![0i64; active_buckets.len()];
    let mut remaining = inflow;

    if inflow > 0 {
        if total_deficit > 0 {
            for (i, &def) in deficits.iter().enumerate() {
                let share = ((inflow as i128) * (def as i128) / (total_deficit as i128)) as i64;
                buys[i] = share;
                remaining -= share;
            }
        } else {
            for (i, b) in active_buckets.iter().enumerate() {
                let share =
                    ((inflow as i128) * (b.target_bps as i128) / (BPS_TOTAL as i128)) as i64;
                buys[i] = share;
                remaining -= share;
            }
        }

        let min_trade = policy.triggers.min_trade_paise;
        for buy in &mut buys {
            if *buy > 0 && *buy < min_trade {
                remaining += *buy;
                *buy = 0;
            }
        }

        if remaining >= min_trade {
            // Distribute remaining strictly up to each bucket's unmet deficit (never overshoot).
            let mut unmet_order: Vec<(usize, i64)> = deficits
                .iter()
                .enumerate()
                .map(|(i, &d)| (i, (d - buys[i]).max(0)))
                .filter(|&(_, u)| u > 0)
                .collect();
            unmet_order.sort_by(|a, b| b.1.cmp(&a.1));
            for (idx, unmet) in unmet_order {
                if remaining < min_trade {
                    break;
                }
                let add = remaining.min(unmet);
                if add >= min_trade || (buys[idx] > 0 && add > 0) {
                    buys[idx] += add;
                    remaining -= add;
                }
            }
        }
    }

    let mut rows = Vec::with_capacity(active_buckets.len());
    let mut needs_attention: Vec<&str> = Vec::new();
    let mut total_trim: i64 = 0;

    for (i, b) in active_buckets.iter().enumerate() {
        let cur = current_values[i];
        let cur_bps = if active_corpus > 0 {
            ((cur as i128) * (BPS_TOTAL as i128) / (active_corpus as i128)) as u16
        } else {
            0
        };
        let after_bps = if post_corpus > 0 {
            (((cur + buys[i]) as i128) * (BPS_TOTAL as i128) / (post_corpus as i128)) as u16
        } else {
            0
        };

        let abs_lower = b.target_bps.saturating_sub(b.band_lower_bps);
        let abs_upper = b.target_bps.saturating_add(b.band_upper_bps);
        let rel_delta = ((u32::from(b.target_bps) * u32::from(policy.triggers.relative_band_bps))
            / u32::from(BPS_TOTAL)) as u16;
        let rel_lower = b.target_bps.saturating_sub(rel_delta);
        let rel_upper = b.target_bps.saturating_add(rel_delta);
        let (lower, upper) = match policy.triggers.mode {
            DriftMode::AbsoluteBand => (abs_lower, abs_upper),
            DriftMode::RelativeBand => (rel_lower, rel_upper),
            // BOTH: tighter inner band (max lower, min upper) triggers first.
            DriftMode::Both => (abs_lower.max(rel_lower), abs_upper.min(rel_upper)),
        };
        let status = if active_corpus == 0 || cur_bps < lower {
            needs_attention.push(&b.name);
            BucketStatus::Underweight
        } else if cur_bps > upper {
            BucketStatus::Overweight
        } else {
            BucketStatus::Balanced
        };

        // Fresh-cash-first: only suggest a ceiling trim if bucket remains overweight after inflow.
        let suggested_sell_paise =
            if status == BucketStatus::Overweight && post_corpus > 0 && after_bps > upper {
                let target_val =
                    ((post_corpus as i128) * (b.target_bps as i128) / (BPS_TOTAL as i128)) as i64;
                let excess = (cur - target_val).max(0);
                if excess >= policy.triggers.min_trade_paise {
                    excess
                } else {
                    0
                }
            } else {
                0
            };
        total_trim += suggested_sell_paise;

        rows.push(BucketPlanRow {
            bucket_id: b.id.clone(),
            name: b.name.clone(),
            current_value_paise: cur,
            current_bps: cur_bps,
            target_bps: b.target_bps,
            after_inflow_bps: after_bps,
            status,
            suggested_buy_paise: buys[i],
            suggested_sell_paise,
        });
    }

    let (trim_routes, trim_cash_overflow_paise) =
        route_trim_proceeds(policy, &rows, post_corpus, total_trim);

    let verdict = if active_corpus == 0 {
        "Add transactions or import CAS/CSV to see your rebalance plan.".to_string()
    } else if needs_attention.is_empty() && total_trim == 0 {
        "Balanced — all active buckets are inside their safe bands.".to_string()
    } else if needs_attention.is_empty() {
        "Overweight ceiling breached — review v3.0 tax-aware trim routes below.".to_string()
    } else {
        format!(
            "Underweight in {} — route new investments there first.",
            needs_attention.join(", ")
        )
    };

    Ok(RebalancePlan {
        active_corpus_paise: active_corpus,
        inflow_paise: inflow,
        unallocated_cash_paise: remaining,
        verdict,
        rows,
        trim_routes,
        trim_cash_overflow_paise,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fifo::OpenTaxLot;
    use crate::policy::{BucketConfig, SchemeRule};

    fn test_policy() -> PolicyConfig {
        PolicyConfig {
            preset_id: None,
            base_currency: "INR".to_string(),
            tax_jurisdiction: crate::policy::TaxJurisdiction::In,
            buckets: vec![
                BucketConfig {
                    id: "core".to_string(),
                    name: "Equity Core".to_string(),
                    color: "#7DCFFF".to_string(),
                    role: BucketRole::Active,
                    target_bps: 6_000,
                    band_lower_bps: 500,
                    band_upper_bps: 500,
                    is_liquid_sink: false,
                    schemes: vec![SchemeRule {
                        isin: "INF_CORE_1".to_string(),
                        name: "Core Fund".to_string(),
                        weight_bps: 10_000,
                        band_lower_bps: 0,
                        band_upper_bps: 0,
                        tax_category: TaxCategory::EquityDomestic,
                        exit_load_days: 365,
                    }],
                },
                BucketConfig {
                    id: "gold".to_string(),
                    name: "Gold/Silver".to_string(),
                    color: "#E0AF68".to_string(),
                    role: BucketRole::Active,
                    target_bps: 2_000,
                    band_lower_bps: 250,
                    band_upper_bps: 500,
                    is_liquid_sink: false,
                    schemes: vec![SchemeRule {
                        isin: "INF_GOLD_1".to_string(),
                        name: "Gold FoF".to_string(),
                        weight_bps: 10_000,
                        band_lower_bps: 0,
                        band_upper_bps: 0,
                        tax_category: TaxCategory::GoldSilverFof,
                        exit_load_days: 15,
                    }],
                },
                BucketConfig {
                    id: "liquid".to_string(),
                    name: "Arbitrage".to_string(),
                    color: "#73DAC6".to_string(),
                    role: BucketRole::Active,
                    target_bps: 2_000,
                    band_lower_bps: 250,
                    band_upper_bps: 250,
                    is_liquid_sink: true,
                    schemes: vec![],
                },
                BucketConfig {
                    id: "legacy".to_string(),
                    name: "Legacy".to_string(),
                    color: "#888888".to_string(),
                    role: BucketRole::LegacyPhaseOut,
                    target_bps: 0,
                    band_lower_bps: 0,
                    band_upper_bps: 0,
                    is_liquid_sink: false,
                    schemes: vec![SchemeRule {
                        isin: "INF_LEG_1".to_string(),
                        name: "Old Legacy".to_string(),
                        weight_bps: 10_000,
                        band_lower_bps: 0,
                        band_upper_bps: 0,
                        tax_category: TaxCategory::EquityDomestic,
                        exit_load_days: 0,
                    }],
                },
            ],
            triggers: crate::policy::RebalanceTriggers::default(),
        }
    }

    #[test]
    fn tax_drag_includes_four_percent_cess() {
        // ₹1,00,000 taxable equity LTCG @ 12.5% * 1.04 = ₹13,000.00 (1_300_000 paise).
        assert_eq!(
            compute_tax_drag_paise(10_000_000, true, TaxCategory::EquityDomestic),
            1_300_000
        );
        // ₹1,00,000 equity STCG @ 20.0% * 1.04 = ₹20,800.00 (2_080_000 paise).
        assert_eq!(
            compute_tax_drag_paise(10_000_000, false, TaxCategory::EquityDomestic),
            2_080_000
        );
    }

    #[test]
    fn waterfall_liquidates_legacy_first_and_respects_exit_load() {
        let policy = test_policy();
        let summary = FifoTaxSummary {
            tax_jurisdiction: crate::policy::TaxJurisdiction::In,
            as_of_date: "2026-12-27".to_string(),
            open_lots: vec![
                OpenTaxLot {
                    folio_no: "F1".to_string(),
                    isin: "INF_LEG_1".to_string(),
                    acquired_date: "2023-01-01".to_string(),
                    units_micros: 1_000_000,
                    cost_basis_paise: 1_000_000,
                    current_value_paise: Some(3_000_000),
                    unrealized_gain_paise: Some(2_000_000),
                    holding_days: 1000,
                    is_ltcg: true,
                    harvest_eligible: true,
                },
                OpenTaxLot {
                    folio_no: "F2".to_string(),
                    isin: "INF_CORE_1".to_string(),
                    acquired_date: "2026-09-01".to_string(),
                    units_micros: 1_000_000,
                    cost_basis_paise: 5_000_000,
                    current_value_paise: Some(5_500_000),
                    unrealized_gain_paise: Some(500_000),
                    holding_days: 100, // inside 365d exit load
                    is_ltcg: false,
                    harvest_eligible: false,
                },
            ],
            realized_ltcg_paise: 0,
            realized_non_112a_ltcg_paise: 0,
            realized_stcg_paise: 0,
            realized_dividend_paise: 0,
            unmapped_isins: vec![],
            missing_nav_isins: vec![],
            reconciliation_errors: vec![],
            net_stcg_paise: 0,
            net_112a_ltcg_paise: 0,
            net_non_112a_ltcg_paise: 0,
            unabsorbed_stcl_paise: 0,
            unabsorbed_ltcl_paise: 0,
            exemption_limit_paise: 12_500_000,
            exemption_used_paise: 0,
            exemption_remaining_paise: 12_500_000,
            total_invested_paise: 6_000_000,
            total_current_value_paise: 8_500_000,
            xirr_bps: None,
        };

        let wf = build_trim_waterfall(&policy, &summary, 4_000_000, false, true);
        assert_eq!(wf.steps.len(), 1);
        assert_eq!(wf.steps[0].tier, WaterfallTier::LegacyPhaseOut);
        assert_eq!(wf.satisfied_amount_paise, 3_000_000);
        assert_eq!(wf.deferred_amount_paise, 1_000_000);
        assert_eq!(wf.total_tax_drag_paise, 0);
        assert!(wf.deferral_reason.unwrap().contains("exit load"));
    }

    #[test]
    fn route_trim_proceeds_fills_underweight_before_liquid_cap() {
        let mut policy = test_policy();
        policy.triggers.liquid_hard_cap_bps = 1_500; // 15% cap
        let rows = vec![
            BucketPlanRow {
                bucket_id: "core".to_string(),
                name: "Equity Core".to_string(),
                current_value_paise: 80_000_000,
                current_bps: 8_000,
                target_bps: 6_000,
                after_inflow_bps: 8_000,
                status: BucketStatus::Overweight,
                suggested_buy_paise: 0,
                suggested_sell_paise: 20_000_000,
            },
            BucketPlanRow {
                bucket_id: "gold".to_string(),
                name: "Gold/Silver".to_string(),
                current_value_paise: 10_000_000,
                current_bps: 1_000,
                target_bps: 2_000,
                after_inflow_bps: 1_000,
                status: BucketStatus::Underweight,
                suggested_buy_paise: 0,
                suggested_sell_paise: 0,
            },
            BucketPlanRow {
                bucket_id: "liquid".to_string(),
                name: "Arbitrage".to_string(),
                current_value_paise: 10_000_000,
                current_bps: 1_000,
                target_bps: 2_000,
                after_inflow_bps: 1_000,
                status: BucketStatus::Underweight,
                suggested_buy_paise: 0,
                suggested_sell_paise: 0,
            },
        ];

        // Corpus 10L; trim 2L; liquid cap 15% = 1.5L (only 0.5L headroom above 1L current).
        // Exact routeProceedsV24 behavior: 1L fills Gold, 0.5L fills Arbitrage to 15% cap,
        // and 0.5L stays as cash overflow (never breaches 15% cap).
        let (routes, left) = route_trim_proceeds(&policy, &rows, 100_000_000, 20_000_000);
        assert_eq!(routes.len(), 2);
        assert_eq!(routes[0].target_bucket_id, "gold");
        assert_eq!(routes[0].amount_paise, 10_000_000);
        assert_eq!(routes[1].target_bucket_id, "liquid");
        assert_eq!(routes[1].amount_paise, 5_000_000);
        assert_eq!(left, 5_000_000);
    }

    #[test]
    fn route_trim_proceeds_distributes_proportionally_when_pool_below_total_deficit() {
        let mut policy = test_policy();
        policy.triggers.liquid_hard_cap_bps = 1_500;
        let rows = vec![
            BucketPlanRow {
                bucket_id: "core".to_string(),
                name: "Equity Core".to_string(),
                current_value_paise: 60_000_000,
                current_bps: 6_000,
                target_bps: 6_000,
                after_inflow_bps: 6_000,
                status: BucketStatus::Balanced,
                suggested_buy_paise: 0,
                suggested_sell_paise: 0,
            },
            BucketPlanRow {
                bucket_id: "gold".to_string(),
                name: "Gold/Silver".to_string(),
                current_value_paise: 12_500_000, // 7.5L deficit vs 20% (20L)
                current_bps: 1_250,
                target_bps: 2_000,
                after_inflow_bps: 1_250,
                status: BucketStatus::Balanced,
                suggested_buy_paise: 0,
                suggested_sell_paise: 0,
            },
            BucketPlanRow {
                bucket_id: "liquid".to_string(),
                name: "Arbitrage".to_string(),
                current_value_paise: 17_500_000, // 2.5L deficit vs 20% (20L), but cap 15% = 0 headroom
                current_bps: 1_750,
                target_bps: 2_000,
                after_inflow_bps: 1_750,
                status: BucketStatus::Balanced,
                suggested_buy_paise: 0,
                suggested_sell_paise: 0,
            },
        ];

        // Pool 4L < total deficit 10L: Gold gets 4L * (7.5/10) = 3L; Arbitrage is already above
        // 15% cap (0 headroom), so remainder 1L sweeps to Gold -> Gold gets 4L, Arbitrage gets 0.
        let (routes, left) = route_trim_proceeds(&policy, &rows, 100_000_000, 4_000_000);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].target_bucket_id, "gold");
        assert_eq!(routes[0].amount_paise, 4_000_000);
        assert_eq!(left, 0);
    }

    #[test]
    fn waterfall_never_sells_underweight_bucket_or_double_sells_partial_lot() {
        let mut policy = test_policy();
        policy.triggers.taxable_trim_fraction_bps = 10_000; // no dampening so remaining hits tier 3
        let mut overweight = std::collections::HashSet::new();
        overweight.insert("core".to_string());

        let summary = FifoTaxSummary {
            tax_jurisdiction: TaxJurisdiction::In,
            as_of_date: "2026-12-27".to_string(),
            open_lots: vec![
                // Gold is NOT in `overweight` and must never be sold.
                OpenTaxLot {
                    folio_no: "F_GOLD".to_string(),
                    isin: "INF_GOLD_1".to_string(),
                    acquired_date: "2022-01-01".to_string(),
                    units_micros: 1_000_000,
                    cost_basis_paise: 1_000_000,
                    current_value_paise: Some(5_000_000),
                    unrealized_gain_paise: Some(4_000_000),
                    holding_days: 1500,
                    is_ltcg: true,
                    harvest_eligible: false,
                },
                // Core lot worth 4L with 2L gain; only 1.25L gain is exempt (half the lot).
                OpenTaxLot {
                    folio_no: "F_CORE".to_string(),
                    isin: "INF_CORE_1".to_string(),
                    acquired_date: "2022-01-01".to_string(),
                    units_micros: 2_000_000,
                    cost_basis_paise: 20_000_000,
                    current_value_paise: Some(40_000_000),
                    unrealized_gain_paise: Some(20_000_000),
                    holding_days: 1500,
                    is_ltcg: true,
                    harvest_eligible: true,
                },
            ],
            realized_ltcg_paise: 0,
            realized_non_112a_ltcg_paise: 0,
            realized_stcg_paise: 0,
            realized_dividend_paise: 0,
            unmapped_isins: vec![],
            missing_nav_isins: vec![],
            reconciliation_errors: vec![],
            net_stcg_paise: 0,
            net_112a_ltcg_paise: 0,
            net_non_112a_ltcg_paise: 0,
            unabsorbed_stcl_paise: 0,
            unabsorbed_ltcl_paise: 0,
            exemption_limit_paise: 12_500_000,
            exemption_used_paise: 0,
            exemption_remaining_paise: 12_500_000,
            total_invested_paise: 21_000_000,
            total_current_value_paise: 45_000_000,
            xirr_bps: None,
        };

        // Target 40L (entire Core lot).
        // Tier 2 (exempt) sells 25L (12.5L gain), Tier 3 (taxable) sells remaining 15L (7.5L gain).
        // Total sold must equal EXACTLY 40L (never double-sold) and Gold must never be touched.
        let wf = build_trim_waterfall_for_buckets(
            &policy,
            &summary,
            40_000_000,
            false,
            true,
            Some(&overweight.into_iter().map(|id| (id, 40_000_000)).collect()),
        );
        assert!(wf.steps.iter().all(|s| s.isin == "INF_CORE_1"));
        assert_eq!(wf.satisfied_amount_paise, 40_000_000);
        assert_eq!(wf.deferred_amount_paise, 0);
        let total_units: i64 = wf.steps.iter().map(|s| s.units_sold_micros).sum();
        assert_eq!(total_units, 2_000_000);
        assert_eq!(wf.ltcg_exemption_consumed_paise, 12_500_000);
    }

    #[test]
    fn waterfall_jurisdiction_none_yields_zero_tax_drag() {
        let mut policy = PolicyConfig {
            tax_jurisdiction: TaxJurisdiction::None,
            ..PolicyConfig::default()
        };
        policy.buckets[0].schemes.push(crate::policy::SchemeRule {
            isin: "INF000000001".to_string(),
            name: "Core Equity".to_string(),
            weight_bps: 10_000,
            band_lower_bps: 0,
            band_upper_bps: 0,
            tax_category: TaxCategory::EquityDomestic,
            exit_load_days: 0,
        });
        let summary = FifoTaxSummary {
            tax_jurisdiction: TaxJurisdiction::None,
            as_of_date: "2026-12-28".to_string(),
            open_lots: vec![crate::fifo::OpenTaxLot {
                folio_no: "F1".to_string(),
                isin: "INF000000001".to_string(),
                acquired_date: "2024-01-01".to_string(),
                units_micros: 10_000_000,
                cost_basis_paise: 10_000_000,
                current_value_paise: Some(20_000_000),
                unrealized_gain_paise: Some(10_000_000),
                holding_days: 1090,
                is_ltcg: true,
                harvest_eligible: false,
            }],
            realized_ltcg_paise: 0,
            realized_non_112a_ltcg_paise: 0,
            realized_stcg_paise: 0,
            realized_dividend_paise: 0,
            unmapped_isins: vec![],
            missing_nav_isins: vec![],
            reconciliation_errors: vec![],
            net_stcg_paise: 0,
            net_112a_ltcg_paise: 0,
            net_non_112a_ltcg_paise: 0,
            unabsorbed_stcl_paise: 0,
            unabsorbed_ltcl_paise: 0,
            exemption_limit_paise: 0,
            exemption_used_paise: 0,
            exemption_remaining_paise: 0,
            total_invested_paise: 10_000_000,
            total_current_value_paise: 20_000_000,
            xirr_bps: None,
        };
        let wf = build_trim_waterfall_for_buckets(&policy, &summary, 5_000_000, true, true, None);
        assert_eq!(wf.total_tax_drag_paise, 0);
        assert_eq!(wf.ltcg_exemption_consumed_paise, 0);
        assert!(wf.satisfied_amount_paise > 0);
    }

    fn base_summary(as_of_date: &str, open_lots: Vec<OpenTaxLot>) -> FifoTaxSummary {
        FifoTaxSummary {
            tax_jurisdiction: TaxJurisdiction::In,
            as_of_date: as_of_date.to_string(),
            open_lots,
            realized_ltcg_paise: 0,
            realized_non_112a_ltcg_paise: 0,
            realized_stcg_paise: 0,
            realized_dividend_paise: 0,
            unmapped_isins: vec![],
            missing_nav_isins: vec![],
            reconciliation_errors: vec![],
            net_stcg_paise: 0,
            net_112a_ltcg_paise: 0,
            net_non_112a_ltcg_paise: 0,
            unabsorbed_stcl_paise: 0,
            unabsorbed_ltcl_paise: 0,
            exemption_limit_paise: 12_500_000,
            exemption_used_paise: 0,
            exemption_remaining_paise: 12_500_000,
            total_invested_paise: 0,
            total_current_value_paise: 0,
            xirr_bps: None,
        }
    }

    #[test]
    fn tax_drag_pre_and_post_finance_act_2024_and_custom_slab() {
        // Zero and negative gains always yield 0 tax drag
        assert_eq!(
            compute_tax_drag_paise(0, true, TaxCategory::EquityDomestic),
            0
        );
        assert_eq!(
            compute_tax_drag_paise(-500_000, false, TaxCategory::EquityDomestic),
            0
        );
        // Pre-2024-07-23 equity LTCG: 10% * 1.04 = 10.4%
        assert_eq!(
            compute_tax_drag_paise_with_slab(
                10_000_000,
                true,
                TaxCategory::EquityDomestic,
                3_000,
                "2024-07-22"
            ),
            1_040_000
        );
        // Post-2024-07-23 equity LTCG: 12.5% * 1.04 = 13.0%
        assert_eq!(
            compute_tax_drag_paise_with_slab(
                10_000_000,
                true,
                TaxCategory::EquityDomestic,
                3_000,
                "2024-07-23"
            ),
            1_300_000
        );
        // Pre-2024-07-23 equity STCG: 15% * 1.04 = 15.6%
        assert_eq!(
            compute_tax_drag_paise_with_slab(
                10_000_000,
                false,
                TaxCategory::EquityDomestic,
                3_000,
                "2024-07-22"
            ),
            1_560_000
        );
        // Debt Sec 50AA uses marginal slab (20% * 1.04 = 20.8%) regardless of holding period
        assert_eq!(
            compute_tax_drag_paise_with_slab(
                10_000_000,
                true,
                TaxCategory::Debt50Aa,
                2_000,
                "2026-12-27"
            ),
            2_080_000
        );
        // Gold/Silver FoF LTCG = 12.5% * 1.04; STCG = configured slab (10% * 1.04)
        assert_eq!(
            compute_tax_drag_paise_with_slab(
                10_000_000,
                true,
                TaxCategory::GoldSilverFof,
                1_000,
                "2026-12-27"
            ),
            1_300_000
        );
        assert_eq!(
            compute_tax_drag_paise_with_slab(
                10_000_000,
                false,
                TaxCategory::GoldSilverFof,
                1_000,
                "2026-12-27"
            ),
            1_040_000
        );
    }

    #[test]
    fn plan_fresh_inflow_drift_modes_and_fresh_cash_priority() {
        let mut policy = test_policy();
        let vals = vec![
            BucketValuation {
                bucket_id: "core".to_string(),
                name: "Equity Core".to_string(),
                current_value_paise: 66_000_000, // 66% vs 60% target
            },
            BucketValuation {
                bucket_id: "gold".to_string(),
                name: "Gold/Silver".to_string(),
                current_value_paise: 17_000_000, // 17% vs 20% target
            },
            BucketValuation {
                bucket_id: "liquid".to_string(),
                name: "Arbitrage".to_string(),
                current_value_paise: 17_000_000, // 17% vs 20% target
            },
        ];

        // AbsoluteBand (±5% on Core, ±2.5% on Gold/Liquid) -> Core Overweight (66 > 65), Gold/Liquid Underweight (17 < 17.5)
        policy.triggers.mode = DriftMode::AbsoluteBand;
        let abs_plan = plan_fresh_inflow(&policy, &vals, 0).unwrap();
        assert_eq!(abs_plan.rows[0].status, BucketStatus::Overweight);
        assert_eq!(abs_plan.rows[1].status, BucketStatus::Underweight);
        assert_eq!(abs_plan.rows[2].status, BucketStatus::Underweight);
        assert!(abs_plan.rows[0].suggested_sell_paise > 0);

        // Fresh inflow of ₹10L into underweight buckets drops Core to 60% -> NO sell suggested!
        let cash_plan = plan_fresh_inflow(&policy, &vals, 10_000_000).unwrap();
        assert_eq!(cash_plan.rows[0].suggested_sell_paise, 0);
        assert_eq!(cash_plan.rows[1].suggested_buy_paise, 5_000_000);
        assert_eq!(cash_plan.rows[2].suggested_buy_paise, 5_000_000);

        // RelativeBand 25% on Gold (20% * 0.25 = ±5% -> [15%, 25%]) -> Gold (17%) is Balanced
        policy.triggers.mode = DriftMode::RelativeBand;
        policy.triggers.relative_band_bps = 2_500;
        let rel_plan = plan_fresh_inflow(&policy, &vals, 0).unwrap();
        assert_eq!(rel_plan.rows[1].status, BucketStatus::Balanced);
        assert_eq!(rel_plan.rows[0].status, BucketStatus::Balanced); // 60 * 0.25 = ±15% -> [45, 75]

        // Both with tight relative band (10%): Core tighter upper is min(65, 66) = 65% -> 66% Overweight;
        // Gold tighter lower is max(17.5, 18) = 18% -> 17% Underweight.
        policy.triggers.mode = DriftMode::Both;
        policy.triggers.relative_band_bps = 1_000;
        let both_plan = plan_fresh_inflow(&policy, &vals, 0).unwrap();
        assert_eq!(both_plan.rows[0].status, BucketStatus::Overweight);
        assert_eq!(both_plan.rows[1].status, BucketStatus::Underweight);
    }

    #[test]
    fn plan_fresh_inflow_zero_corpus_balanced_dust_and_overflow() {
        let policy = test_policy();
        // Zero corpus routes proportionally by target_bps
        let empty = plan_fresh_inflow(&policy, &[], 10_000_000).unwrap();
        assert_eq!(empty.active_corpus_paise, 0);
        assert_eq!(empty.rows[0].suggested_buy_paise, 6_000_000);
        assert_eq!(empty.rows[1].suggested_buy_paise, 2_000_000);
        assert_eq!(empty.rows[2].suggested_buy_paise, 2_000_000);

        // Dust inflow below min_trade_paise stays unallocated
        let dust = plan_fresh_inflow(&policy, &[], 50_000).unwrap();
        assert_eq!(dust.unallocated_cash_paise, 50_000);
        assert!(dust.rows.iter().all(|r| r.suggested_buy_paise == 0));

        // Legacy bucket passed in valuations is excluded from active_corpus
        let with_legacy = vec![
            BucketValuation {
                bucket_id: "core".to_string(),
                name: "Equity Core".to_string(),
                current_value_paise: 60_000_000,
            },
            BucketValuation {
                bucket_id: "gold".to_string(),
                name: "Gold/Silver".to_string(),
                current_value_paise: 20_000_000,
            },
            BucketValuation {
                bucket_id: "liquid".to_string(),
                name: "Arbitrage".to_string(),
                current_value_paise: 20_000_000,
            },
            BucketValuation {
                bucket_id: "legacy".to_string(),
                name: "Legacy".to_string(),
                current_value_paise: 99_000_000,
            },
        ];
        let bal = plan_fresh_inflow(&policy, &with_legacy, 10_000_000).unwrap();
        assert_eq!(bal.active_corpus_paise, 100_000_000);
        assert!(bal.verdict.starts_with("Balanced"));

        // Overflow guard rejects i64::MAX + inflow
        let huge = vec![BucketValuation {
            bucket_id: "core".to_string(),
            name: "Equity Core".to_string(),
            current_value_paise: i64::MAX,
        }];
        assert!(plan_fresh_inflow(&policy, &huge, 100_000).is_err());
    }

    #[test]
    fn waterfall_allow_taxable_false_dampening_and_urgent_stcg() {
        let mut policy = test_policy();
        policy.triggers.taxable_trim_fraction_bps = 5_000; // 50% dampening on taxable trims
        let mut summary = base_summary(
            "2026-12-27",
            vec![
                OpenTaxLot {
                    folio_no: "F1".to_string(),
                    isin: "INF_CORE_1".to_string(),
                    acquired_date: "2022-01-01".to_string(),
                    units_micros: 1_000_000,
                    cost_basis_paise: 10_000_000,
                    current_value_paise: Some(30_000_000),
                    unrealized_gain_paise: Some(20_000_000),
                    holding_days: 1500,
                    is_ltcg: true,
                    harvest_eligible: false,
                },
                OpenTaxLot {
                    folio_no: "F2".to_string(),
                    isin: "INF_CORE_1".to_string(),
                    acquired_date: "2026-11-01".to_string(),
                    units_micros: 1_000_000,
                    cost_basis_paise: 5_000_000,
                    current_value_paise: Some(6_000_000),
                    unrealized_gain_paise: Some(1_000_000),
                    holding_days: 50,
                    is_ltcg: false,
                    harvest_eligible: false,
                },
            ],
        );
        summary.exemption_remaining_paise = 0;

        // allow_taxable = false -> defers everything with ₹0 tax budget reason
        let zero_tax = build_trim_waterfall(&policy, &summary, 10_000_000, false, false);
        assert_eq!(zero_tax.satisfied_amount_paise, 0);
        assert_eq!(zero_tax.deferred_amount_paise, 10_000_000);
        assert!(zero_tax.deferral_reason.unwrap().contains("tax budget"));

        // Non-urgent taxable trim dampened to 50% (50L out of 100L)
        let damp = build_trim_waterfall(&policy, &summary, 10_000_000, false, true);
        assert_eq!(damp.satisfied_amount_paise, 5_000_000);
        assert_eq!(damp.deferred_amount_paise, 5_000_000);
        assert!(damp.deferral_reason.unwrap().contains("dampening"));

        // Urgent trim bypasses dampening, exit load, and reaches STCG tier after LTCG exhausted
        let urg = build_trim_waterfall(&policy, &summary, 33_000_000, true, true);
        assert_eq!(urg.satisfied_amount_paise, 33_000_000);
        assert_eq!(urg.deferred_amount_paise, 0);
        assert!(
            urg.steps
                .iter()
                .any(|s| s.tier == WaterfallTier::StcgUrgent)
        );
        assert!(urg.total_tax_drag_paise > 0);
    }

    #[test]
    fn waterfall_skips_reconciliation_errors_and_prefers_lower_gain_ratio() {
        let mut policy = test_policy();
        policy.triggers.taxable_trim_fraction_bps = 10_000;
        let mut summary = base_summary(
            "2026-12-27",
            vec![
                // Broken reconciliation lot must never be sold
                OpenTaxLot {
                    folio_no: "F_BAD".to_string(),
                    isin: "INF_CORE_1".to_string(),
                    acquired_date: "2020-01-01".to_string(),
                    units_micros: 1_000_000,
                    cost_basis_paise: 1_000_000,
                    current_value_paise: Some(10_000_000),
                    unrealized_gain_paise: Some(9_000_000),
                    holding_days: 2000,
                    is_ltcg: true,
                    harvest_eligible: false,
                },
                // High gain ratio (80% gain)
                OpenTaxLot {
                    folio_no: "F_HI".to_string(),
                    isin: "INF_CORE_1".to_string(),
                    acquired_date: "2021-01-01".to_string(),
                    units_micros: 1_000_000,
                    cost_basis_paise: 2_000_000,
                    current_value_paise: Some(10_000_000),
                    unrealized_gain_paise: Some(8_000_000),
                    holding_days: 1800,
                    is_ltcg: true,
                    harvest_eligible: false,
                },
                // Low gain ratio (20% gain) -> must be picked first in Tier 3
                OpenTaxLot {
                    folio_no: "F_LO".to_string(),
                    isin: "INF_CORE_1".to_string(),
                    acquired_date: "2022-01-01".to_string(),
                    units_micros: 1_000_000,
                    cost_basis_paise: 8_000_000,
                    current_value_paise: Some(10_000_000),
                    unrealized_gain_paise: Some(2_000_000),
                    holding_days: 1500,
                    is_ltcg: true,
                    harvest_eligible: false,
                },
            ],
        );
        summary.exemption_remaining_paise = 0;
        summary.reconciliation_errors.push(
            "Sell exceeds holdings for INF_CORE_1 (folio 'F_BAD') on 2026-01-01.".to_string(),
        );

        let wf = build_trim_waterfall(&policy, &summary, 5_000_000, false, true);
        assert_eq!(wf.steps.len(), 1);
        assert_eq!(wf.steps[0].folio_no, "F_LO");
        assert!(wf.steps.iter().all(|s| s.folio_no != "F_BAD"));
    }

    #[test]
    fn route_trim_proceeds_dust_and_zero_corpus_overflow() {
        let policy = test_policy();
        let (routes, overflow) = route_trim_proceeds(&policy, &[], 100_000_000, 50_000);
        assert!(routes.is_empty());
        assert_eq!(overflow, 50_000);

        let (routes2, overflow2) = route_trim_proceeds(&policy, &[], 0, 5_000_000);
        assert!(routes2.is_empty());
        assert_eq!(overflow2, 5_000_000);
    }
}

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::fifo::{FifoTaxSummary, OpenTaxLot};
use crate::models::BucketValuation;
use crate::policy::{BPS_TOTAL, BucketRole, PolicyConfig, TaxCategory};

/// Finance Act (No. 2) 2024 statutory rates in basis points + mandatory 4% cess.
pub const EQUITY_LTCG_BASE_BPS: i128 = 1_250; // 12.5%
pub const EQUITY_STCG_BASE_BPS: i128 = 2_000; // 20.0%
pub const FOF_LTCG_BASE_BPS: i128 = 1_250; // 12.5% (>24m, no Sec 112A exemption)
pub const SLAB_RATE_BASE_BPS: i128 = 3_000; // 30.0% (Sec 50AA debt / <24m FoF)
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
}

/// Computes tax drag in integer paise including 4% Health & Education Cess.
pub fn compute_tax_drag_paise(
    taxable_gain_paise: i64,
    is_ltcg: bool,
    category: TaxCategory,
) -> i64 {
    if taxable_gain_paise <= 0 {
        return 0;
    }
    let base_bps = match (category, is_ltcg) {
        (TaxCategory::EquityDomestic, true) => EQUITY_LTCG_BASE_BPS,
        (TaxCategory::EquityDomestic, false) => EQUITY_STCG_BASE_BPS,
        (TaxCategory::Debt50Aa, _) => SLAB_RATE_BASE_BPS,
        (_, true) => FOF_LTCG_BASE_BPS,
        (_, false) => SLAB_RATE_BASE_BPS,
    };
    let raw = (taxable_gain_paise as i128) * base_bps * CESS_MULTIPLIER_BPS;
    (raw / (BPS_TOTAL as i128 * BPS_TOTAL as i128)) as i64
}

/// Strict RTA FIFO v3.0 4-tier tax-aware trim waterfall:
///   Step 0: Legacy phase-out lots (never stalled at Sec 112A cap)
///   Tier 1: Loss-harvest lots (guarded by `harmful_loss_harvest_guard`)
///   Tier 2: Equity LTCG within remaining Sec 112A exemption (₹0 tax)
///   Tier 3: Taxable LTCG beyond exemption (dampened by `taxable_trim_fraction_bps`)
///   Tier 4: STCG only when `urgent` is true
/// Respects `exit_load_days` on non-urgent trims and consumes strictly FIFO per `(folio_no, isin)`.
pub fn build_trim_waterfall(
    policy: &PolicyConfig,
    summary: &FifoTaxSummary,
    target_trim_paise: i64,
    urgent: bool,
    allow_taxable: bool,
) -> WaterfallResult {
    let mut remaining = target_trim_paise.max(0);
    let mut exemption_left = summary.exemption_remaining_paise.max(0);
    let initial_exemption = exemption_left;
    let mut total_tax_drag: i64 = 0;
    let mut satisfied: i64 = 0;
    let mut steps: Vec<WaterfallStep> = Vec::new();
    let mut skipped_exit_load = false;

    let mut role_by_isin: HashMap<&str, BucketRole> = HashMap::new();
    let mut cat_by_isin: HashMap<&str, TaxCategory> = HashMap::new();
    let mut exit_load_by_isin: HashMap<&str, u16> = HashMap::new();
    for b in &policy.buckets {
        for s in &b.schemes {
            role_by_isin.insert(s.isin.as_str(), b.role);
            cat_by_isin.insert(s.isin.as_str(), s.tax_category);
            exit_load_by_isin.insert(s.isin.as_str(), s.exit_load_days);
        }
    }

    // Group open lots strictly FIFO per (folio_no, isin).
    let mut fifo_queues: BTreeMap<(String, String), Vec<&OpenTaxLot>> = BTreeMap::new();
    for lot in &summary.open_lots {
        if lot.current_value_paise.unwrap_or(0) <= 0 || lot.units_micros <= 0 {
            continue;
        }
        fifo_queues
            .entry((lot.folio_no.clone(), lot.isin.clone()))
            .or_default()
            .push(lot);
    }
    for lots in fifo_queues.values_mut() {
        lots.sort_by(|a, b| a.acquired_date.cmp(&b.acquired_date));
    }

    // Track consumed lot indices per queue so we never skip an older FIFO lot.
    let mut next_idx: HashMap<(String, String), usize> = HashMap::new();

    let has_taxable_gains = summary.realized_stcg_paise > 0
        || summary.realized_ltcg_paise > summary.exemption_limit_paise;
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

        // Apply v3.0 taxable-trim dampening as a cap for the taxable tier without
        // mutating the true unmet `remaining` balance (keeps target == satisfied + deferred).
        let mut tier_budget = remaining;
        if tier == WaterfallTier::LtcgBeyondExemption && dampen_bps < i128::from(BPS_TOTAL) {
            let dampened = ((remaining as i128) * dampen_bps / i128::from(BPS_TOTAL)) as i64;
            if dampened < policy.triggers.min_trade_paise {
                continue;
            }
            tier_budget = dampened;
        }

        let keys: Vec<(String, String)> = fifo_queues.keys().cloned().collect();
        for key in keys {
            if tier_budget <= 0 {
                break;
            }
            let role = role_by_isin
                .get(key.1.as_str())
                .copied()
                .unwrap_or(BucketRole::Excluded);
            let category = cat_by_isin
                .get(key.1.as_str())
                .copied()
                .unwrap_or(TaxCategory::Unmapped);
            let required_exit_days = exit_load_by_isin.get(key.1.as_str()).copied().unwrap_or(0);

            if role == BucketRole::Excluded {
                continue;
            }

            let queue = &fifo_queues[&key];
            loop {
                if tier_budget <= 0 {
                    break;
                }
                let idx = next_idx.get(&key).copied().unwrap_or(0);
                let Some(lot) = queue.get(idx) else {
                    break;
                };
                if !urgent && lot.holding_days < i64::from(required_exit_days) {
                    skipped_exit_load = true;
                    break;
                }

                let cur_val = lot.current_value_paise.unwrap_or(0);
                let gain = lot.unrealized_gain_paise.unwrap_or(0);
                let is_legacy = role == BucketRole::LegacyPhaseOut;

                let matches_tier = match tier {
                    WaterfallTier::LegacyPhaseOut => is_legacy && (lot.is_ltcg || gain <= 0),
                    WaterfallTier::LossHarvest => !is_legacy && gain < 0,
                    WaterfallTier::LtcgWithinExemption => {
                        !is_legacy
                            && category == TaxCategory::EquityDomestic
                            && lot.is_ltcg
                            && gain >= 0
                            && exemption_left > 0
                    }
                    WaterfallTier::LtcgBeyondExemption => !is_legacy && lot.is_ltcg && gain > 0,
                    WaterfallTier::StcgUrgent => !is_legacy && !lot.is_ltcg,
                };
                if !matches_tier {
                    break;
                }

                let mut take_val = cur_val.min(tier_budget);
                // Inside exemption tier, cap slice so it doesn't spill into taxable gains.
                if tier == WaterfallTier::LtcgWithinExemption && gain > exemption_left && gain > 0 {
                    take_val = ((cur_val as i128) * (exemption_left as i128) / (gain as i128))
                        .min(take_val as i128) as i64;
                }
                if take_val <= 0 {
                    break;
                }

                let units_sold = if cur_val > 0 {
                    ((lot.units_micros as i128) * (take_val as i128) / (cur_val as i128)) as i64
                } else {
                    0
                };
                let gain_slice = if cur_val > 0 {
                    ((gain as i128) * (take_val as i128) / (cur_val as i128)) as i64
                } else {
                    0
                };

                let (exemption_applied, taxable_amount, tax_drag) =
                    if category == TaxCategory::EquityDomestic && lot.is_ltcg && gain_slice > 0 {
                        let applied = gain_slice.min(exemption_left);
                        exemption_left -= applied;
                        let taxable = (gain_slice - applied).max(0);
                        (applied, taxable, compute_tax_drag_paise(taxable, true, category))
                    } else if gain_slice > 0 {
                        (0, gain_slice, compute_tax_drag_paise(gain_slice, lot.is_ltcg, category))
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

                satisfied += take_val;
                remaining -= take_val;
                tier_budget -= take_val;
                total_tax_drag += tax_drag;

                // Only advance FIFO pointer when the whole lot is consumed.
                if take_val >= cur_val {
                    next_idx.insert(key.clone(), idx + 1);
                } else {
                    break;
                }
            }
        }
    }

    let deferral_reason = if remaining > 0 {
        if skipped_exit_load && !urgent {
            Some("Deferred remaining trim to avoid AMC exit load on recent FIFO lots.".to_string())
        } else if !allow_taxable {
            Some("Deferred remaining trim to stay within ₹0 tax budget.".to_string())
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
        if liq {
            liquid_idx = Some(i);
            max_liquid_headroom = (liquid_cap_val - row.current_value_paise).max(0);
        }
        let target_val = ((active_corpus_paise as i128) * i128::from(row.target_bps)
            / i128::from(BPS_TOTAL)) as i64;
        let def = (target_val - row.current_value_paise).max(0);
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
        .try_fold(inflow, |acc, v| acc.checked_add(v.current_value_paise.max(0)))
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
                let share = ((inflow as i128) * (b.target_bps as i128) / (BPS_TOTAL as i128)) as i64;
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

        if remaining >= min_trade
            && let Some((idx, _)) = deficits.iter().enumerate().max_by_key(|(_, d)| *d)
        {
            buys[idx] += remaining;
            remaining = 0;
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

        let lower = b.target_bps.saturating_sub(b.band_lower_bps);
        let upper = b.target_bps.saturating_add(b.band_upper_bps);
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

    let (trim_routes, _trim_cash_left) =
        route_trim_proceeds(policy, &rows, active_corpus, total_trim);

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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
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
            realized_stcg_paise: 0,
            realized_dividend_paise: 0,
            unmapped_isins: vec![],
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
}

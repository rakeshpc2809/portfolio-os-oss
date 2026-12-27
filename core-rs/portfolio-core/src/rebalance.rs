use serde::{Deserialize, Serialize};

use crate::models::BucketValuation;
use crate::policy::{BPS_TOTAL, BucketRole, PolicyConfig};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BucketStatus {
    Underweight,
    Balanced,
    Overweight,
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
    /// Optional safe-trim suggestion when a bucket breaches its upper ceiling.
    pub suggested_sell_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RebalancePlan {
    pub active_corpus_paise: i64,
    pub inflow_paise: i64,
    pub unallocated_cash_paise: i64,
    pub verdict: String,
    pub rows: Vec<BucketPlanRow>,
}

/// Pure, deterministic integer-math water-filling fresh-inflow router.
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
        let target_val = ((post_corpus as i128) * (b.target_bps as i128) / (BPS_TOTAL as i128)) as i64;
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
            // All buckets already at or above target; split proportionally by target weights.
            for (i, b) in active_buckets.iter().enumerate() {
                let share = ((inflow as i128) * (b.target_bps as i128) / (BPS_TOTAL as i128)) as i64;
                buys[i] = share;
                remaining -= share;
            }
        }

        // Apply dust filter: suppress micro-orders below `min_trade_paise` and keep in unallocated cash.
        let min_trade = policy.triggers.min_trade_paise;
        for buy in &mut buys {
            if *buy > 0 && *buy < min_trade {
                remaining += *buy;
                *buy = 0;
            }
        }

        // If the remaining dust is >= min_trade, route it to the largest underweight bucket.
        if remaining >= min_trade
            && let Some((idx, _)) = deficits.iter().enumerate().max_by_key(|(_, d)| *d)
        {
            buys[idx] += remaining;
            remaining = 0;
        }
    }

    let mut rows = Vec::with_capacity(active_buckets.len());
    let mut needs_attention: Vec<&str> = Vec::new();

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
        let suggested_sell_paise = if status == BucketStatus::Overweight
            && post_corpus > 0
            && after_bps > upper
        {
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

    let verdict = if active_corpus == 0 {
        "Add transactions or try Demo Mode to see your rebalance plan.".to_string()
    } else if needs_attention.is_empty() {
        "Balanced — all active buckets are inside their safe bands.".to_string()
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
    })
}

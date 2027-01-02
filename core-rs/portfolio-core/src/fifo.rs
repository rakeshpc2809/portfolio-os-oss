use std::collections::{BTreeMap, HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::csv_import::ParsedTx;
use crate::policy::{TaxCategory, TaxJurisdiction};

/// Statutory Section 112A annual equity LTCG exemption in integer paise.
/// Finance Act (No. 2) 2024 raised this from ₹1,00,000 (FY23-24 & earlier) to ₹1,25,000 (FY24-25+).
pub const SECTION_112A_EXEMPTION_PAISE: i64 = 12_500_000;
pub const SECTION_112A_EXEMPTION_PRE_FY25_PAISE: i64 = 10_000_000;
pub const FINANCE_ACT_2024_CUTOFF_DATE: &str = "2024-07-23";

/// Output of Section 70 intra-head and asymmetric cross-head loss set-off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section70Result {
    pub net_stcg_paise: i64,
    pub net_112a_ltcg_paise: i64,
    pub net_non_112a_ltcg_paise: i64,
    pub unabsorbed_stcl_paise: i64,
    pub unabsorbed_ltcl_paise: i64,
}

/// Applies Indian Income Tax Act Section 70 loss set-off rules:
/// 1. Intra-head netting: STCL offsets STCG; LTCL offsets LTCG (non-112A and 112A).
/// 2. Asymmetric cross-head: unabsorbed STCL offsets taxable non-112A LTCG first,
///    then 112A LTCG *before* consuming Section 112A exemption.
/// 3. LTCL can NEVER offset STCG.
pub fn apply_section_70_set_off(
    realized_stcg_paise: i64,
    realized_112a_ltcg_paise: i64,
    realized_non_112a_ltcg_paise: i64,
) -> Section70Result {
    // 1. Intra-head STCG / STCL
    let mut net_stcg = realized_stcg_paise.max(0);
    let mut stcl = (-realized_stcg_paise).max(0);
    let _ = net_stcg; // Already netted in `realized_stcg_paise`

    // 1b. Intra-head LTCG / LTCL across 112A and non-112A buckets
    let mut pos_112a = realized_112a_ltcg_paise.max(0);
    let mut pos_non_112a = realized_non_112a_ltcg_paise.max(0);
    let mut ltcl = (-realized_112a_ltcg_paise).max(0) + (-realized_non_112a_ltcg_paise).max(0);

    // Offset taxable non-112A LTCG first, then 112A LTCG.
    let offset_non = ltcl.min(pos_non_112a);
    pos_non_112a -= offset_non;
    ltcl -= offset_non;

    let offset_112a = ltcl.min(pos_112a);
    pos_112a -= offset_112a;
    ltcl -= offset_112a;

    // 2. Asymmetric cross-head: unabsorbed STCL offsets non-112A LTCG first, then 112A LTCG.
    let stcl_to_non = stcl.min(pos_non_112a);
    pos_non_112a -= stcl_to_non;
    stcl -= stcl_to_non;

    let stcl_to_112a = stcl.min(pos_112a);
    pos_112a -= stcl_to_112a;
    stcl -= stcl_to_112a;

    net_stcg = net_stcg.max(0);

    Section70Result {
        net_stcg_paise: net_stcg,
        net_112a_ltcg_paise: pos_112a,
        net_non_112a_ltcg_paise: pos_non_112a,
        unabsorbed_stcl_paise: stcl,
        unabsorbed_ltcl_paise: ltcl,
    }
}

/// Parse `YYYY-MM-DD` to compact `YYYYMMDD` integer (zero heap allocations).
fn iso_to_yyyymmdd(s: &str) -> Option<i32> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: i32 = s[5..7].parse().ok()?;
    let d: i32 = s[8..10].parse().ok()?;
    Some(y * 10_000 + m * 100 + d)
}

/// Converts current IST (UTC+05:30) epoch seconds to `YYYY-MM-DD`.
pub fn today_ist_iso() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + 19_800; // IST = UTC + 5h30m
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Long-term holding-period rule by asset tax category (integer `YYYYMMDD`, zero alloc, leap-safe).
/// - `EquityDomestic`: held MORE than 12 calendar months (Section 112A).
/// - `Debt50Aa` bought from `2023-04-01`: never long-term (taxed at slab rate).
/// - `Debt50Aa` bought before `2023-04-01`: MORE than 36 calendar months if sold before
///   `2024-07-23` (Finance Act (No. 2) 2024), else MORE than 24 calendar months.
/// - `GoldSilverFof`, `OverseasFof`, `HybridMid`, `Custom`, `Unmapped`:
///   conservatively require MORE than 24 calendar months (never silently grant 12m equity LTCG).
fn is_long_term(acquired: &str, sold: &str, category: TaxCategory) -> bool {
    if category == TaxCategory::Debt50Aa && acquired >= "2023-04-01" {
        return false;
    }
    let add_years: i32 = match category {
        TaxCategory::EquityDomestic => 10_000,
        TaxCategory::Debt50Aa if sold < FINANCE_ACT_2024_CUTOFF_DATE => 30_000,
        TaxCategory::Debt50Aa
        | TaxCategory::GoldSilverFof
        | TaxCategory::OverseasFof
        | TaxCategory::HybridMid
        | TaxCategory::Custom
        | TaxCategory::Unmapped => 20_000,
    };
    match (iso_to_yyyymmdd(acquired), iso_to_yyyymmdd(sold)) {
        (Some(acq), Some(s)) => s > acq + add_years,
        _ => false,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpenTaxLot {
    pub folio_no: String,
    pub isin: String,
    pub acquired_date: String,
    pub units_micros: i64,
    pub cost_basis_paise: i64,
    pub current_value_paise: Option<i64>,
    pub unrealized_gain_paise: Option<i64>,
    pub holding_days: i64,
    pub is_ltcg: bool,
    pub harvest_eligible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FifoTaxSummary {
    pub tax_jurisdiction: TaxJurisdiction,
    pub as_of_date: String,
    pub open_lots: Vec<OpenTaxLot>,
    pub realized_ltcg_paise: i64,
    #[serde(default)]
    pub realized_non_112a_ltcg_paise: i64,
    pub realized_stcg_paise: i64,
    pub realized_dividend_paise: i64,
    pub unmapped_isins: Vec<String>,
    #[serde(default)]
    pub missing_nav_isins: Vec<String>,
    #[serde(default)]
    pub reconciliation_errors: Vec<String>,
    #[serde(default)]
    pub net_stcg_paise: i64,
    #[serde(default)]
    pub net_112a_ltcg_paise: i64,
    #[serde(default)]
    pub net_non_112a_ltcg_paise: i64,
    #[serde(default)]
    pub unabsorbed_stcl_paise: i64,
    #[serde(default)]
    pub unabsorbed_ltcl_paise: i64,
    pub exemption_limit_paise: i64,
    pub exemption_used_paise: i64,
    pub exemption_remaining_paise: i64,
    #[serde(default)]
    pub total_invested_paise: i64,
    #[serde(default)]
    pub total_current_value_paise: i64,
    /// Annualized XIRR across all cashflows (buys, sells, dividends) + open-lot terminal value,
    /// expressed in basis points (e.g. 162 = 1.62%). `None` if insufficient cashflows.
    #[serde(default)]
    pub xirr_bps: Option<i32>,
}

/// Computes annualized XIRR (as a decimal fraction, e.g. 0.125 = 12.5%) via Newton-Raphson
/// with safe bisection fallback. Cashflows are `(days_from_start, signed_amount_paise)`.
fn compute_xirr_fraction(cashflows: &[(i64, i64)]) -> Option<f64> {
    if cashflows.len() < 2 {
        return None;
    }
    let has_pos = cashflows.iter().any(|&(_, a)| a > 0);
    let has_neg = cashflows.iter().any(|&(_, a)| a < 0);
    if !has_pos || !has_neg {
        return None;
    }
    let t0 = cashflows.iter().map(|&(d, _)| d).min()?;
    let max_days = cashflows.iter().map(|&(d, _)| d - t0).max()?;
    if max_days <= 0 {
        return None;
    }

    let terms: Vec<(f64, f64)> = cashflows
        .iter()
        .map(|&(d, amt)| ((d - t0) as f64 / 365.0, amt as f64))
        .collect();

    let npv = |rate: f64| -> f64 {
        let base = 1.0 + rate;
        terms
            .iter()
            .map(|&(years, amt)| amt * base.powf(-years))
            .sum()
    };
    let npv_and_deriv = |rate: f64| -> (f64, f64) {
        let base = 1.0 + rate;
        let mut f = 0.0_f64;
        let mut df = 0.0_f64;
        for &(years, amt) in &terms {
            let disc = base.powf(-years);
            f += amt * disc;
            df -= years * amt * disc / base;
        }
        (f, df)
    };

    let mut r = 0.10_f64;
    for _ in 0..50 {
        let (f, df) = npv_and_deriv(r);
        if f.abs() < 1e-4 {
            return r.is_finite().then_some(r);
        }
        if df.abs() < 1e-12 || !df.is_finite() {
            break;
        }
        let next = r - f / df;
        if next <= -0.99 || next > 10.0 || !next.is_finite() {
            break;
        }
        if (next - r).abs() < 1e-7 {
            return Some(next);
        }
        r = next;
    }

    // Bisection fallback over [-90%, +500%].
    let mut lo = -0.90_f64;
    let mut hi = 5.0_f64;
    let mut f_lo = npv(lo);
    let f_hi = npv(hi);
    if !f_lo.is_finite() || !f_hi.is_finite() || f_lo * f_hi > 0.0 {
        return None;
    }
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        let f_mid = npv(mid);
        if f_mid.abs() < 1e-4 || (hi - lo).abs() < 1e-7 {
            return Some(mid);
        }
        if f_lo * f_mid <= 0.0 {
            hi = mid;
        } else {
            lo = mid;
            f_lo = f_mid;
        }
    }
    Some(0.5 * (lo + hi))
}

#[derive(Debug, Clone)]
struct Lot {
    acquired_date: String,
    units_micros: i64,
    cost_basis_paise: i64,
}

/// Converts a civil date (YYYY-MM-DD) to days since Unix epoch (Howard Hinnant's algorithm).
fn days_from_civil(iso_date: &str) -> Option<i64> {
    let mut parts = iso_date.trim().split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as u64;
    Some(era * 146_097 + doe as i64 - 719_468)
}

pub(crate) fn days_between_iso(from: &str, to: &str) -> i64 {
    match (days_from_civil(from), days_from_civil(to)) {
        (Some(a), Some(b)) => (b - a).max(0),
        _ => 0,
    }
}

/// Returns the active Indian Financial Year `(start_iso, end_iso)` containing `iso_date`.
/// Example: `"2026-12-27"` -> `("2026-04-01", "2027-03-31")`; `"2026-02-15"` -> `("2025-04-01", "2026-03-31")`.
pub fn active_indian_fy_bounds(iso_date: &str) -> Result<(String, String), String> {
    if !crate::csv_import::is_iso_date(iso_date.trim()) {
        return Err(format!(
            "Invalid ISO date '{iso_date}' (expected valid YYYY-MM-DD)."
        ));
    }
    let mut parts = iso_date.trim().split('-');
    let y: i64 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("Invalid ISO date '{iso_date}' (expected YYYY-MM-DD)."))?;
    let m: u8 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("Invalid ISO date '{iso_date}' (expected YYYY-MM-DD)."))?;
    let start_year = if m >= 4 { y } else { y - 1 };
    Ok((
        format!("{start_year}-04-01"),
        format!("{}-03-31", start_year + 1),
    ))
}

fn tx_type_sort_rank(tx_type: &str) -> u8 {
    match tx_type {
        "BUY" => 0,
        "DIVIDEND" => 1,
        "SELL" => 2,
        _ => 3,
    }
}

/// Computes strict Section 45(2A) FIFO tax lots keyed strictly by `(folio_no, isin)`.
/// Realized gains & Section 112A exemption are scoped strictly to the active Indian FY.
/// Never mixes lots across different folios and sorts same-day `BUY` before `SELL`.
pub fn compute_fifo_summary(
    transactions: &[ParsedTx],
    nav_micros_by_isin: &HashMap<String, i64>,
    jurisdiction: TaxJurisdiction,
    as_of_date: &str,
    harmful_loss_harvest_guard: bool,
    categories: &HashMap<String, TaxCategory>,
) -> Result<FifoTaxSummary, String> {
    let (fy_start, fy_end) = active_indian_fy_bounds(as_of_date)?;

    // Transactions dated after `as_of_date` have not happened yet.
    let mut sorted: Vec<&ParsedTx> = transactions
        .iter()
        .filter(|t| t.tx_date.as_str() <= as_of_date)
        .collect();
    sorted.sort_by(|a, b| {
        a.tx_date
            .cmp(&b.tx_date)
            .then_with(|| tx_type_sort_rank(&a.tx_type).cmp(&tx_type_sort_rank(&b.tx_type)))
            .then_with(|| a.folio_no.cmp(&b.folio_no))
            .then_with(|| a.isin.cmp(&b.isin))
    });

    // Strict FIFO queue per borrowed (folio_no, isin).
    let mut queues: BTreeMap<(&str, &str), VecDeque<Lot>> = BTreeMap::new();
    let mut realized_ltcg_paise: i64 = 0;
    let mut realized_112a_ltcg_paise: i64 = 0;
    let mut realized_non_112a_ltcg_paise: i64 = 0;
    let mut realized_stcg_paise: i64 = 0;
    let mut realized_dividend_paise: i64 = 0;
    let mut unmapped_set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut reconciliation_errors: Vec<String> = Vec::new();

    for tx in sorted {
        let key = (tx.folio_no.as_str(), tx.isin.as_str());
        let category = categories
            .get(&tx.isin)
            .copied()
            .unwrap_or(TaxCategory::Unmapped);
        if category == TaxCategory::Unmapped {
            unmapped_set.insert(tx.isin.clone());
        }
        let in_active_fy =
            tx.tx_date.as_str() >= fy_start.as_str() && tx.tx_date.as_str() <= fy_end.as_str();
        match tx.tx_type.as_str() {
            "BUY" => {
                if tx.units_micros > 0 {
                    queues.entry(key).or_default().push_back(Lot {
                        acquired_date: tx.tx_date.clone(),
                        units_micros: tx.units_micros,
                        cost_basis_paise: tx.amount_paise,
                    });
                }
            }
            "DIVIDEND" => {
                if in_active_fy && tx.amount_paise > 0 {
                    realized_dividend_paise = realized_dividend_paise
                        .checked_add(tx.amount_paise)
                        .ok_or_else(|| "Dividend sum overflowed i64".to_string())?;
                }
            }
            "SELL" => {
                let mut to_sell = tx.units_micros;
                let total_sell_units = tx.units_micros;
                let mut remaining_proceeds = tx.amount_paise;
                if total_sell_units <= 0 {
                    continue;
                }
                let queue = queues.entry(key).or_default();
                while to_sell > 0 {
                    let Some(front) = queue.front_mut() else {
                        break;
                    };
                    let take = to_sell.min(front.units_micros);
                    let cost_slice = if take == front.units_micros {
                        front.cost_basis_paise
                    } else {
                        ((front.cost_basis_paise as i128) * (take as i128)
                            / (front.units_micros as i128)) as i64
                    };
                    let proceeds_slice = if take == to_sell {
                        remaining_proceeds
                    } else {
                        ((tx.amount_paise as i128) * (take as i128) / (total_sell_units as i128))
                            as i64
                    };
                    remaining_proceeds -= proceeds_slice;
                    let gain = proceeds_slice - cost_slice;

                    if in_active_fy {
                        if is_long_term(&front.acquired_date, &tx.tx_date, category) {
                            realized_ltcg_paise = realized_ltcg_paise
                                .checked_add(gain)
                                .ok_or_else(|| "LTCG sum overflowed i64".to_string())?;
                            if category == TaxCategory::EquityDomestic {
                                realized_112a_ltcg_paise = realized_112a_ltcg_paise
                                    .checked_add(gain)
                                    .ok_or_else(|| "112A LTCG sum overflowed i64".to_string())?;
                            } else {
                                realized_non_112a_ltcg_paise =
                                    realized_non_112a_ltcg_paise.checked_add(gain).ok_or_else(
                                        || "Non-112A LTCG sum overflowed i64".to_string(),
                                    )?;
                            }
                        } else {
                            realized_stcg_paise = realized_stcg_paise
                                .checked_add(gain)
                                .ok_or_else(|| "STCG sum overflowed i64".to_string())?;
                        }
                    }

                    front.units_micros -= take;
                    front.cost_basis_paise -= cost_slice;
                    to_sell -= take;

                    if front.units_micros <= 0 {
                        queue.pop_front();
                    }
                }
                if to_sell > 0 {
                    reconciliation_errors.push(format!(
                        "Sell exceeds holdings for {} (folio '{}') on {}. Import the full purchase history.",
                        tx.isin, tx.folio_no, tx.tx_date
                    ));
                }
            }
            _ => {}
        }
    }

    let sec70 = apply_section_70_set_off(
        realized_stcg_paise,
        realized_112a_ltcg_paise,
        realized_non_112a_ltcg_paise,
    );
    let fy_exemption_limit = if fy_end.as_str() <= "2024-03-31" {
        SECTION_112A_EXEMPTION_PRE_FY25_PAISE
    } else {
        SECTION_112A_EXEMPTION_PAISE
    };

    let (exemption_limit, exemption_used, exemption_remaining) = match jurisdiction {
        TaxJurisdiction::In => {
            let used = sec70.net_112a_ltcg_paise.clamp(0, fy_exemption_limit);
            (fy_exemption_limit, used, fy_exemption_limit - used)
        }
        TaxJurisdiction::None => (0, 0, 0),
    };

    let has_taxable_gains = sec70.net_stcg_paise > 0
        || sec70.net_non_112a_ltcg_paise > 0
        || sec70.net_112a_ltcg_paise > fy_exemption_limit;

    let mut open_lots = Vec::new();
    let mut missing_nav_set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut total_invested_paise: i64 = 0;
    let mut total_current_value_paise: i64 = 0;
    for ((folio_no, isin), queue) in queues {
        let nav_opt = nav_micros_by_isin.get(isin).copied();
        let category = categories
            .get(isin)
            .copied()
            .unwrap_or(TaxCategory::Unmapped);
        for lot in queue {
            if nav_opt.is_none() {
                missing_nav_set.insert(isin.to_string());
            }
            let holding_days = days_between_iso(&lot.acquired_date, as_of_date);
            let is_ltcg = is_long_term(&lot.acquired_date, as_of_date, category);
            // units_micros (10^6) * nav_micros (10^6) / 10^10 = value in integer paise (10^2).
            let current_value_paise = nav_opt.map(|nav_micros| {
                ((lot.units_micros as i128) * (nav_micros as i128) / 10_000_000_000) as i64
            });
            let unrealized_gain_paise = current_value_paise.map(|v| v - lot.cost_basis_paise);
            total_invested_paise = total_invested_paise.saturating_add(lot.cost_basis_paise);
            total_current_value_paise = total_current_value_paise
                .saturating_add(current_value_paise.unwrap_or(lot.cost_basis_paise));

            let harvest_eligible = match (jurisdiction, unrealized_gain_paise) {
                (TaxJurisdiction::In, Some(gain))
                    if category == TaxCategory::EquityDomestic && is_ltcg && gain > 0 =>
                {
                    exemption_remaining > 0 && gain <= exemption_remaining
                }
                (TaxJurisdiction::In, Some(gain)) if gain < 0 => {
                    !harmful_loss_harvest_guard || has_taxable_gains
                }
                _ => false,
            };

            open_lots.push(OpenTaxLot {
                folio_no: folio_no.to_string(),
                isin: isin.to_string(),
                acquired_date: lot.acquired_date,
                units_micros: lot.units_micros,
                cost_basis_paise: lot.cost_basis_paise,
                current_value_paise,
                unrealized_gain_paise,
                holding_days,
                is_ltcg,
                harvest_eligible,
            });
        }
    }

    // Build exact portfolio XIRR cashflows: negative on BUY, positive on SELL/DIVIDEND,
    // plus terminal open-lot market value on `as_of_date`.
    let mut xirr_flows: Vec<(i64, i64)> = Vec::new();
    for tx in transactions {
        if tx.tx_date.as_str() > as_of_date || tx.amount_paise <= 0 {
            continue;
        }
        let Some(day) = days_from_civil(&tx.tx_date) else {
            continue;
        };
        match tx.tx_type.as_str() {
            "BUY" => xirr_flows.push((day, -tx.amount_paise)),
            "SELL" | "DIVIDEND" => xirr_flows.push((day, tx.amount_paise)),
            _ => {}
        }
    }
    if total_current_value_paise > 0
        && let Some(as_of_day) = days_from_civil(as_of_date)
    {
        xirr_flows.push((as_of_day, total_current_value_paise));
    }
    let xirr_bps = compute_xirr_fraction(&xirr_flows)
        .map(|f| (f * 10_000.0).round().clamp(-9_999.0, 999_999.0) as i32);

    Ok(FifoTaxSummary {
        tax_jurisdiction: jurisdiction,
        as_of_date: as_of_date.to_string(),
        open_lots,
        realized_ltcg_paise,
        realized_non_112a_ltcg_paise,
        realized_stcg_paise,
        realized_dividend_paise,
        unmapped_isins: unmapped_set.into_iter().collect(),
        missing_nav_isins: missing_nav_set.into_iter().collect(),
        reconciliation_errors,
        net_stcg_paise: sec70.net_stcg_paise,
        net_112a_ltcg_paise: sec70.net_112a_ltcg_paise,
        net_non_112a_ltcg_paise: sec70.net_non_112a_ltcg_paise,
        unabsorbed_stcl_paise: sec70.unabsorbed_stcl_paise,
        unabsorbed_ltcl_paise: sec70.unabsorbed_ltcl_paise,
        exemption_limit_paise: exemption_limit,
        exemption_used_paise: exemption_used,
        exemption_remaining_paise: exemption_remaining,
        total_invested_paise,
        total_current_value_paise,
        xirr_bps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_indian_fy_bounds_rejects_impossible_dates() {
        assert!(active_indian_fy_bounds("2026-02-30").is_err());
        assert!(active_indian_fy_bounds("2025-02-29").is_err());
        assert_eq!(
            active_indian_fy_bounds("2026-04-01").unwrap(),
            ("2026-04-01".to_string(), "2027-03-31".to_string())
        );
    }

    #[test]
    fn section_70_asymmetric_loss_set_off() {
        // STCL offsets non-112A LTCG first, then 112A LTCG before Sec 112A exemption.
        let r = apply_section_70_set_off(-150_000, 200_000, 100_000);
        assert_eq!(r.net_stcg_paise, 0);
        assert_eq!(r.net_non_112a_ltcg_paise, 0);
        assert_eq!(r.net_112a_ltcg_paise, 150_000);
        assert_eq!(r.unabsorbed_stcl_paise, 0);
        assert_eq!(r.unabsorbed_ltcl_paise, 0);

        // LTCL NEVER offsets STCG and carries forward.
        let r2 = apply_section_70_set_off(200_000, -100_000, 0);
        assert_eq!(r2.net_stcg_paise, 200_000);
        assert_eq!(r2.net_112a_ltcg_paise, 0);
        assert_eq!(r2.unabsorbed_ltcl_paise, 100_000);
    }

    #[test]
    fn realized_non_112a_ltcg_unlocks_loss_harvest_guard() {
        let mut categories = HashMap::new();
        categories.insert("INFGOLD00001".to_string(), TaxCategory::GoldSilverFof);
        categories.insert("INFGOLD00002".to_string(), TaxCategory::GoldSilverFof);

        let txs = vec![
            ParsedTx {
                folio_no: "F1".to_string(),
                isin: "INFGOLD00001".to_string(),
                tx_date: "2023-01-01".to_string(),
                tx_type: "BUY".to_string(),
                units_micros: 1_000_000,
                amount_paise: 100_000,
            },
            ParsedTx {
                folio_no: "F1".to_string(),
                isin: "INFGOLD00001".to_string(),
                tx_date: "2026-06-01".to_string(),
                tx_type: "SELL".to_string(),
                units_micros: 1_000_000,
                amount_paise: 150_000,
            },
            ParsedTx {
                folio_no: "F2".to_string(),
                isin: "INFGOLD00002".to_string(),
                tx_date: "2026-01-01".to_string(),
                tx_type: "BUY".to_string(),
                units_micros: 1_000_000,
                amount_paise: 100_000,
            },
        ];
        let mut navs = HashMap::new();
        navs.insert("INFGOLD00002".to_string(), 80_000_000); // ₹80 vs ₹100 cost -> loss
        let summary = compute_fifo_summary(
            &txs,
            &navs,
            TaxJurisdiction::In,
            "2026-12-28",
            true,
            &categories,
        )
        .unwrap();
        assert_eq!(summary.realized_non_112a_ltcg_paise, 50_000);
        assert_eq!(summary.open_lots.len(), 1);
        assert!(summary.open_lots[0].harvest_eligible);
    }

    fn mk_tx(folio: &str, isin: &str, date: &str, ty: &str, units: i64, amt: i64) -> ParsedTx {
        ParsedTx {
            folio_no: folio.to_string(),
            isin: isin.to_string(),
            tx_date: date.to_string(),
            tx_type: ty.to_string(),
            units_micros: units,
            amount_paise: amt,
        }
    }

    #[test]
    fn active_indian_fy_bounds_boundaries_and_invalid_formats() {
        assert_eq!(
            active_indian_fy_bounds("2026-03-31").unwrap(),
            ("2025-04-01".to_string(), "2026-03-31".to_string())
        );
        assert_eq!(
            active_indian_fy_bounds("2026-04-01").unwrap(),
            ("2026-04-01".to_string(), "2027-03-31".to_string())
        );
        assert_eq!(
            active_indian_fy_bounds("2024-02-29").unwrap(),
            ("2023-04-01".to_string(), "2024-03-31".to_string())
        );
        assert!(active_indian_fy_bounds("2026-4-1").is_err());
        assert!(active_indian_fy_bounds("not-a-date").is_err());
        assert!(active_indian_fy_bounds("2026-13-01").is_err());
        assert!(active_indian_fy_bounds("2026-00-10").is_err());
    }

    #[test]
    fn holding_period_category_and_leap_year_rules() {
        // Equity: strictly > 12 calendar months
        assert!(!is_long_term(
            "2025-01-15",
            "2026-01-15",
            TaxCategory::EquityDomestic
        ));
        assert!(is_long_term(
            "2025-01-15",
            "2026-01-16",
            TaxCategory::EquityDomestic
        ));
        // Equity leap-day acquisition: 2024-02-29 + 1y = 2025-02-29 (YYYYMMDD comparison)
        assert!(!is_long_term(
            "2024-02-29",
            "2025-02-28",
            TaxCategory::EquityDomestic
        ));
        assert!(is_long_term(
            "2024-02-29",
            "2025-03-01",
            TaxCategory::EquityDomestic
        ));
        // Debt Sec 50AA cutoff: 2023-04-01+ is never LTCG.
        // Pre-2023-04-01 debt requires >36m when sold before 2024-07-23, and >24m on/after 2024-07-23.
        assert!(!is_long_term(
            "2021-01-01",
            "2024-01-01",
            TaxCategory::Debt50Aa
        ));
        assert!(is_long_term(
            "2021-01-01",
            "2024-01-02",
            TaxCategory::Debt50Aa
        ));
        assert!(!is_long_term(
            "2022-01-01",
            "2024-07-22",
            TaxCategory::Debt50Aa
        ));
        assert!(is_long_term(
            "2022-01-01",
            "2024-07-23",
            TaxCategory::Debt50Aa
        ));
        assert!(!is_long_term(
            "2023-03-31",
            "2025-03-31",
            TaxCategory::Debt50Aa
        ));
        assert!(is_long_term(
            "2023-03-31",
            "2025-04-01",
            TaxCategory::Debt50Aa
        ));
        assert!(!is_long_term(
            "2023-04-01",
            "2027-04-01",
            TaxCategory::Debt50Aa
        ));
        // Non-equity / unmapped conservatively require > 24 calendar months
        for cat in [
            TaxCategory::GoldSilverFof,
            TaxCategory::OverseasFof,
            TaxCategory::HybridMid,
            TaxCategory::Custom,
            TaxCategory::Unmapped,
        ] {
            assert!(!is_long_term("2024-06-10", "2026-06-10", cat));
            assert!(is_long_term("2024-06-10", "2026-06-11", cat));
        }
        // Malformed dates never classify as LTCG
        assert!(!is_long_term(
            "bad",
            "2026-06-11",
            TaxCategory::EquityDomestic
        ));
    }

    #[test]
    fn section_70_comprehensive_matrix() {
        // Pure STCL
        let r = apply_section_70_set_off(-50_000, 0, 0);
        assert_eq!(r.unabsorbed_stcl_paise, 50_000);
        assert_eq!(r.net_stcg_paise, 0);
        assert_eq!(r.net_112a_ltcg_paise, 0);
        assert_eq!(r.net_non_112a_ltcg_paise, 0);

        // Pure LTCL
        let r = apply_section_70_set_off(0, -40_000, -10_000);
        assert_eq!(r.unabsorbed_ltcl_paise, 50_000);
        assert_eq!(r.unabsorbed_stcl_paise, 0);

        // STCL exceeds both non-112A and 112A -> remainder carries forward
        let r = apply_section_70_set_off(-500_000, 200_000, 100_000);
        assert_eq!(r.net_non_112a_ltcg_paise, 0);
        assert_eq!(r.net_112a_ltcg_paise, 0);
        assert_eq!(r.unabsorbed_stcl_paise, 200_000);

        // Combined LTCL and STCL: LTCL offsets non-112A first, then 112A; never STCG
        let r = apply_section_70_set_off(300_000, 150_000, -100_000);
        assert_eq!(r.net_stcg_paise, 300_000);
        assert_eq!(r.net_non_112a_ltcg_paise, 0);
        assert_eq!(r.net_112a_ltcg_paise, 50_000);
        assert_eq!(r.unabsorbed_ltcl_paise, 0);

        // Negative across all three heads
        let r = apply_section_70_set_off(-20_000, -30_000, -40_000);
        assert_eq!(r.unabsorbed_stcl_paise, 20_000);
        assert_eq!(r.unabsorbed_ltcl_paise, 70_000);
    }

    #[test]
    fn fifo_multi_lot_partial_same_day_future_and_prior_fy_scoping() {
        let mut categories = HashMap::new();
        categories.insert("INFEQ1".to_string(), TaxCategory::EquityDomestic);
        let txs = vec![
            // Prior FY sell (should drain lot 1 without polluting FY26-27 realized gains)
            mk_tx("F1", "INFEQ1", "2023-01-01", "BUY", 10_000_000, 100_000),
            mk_tx("F1", "INFEQ1", "2024-05-01", "BUY", 10_000_000, 200_000),
            mk_tx("F1", "INFEQ1", "2025-06-01", "SELL", 5_000_000, 150_000),
            // Prior FY dividend ignored in FY26-27
            mk_tx("F1", "INFEQ1", "2025-07-01", "DIVIDEND", 0, 99_999),
            // Active FY26-27 dividend counted
            mk_tx("F1", "INFEQ1", "2026-08-01", "DIVIDEND", 0, 12_500),
            // Active FY26-27 sell spans remaining 5 units of lot 1 (cost 50k) + 5 units of lot 2 (cost 100k)
            mk_tx("F1", "INFEQ1", "2026-09-01", "SELL", 10_000_000, 300_000),
            // Same-day BUY listed after SELL in input must still sort BUY before SELL
            mk_tx("F2", "INFEQ1", "2026-10-01", "SELL", 1_000_000, 30_000),
            mk_tx("F2", "INFEQ1", "2026-10-01", "BUY", 1_000_000, 25_000),
            // Future tx beyond as_of_date must be completely ignored
            mk_tx("F1", "INFEQ1", "2027-02-01", "BUY", 50_000_000, 900_000),
            // Zero-unit BUY / SELL must be ignored safely
            mk_tx("F1", "INFEQ1", "2026-11-01", "BUY", 0, 10_000),
            mk_tx("F1", "INFEQ1", "2026-11-02", "SELL", 0, 10_000),
        ];

        let summary = compute_fifo_summary(
            &txs,
            &HashMap::new(),
            TaxJurisdiction::In,
            "2026-12-27",
            true,
            &categories,
        )
        .unwrap();

        assert!(summary.reconciliation_errors.is_empty());
        assert_eq!(summary.realized_dividend_paise, 12_500);
        // Active FY sell proceeds 300k split evenly: 150k - 50k = 100k (lot 1 LTCG), 150k - 100k = 50k (lot 2 LTCG)
        assert_eq!(summary.realized_ltcg_paise, 150_000);
        // Same-day F2 sell: 30k - 25k = 5k STCG
        assert_eq!(summary.realized_stcg_paise, 5_000);
        // Only remaining 5 units of F1 lot 2 stay open (cost basis 100k)
        assert_eq!(summary.open_lots.len(), 1);
        assert_eq!(summary.open_lots[0].folio_no, "F1");
        assert_eq!(summary.open_lots[0].acquired_date, "2024-05-01");
        assert_eq!(summary.open_lots[0].units_micros, 5_000_000);
        assert_eq!(summary.open_lots[0].cost_basis_paise, 100_000);
        assert_eq!(summary.open_lots[0].current_value_paise, None);
        assert_eq!(summary.missing_nav_isins, vec!["INFEQ1".to_string()]);
        assert_eq!(summary.total_current_value_paise, 100_000);
    }

    #[test]
    fn fifo_pre_fy25_exemption_limit_and_jurisdiction_none() {
        let mut categories = HashMap::new();
        categories.insert("INFEQ1".to_string(), TaxCategory::EquityDomestic);
        let txs = vec![
            mk_tx("F1", "INFEQ1", "2022-01-01", "BUY", 10_000_000, 10_000_000),
            mk_tx("F1", "INFEQ1", "2024-03-01", "SELL", 5_000_000, 16_000_000), // 11L gain in FY23-24
        ];

        let pre = compute_fifo_summary(
            &txs,
            &HashMap::new(),
            TaxJurisdiction::In,
            "2024-03-31",
            true,
            &categories,
        )
        .unwrap();
        assert_eq!(
            pre.exemption_limit_paise,
            SECTION_112A_EXEMPTION_PRE_FY25_PAISE
        );
        assert_eq!(pre.exemption_used_paise, 10_000_000);
        assert_eq!(pre.exemption_remaining_paise, 0);

        let none_jur = compute_fifo_summary(
            &txs,
            &HashMap::new(),
            TaxJurisdiction::None,
            "2024-03-31",
            true,
            &categories,
        )
        .unwrap();
        assert_eq!(none_jur.exemption_limit_paise, 0);
        assert_eq!(none_jur.exemption_used_paise, 0);
        assert_eq!(none_jur.exemption_remaining_paise, 0);
        assert!(none_jur.open_lots.iter().all(|l| !l.harvest_eligible));
    }

    #[test]
    fn fifo_stcl_reduces_112a_before_exemption_and_guard_threshold() {
        let mut categories = HashMap::new();
        categories.insert("INFEQ1".to_string(), TaxCategory::EquityDomestic);
        categories.insert("INFEQ2".to_string(), TaxCategory::EquityDomestic);
        let mut navs = HashMap::new();
        navs.insert("INFEQ2".to_string(), 80_000_000); // ₹80/unit -> loss vs ₹100 cost

        // Realized 112A LTCG = 1.5L, STCL = -0.5L -> net 112A = 1.0L (fully inside 1.25L exemption!)
        let txs = vec![
            mk_tx("F1", "INFEQ1", "2024-01-01", "BUY", 1_000_000, 10_000_000),
            mk_tx("F1", "INFEQ1", "2026-06-01", "SELL", 1_000_000, 25_000_000),
            mk_tx("F2", "INFEQ1", "2026-05-01", "BUY", 1_000_000, 10_000_000),
            mk_tx("F2", "INFEQ1", "2026-06-02", "SELL", 1_000_000, 5_000_000),
            mk_tx("F3", "INFEQ2", "2026-07-01", "BUY", 1_000_000, 10_000),
        ];

        let guarded = compute_fifo_summary(
            &txs,
            &navs,
            TaxJurisdiction::In,
            "2026-12-27",
            true,
            &categories,
        )
        .unwrap();
        assert_eq!(guarded.net_112a_ltcg_paise, 10_000_000);
        assert_eq!(guarded.exemption_used_paise, 10_000_000);
        assert_eq!(guarded.exemption_remaining_paise, 2_500_000);
        // No taxable gain remains -> loss harvest guard blocks harvesting F3 loss
        assert!(!guarded.open_lots[0].harvest_eligible);

        let unguarded = compute_fifo_summary(
            &txs,
            &navs,
            TaxJurisdiction::In,
            "2026-12-27",
            false,
            &categories,
        )
        .unwrap();
        assert!(unguarded.open_lots[0].harvest_eligible);
    }

    #[test]
    fn xirr_edge_cases_and_one_year_accuracy() {
        assert_eq!(compute_xirr_fraction(&[]), None);
        assert_eq!(compute_xirr_fraction(&[(0, -10_000)]), None);
        assert_eq!(compute_xirr_fraction(&[(0, -10_000), (365, -5_000)]), None);
        assert_eq!(compute_xirr_fraction(&[(0, 10_000), (365, 5_000)]), None);
        assert_eq!(
            compute_xirr_fraction(&[(100, -10_000), (100, 11_000)]),
            None
        );

        // +10% over exactly 365 days
        let r_pos = compute_xirr_fraction(&[(0, -1_000_000), (365, 1_100_000)]).unwrap();
        assert!((r_pos - 0.10).abs() < 0.0005, "got {r_pos}");

        // -50% over exactly 365 days
        let r_neg = compute_xirr_fraction(&[(0, -1_000_000), (365, 500_000)]).unwrap();
        assert!((r_neg - (-0.50)).abs() < 0.001, "got {r_neg}");
    }
}

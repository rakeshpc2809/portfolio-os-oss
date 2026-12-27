use std::collections::{BTreeMap, HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::csv_import::ParsedTx;
use crate::policy::TaxJurisdiction;

/// Statutory Section 112A annual equity LTCG exemption in integer paise (₹1,25,000.00).
pub const SECTION_112A_EXEMPTION_PAISE: i64 = 12_500_000;

/// Days threshold for Indian domestic equity LTCG (365 days).
pub const EQUITY_LTCG_DAYS: i64 = 365;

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
    pub realized_stcg_paise: i64,
    pub exemption_limit_paise: i64,
    pub exemption_used_paise: i64,
    pub exemption_remaining_paise: i64,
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

fn days_between_iso(from: &str, to: &str) -> i64 {
    match (days_from_civil(from), days_from_civil(to)) {
        (Some(a), Some(b)) => (b - a).max(0),
        _ => 0,
    }
}

/// Returns the active Indian Financial Year `(start_iso, end_iso)` containing `iso_date`.
/// Example: `"2026-12-27"` -> `("2026-04-01", "2027-03-31")`; `"2026-02-15"` -> `("2025-04-01", "2026-03-31")`.
pub fn active_indian_fy_bounds(iso_date: &str) -> Result<(String, String), String> {
    let mut parts = iso_date.trim().split('-');
    let y: i64 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("Invalid ISO date '{iso_date}' (expected YYYY-MM-DD)."))?;
    let m: u8 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("Invalid ISO date '{iso_date}' (expected YYYY-MM-DD)."))?;
    let d: u8 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("Invalid ISO date '{iso_date}' (expected YYYY-MM-DD)."))?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || parts.next().is_some() {
        return Err(format!("Invalid ISO date '{iso_date}' (expected YYYY-MM-DD)."));
    }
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
    nav_paise_by_isin: &HashMap<String, i64>,
    jurisdiction: TaxJurisdiction,
    as_of_date: &str,
    harmful_loss_harvest_guard: bool,
) -> Result<FifoTaxSummary, String> {
    let (fy_start, fy_end) = active_indian_fy_bounds(as_of_date)?;

    let mut sorted: Vec<&ParsedTx> = transactions.iter().collect();
    sorted.sort_by(|a, b| {
        a.tx_date
            .cmp(&b.tx_date)
            .then_with(|| tx_type_sort_rank(&a.tx_type).cmp(&tx_type_sort_rank(&b.tx_type)))
            .then_with(|| a.folio_no.cmp(&b.folio_no))
            .then_with(|| a.isin.cmp(&b.isin))
    });

    // Strict FIFO queue per (folio_no, isin).
    let mut queues: BTreeMap<(String, String), VecDeque<Lot>> = BTreeMap::new();
    let mut realized_ltcg_paise: i64 = 0;
    let mut realized_stcg_paise: i64 = 0;

    for tx in sorted {
        let key = (tx.folio_no.clone(), tx.isin.clone());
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
            "SELL" => {
                let mut to_sell = tx.units_micros;
                let total_sell_units = tx.units_micros;
                if total_sell_units <= 0 {
                    continue;
                }
                let in_active_fy = tx.tx_date.as_str() >= fy_start.as_str()
                    && tx.tx_date.as_str() <= fy_end.as_str();
                let queue = queues.entry(key).or_default();
                while to_sell > 0 {
                    let Some(front) = queue.front_mut() else {
                        break;
                    };
                    let take = to_sell.min(front.units_micros);
                    let cost_slice = ((front.cost_basis_paise as i128) * (take as i128)
                        / (front.units_micros as i128)) as i64;
                    let proceeds_slice = ((tx.amount_paise as i128) * (take as i128)
                        / (total_sell_units as i128)) as i64;
                    let gain = proceeds_slice - cost_slice;
                    let held = days_between_iso(&front.acquired_date, &tx.tx_date);

                    if in_active_fy {
                        if held >= EQUITY_LTCG_DAYS {
                            realized_ltcg_paise = realized_ltcg_paise
                                .checked_add(gain)
                                .ok_or_else(|| "LTCG sum overflowed i64".to_string())?;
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
            }
            _ => {}
        }
    }

    let (exemption_limit, exemption_used, exemption_remaining) = match jurisdiction {
        TaxJurisdiction::In => {
            let used = realized_ltcg_paise.max(0).min(SECTION_112A_EXEMPTION_PAISE);
            (
                SECTION_112A_EXEMPTION_PAISE,
                used,
                SECTION_112A_EXEMPTION_PAISE - used,
            )
        }
        TaxJurisdiction::None => (0, 0, 0),
    };

    let has_taxable_gains =
        realized_stcg_paise > 0 || realized_ltcg_paise > SECTION_112A_EXEMPTION_PAISE;

    let mut open_lots = Vec::new();
    for ((folio_no, isin), queue) in queues {
        let nav_opt = nav_paise_by_isin.get(&isin).copied();
        for lot in queue {
            let holding_days = days_between_iso(&lot.acquired_date, as_of_date);
            let is_ltcg = holding_days >= EQUITY_LTCG_DAYS;
            let current_value_paise =
                nav_opt.map(|nav| ((lot.units_micros as i128) * (nav as i128) / 1_000_000) as i64);
            let unrealized_gain_paise = current_value_paise.map(|v| v - lot.cost_basis_paise);

            let harvest_eligible = match (jurisdiction, unrealized_gain_paise) {
                (TaxJurisdiction::In, Some(gain)) if is_ltcg && gain > 0 => {
                    exemption_remaining > 0 && gain <= exemption_remaining
                }
                (TaxJurisdiction::In, Some(gain)) if gain < 0 => {
                    !harmful_loss_harvest_guard || has_taxable_gains
                }
                _ => false,
            };

            open_lots.push(OpenTaxLot {
                folio_no: folio_no.clone(),
                isin: isin.clone(),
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

    Ok(FifoTaxSummary {
        tax_jurisdiction: jurisdiction,
        as_of_date: as_of_date.to_string(),
        open_lots,
        realized_ltcg_paise,
        realized_stcg_paise,
        exemption_limit_paise: exemption_limit,
        exemption_used_paise: exemption_used,
        exemption_remaining_paise: exemption_remaining,
    })
}

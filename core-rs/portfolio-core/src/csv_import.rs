use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::nav::parse_scaled_decimal;
use crate::policy::PolicyConfig;

/// Single normalized mutual-fund transaction parsed from a broker CSV.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct ParsedTx {
    pub folio_no: String,
    pub isin: String,
    pub tx_date: String,
    pub tx_type: String,
    /// Units scaled by 1_000_000 (exact integer math, zero floats).
    pub units_micros: i64,
    /// Amount in integer paise (exact integer math, zero floats).
    pub amount_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CsvImportPreview {
    pub total_rows_read: usize,
    pub new_rows: Vec<ParsedTx>,
    pub duplicate_count: usize,
    pub unmapped_isins: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CsvCommitResult {
    pub batch_id: String,
    pub inserted_count: usize,
    pub skipped_duplicates: usize,
}

/// Splits a simple CSV line respecting double-quoted commas.
fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let chars = line.chars().peekable();

    for ch in chars {
        match ch {
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                fields.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    fields.push(cur.trim().to_string());
    fields
}

fn find_col(headers: &[String], candidates: &[&str]) -> Option<usize> {
    headers
        .iter()
        .position(|h| candidates.iter().any(|c| h == c))
}

/// Whole-word classification. Unknown types are rejected, never guessed.
fn normalize_tx_type(raw: &str) -> Option<&'static str> {
    let upper = raw.trim().to_uppercase();
    let words: Vec<&str> = upper
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |k: &str| words.contains(&k);
    if has("SWITCH") {
        return if has("OUT") {
            Some("SELL")
        } else if has("IN") {
            Some("BUY")
        } else {
            None
        };
    }
    if has("SELL") || has("REDEMPTION") || has("REDEEM") || has("SWP") {
        Some("SELL")
    } else if has("REINVEST") || has("REINVESTMENT") {
        Some("BUY")
    } else if has("DIVIDEND") || has("IDCW") {
        Some("DIVIDEND")
    } else if has("BUY") || has("PURCHASE") || has("SIP") {
        Some("BUY")
    } else {
        None
    }
}

/// Strict `YYYY-MM-DD` with real calendar validation.
pub(crate) fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10
        || !b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return false;
    }
    let num = |r: std::ops::Range<usize>| s[r].parse::<u32>().unwrap_or(0);
    let (y, m, d) = (num(0..4), num(5..7), num(8..10));
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let max = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28 + u32::from(leap),
        _ => return false,
    };
    (1..=max).contains(&d)
}

/// Builds a dry-run diff preview without mutating the database.
/// Uses multiset counting so identical same-day SIP/buy rows in one CSV are preserved,
/// while re-importing already-committed rows is still deduplicated.
pub fn preview_csv(
    csv_text: &str,
    existing_counts: &HashMap<ParsedTx, usize>,
    policy: &PolicyConfig,
) -> CsvImportPreview {
    let csv_text = csv_text.strip_prefix('\u{feff}').unwrap_or(csv_text);
    let mut lines = csv_text.lines().filter(|l| !l.trim().is_empty());
    let Some(header_line) = lines.next() else {
        return CsvImportPreview {
            total_rows_read: 0,
            new_rows: vec![],
            duplicate_count: 0,
            unmapped_isins: vec![],
            warnings: vec!["CSV is empty.".to_string()],
        };
    };

    let headers: Vec<String> = split_csv_line(header_line)
        .into_iter()
        .map(|h| h.to_lowercase().replace([' ', '-'], "_"))
        .collect();

    let isin_idx = find_col(&headers, &["isin", "scheme_isin"]);
    let date_idx = find_col(
        &headers,
        &["tx_date", "date", "transaction_date", "trade_date"],
    );
    let type_idx = find_col(&headers, &["tx_type", "type", "transaction_type", "action"]);
    let units_idx = find_col(&headers, &["units", "quantity", "qty"]);
    let amount_idx = find_col(&headers, &["amount", "amount_inr", "value", "total_amount"]);
    let folio_idx = find_col(&headers, &["folio_no", "folio", "folio_number"]);

    let (Some(isin_i), Some(date_i), Some(units_i), Some(amount_i)) =
        (isin_idx, date_idx, units_idx, amount_idx)
    else {
        return CsvImportPreview {
            total_rows_read: 0,
            new_rows: vec![],
            duplicate_count: 0,
            unmapped_isins: vec![],
            warnings: vec![
                "Required columns not found. Expected headers including: isin, date, units, amount."
                    .to_string(),
            ],
        };
    };

    let mapped_isins: HashSet<&str> = policy
        .buckets
        .iter()
        .flat_map(|b| b.schemes.iter().map(|s| s.isin.as_str()))
        .collect();

    let mut total_rows_read = 0;
    let mut new_rows = Vec::new();
    let mut duplicate_count = 0;
    let mut unmapped_set = HashSet::new();
    let mut warnings = Vec::new();
    let mut seen_in_file: HashMap<ParsedTx, usize> = HashMap::new();

    for (line_no, raw_line) in lines.enumerate() {
        total_rows_read += 1;
        let cols = split_csv_line(raw_line);
        let max_req = [isin_i, date_i, units_i, amount_i]
            .into_iter()
            .max()
            .unwrap_or(0);
        if cols.len() <= max_req {
            warnings.push(format!("Row {}: too few columns, skipped.", line_no + 2));
            continue;
        }

        let isin = cols[isin_i].trim().to_uppercase();
        let tx_date = cols[date_i].trim().to_string();
        let raw_type = type_idx.and_then(|i| cols.get(i)).map(String::as_str);
        let Some(tx_type) = raw_type.map_or(Some("BUY"), normalize_tx_type) else {
            warnings.push(format!(
                "Row {}: unrecognised transaction type '{}', skipped.",
                line_no + 2,
                raw_type.unwrap_or_default()
            ));
            continue;
        };
        let tx_type = tx_type.to_string();
        if !is_iso_date(&tx_date) {
            warnings.push(format!(
                "Row {}: date '{}' is not YYYY-MM-DD, skipped.",
                line_no + 2,
                tx_date
            ));
            continue;
        }
        let folio_no = folio_idx
            .and_then(|i| cols.get(i))
            .map(|v| v.trim().to_string())
            .unwrap_or_default();

        let Some(units_micros) = parse_scaled_decimal(&cols[units_i], 6) else {
            warnings.push(format!(
                "Row {}: invalid units '{}'.",
                line_no + 2,
                cols[units_i]
            ));
            continue;
        };
        let Some(amount_paise) = parse_scaled_decimal(&cols[amount_i], 2) else {
            warnings.push(format!(
                "Row {}: invalid amount '{}'.",
                line_no + 2,
                cols[amount_i]
            ));
            continue;
        };

        if isin.is_empty() || tx_date.is_empty() {
            warnings.push(format!("Row {}: missing ISIN or date.", line_no + 2));
            continue;
        }

        let (units_micros, amount_paise) = if tx_type == "SELL"
            && units_micros < 0
            && amount_paise <= 0
        {
            // Brokers frequently export redemptions with negative units and proceeds.
            (units_micros.abs(), amount_paise.abs())
        } else if units_micros < 0
            || amount_paise < 0
            || (tx_type != "DIVIDEND" && units_micros == 0)
        {
            warnings.push(format!(
                "Row {}: negative/zero units or negative amount (possible reversal/rejection), skipped.",
                line_no + 2
            ));
            continue;
        } else {
            (units_micros, amount_paise)
        };

        let tx = ParsedTx {
            folio_no,
            isin: isin.clone(),
            tx_date,
            tx_type,
            units_micros,
            amount_paise,
        };

        let occ = seen_in_file.entry(tx.clone()).or_insert(0);
        *occ += 1;
        let existing = existing_counts.get(&tx).copied().unwrap_or(0);
        if *occ <= existing {
            duplicate_count += 1;
            continue;
        }

        if !mapped_isins.contains(isin.as_str()) {
            unmapped_set.insert(isin);
        }

        new_rows.push(tx);
    }

    let mut unmapped_isins: Vec<String> = unmapped_set.into_iter().collect();
    unmapped_isins.sort();

    CsvImportPreview {
        total_rows_read,
        new_rows,
        duplicate_count,
        unmapped_isins,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::PolicyConfig;

    #[test]
    fn split_csv_line_handles_quotes_commas_whitespace_and_trailing_empty() {
        let fields = split_csv_line(r#"  "Fund, Direct Growth" , INF879O01027 , 2026-01-15 , "#);
        assert_eq!(
            fields,
            vec!["Fund, Direct Growth", "INF879O01027", "2026-01-15", ""]
        );
    }

    #[test]
    fn missing_required_headers_returns_warning_and_zero_rows() {
        let preview = preview_csv(
            "name,foo,bar\nA,1,2\n",
            &HashMap::new(),
            &PolicyConfig::default(),
        );
        assert_eq!(preview.total_rows_read, 0);
        assert!(preview.new_rows.is_empty());
        assert!(!preview.warnings.is_empty());
    }

    #[test]
    fn resolves_header_aliases() {
        let csv = "\
folio_number,scheme_isin,trade_date,action,qty,amount_inr
12345/67,INF879O01027,2026-01-15,SIP,10.500000,1000.00
";
        let preview = preview_csv(csv, &HashMap::new(), &PolicyConfig::default());
        assert_eq!(preview.warnings.len(), 0);
        assert_eq!(preview.new_rows.len(), 1);
        assert_eq!(preview.new_rows[0].folio_no, "12345/67");
        assert_eq!(preview.new_rows[0].isin, "INF879O01027");
        assert_eq!(preview.new_rows[0].tx_date, "2026-01-15");
        assert_eq!(preview.new_rows[0].tx_type, "BUY");
        assert_eq!(preview.new_rows[0].units_micros, 10_500_000);
        assert_eq!(preview.new_rows[0].amount_paise, 100_000);
    }

    #[test]
    fn normalize_tx_type_whole_word_matrix() {
        assert_eq!(normalize_tx_type("SIP"), Some("BUY"));
        assert_eq!(normalize_tx_type("Purchase"), Some("BUY"));
        assert_eq!(normalize_tx_type("Switch In"), Some("BUY"));
        assert_eq!(normalize_tx_type("Switch Out"), Some("SELL"));
        assert_eq!(normalize_tx_type("Redemption"), Some("SELL"));
        assert_eq!(normalize_tx_type("SWP"), Some("SELL"));
        assert_eq!(normalize_tx_type("Dividend"), Some("DIVIDEND"));
        assert_eq!(normalize_tx_type("IDCW"), Some("DIVIDEND"));
        assert_eq!(normalize_tx_type("Dividend Reinvestment"), Some("BUY"));
        assert_eq!(normalize_tx_type("IDCW Reinvest"), Some("BUY"));
        // Ambiguous / unknown strings must be rejected, never defaulted to BUY.
        assert_eq!(normalize_tx_type("Switch"), None);
        assert_eq!(normalize_tx_type("BUYBACK"), None);
        assert_eq!(normalize_tx_type("Unknown"), None);
    }

    #[test]
    fn is_iso_date_calendar_edge_cases() {
        assert!(is_iso_date("2024-02-29")); // leap year
        assert!(!is_iso_date("2025-02-29")); // non-leap year
        assert!(!is_iso_date("2026-02-30"));
        assert!(!is_iso_date("15-01-2026"));
        assert!(!is_iso_date("2026-00-10"));
        assert!(!is_iso_date("2026-13-01"));
    }

    #[test]
    fn multiset_deduplication_preserves_same_day_sips_and_skips_reimports() {
        let two_sips = "\
folio,isin,date,type,units,amount
F1,INF879O01027,2026-01-15,SIP,10.0,1000.00
F1,INF879O01027,2026-01-15,SIP,10.0,1000.00
";
        let first = preview_csv(two_sips, &HashMap::new(), &PolicyConfig::default());
        assert_eq!(first.new_rows.len(), 2);
        assert_eq!(first.duplicate_count, 0);

        let mut existing = HashMap::new();
        existing.insert(first.new_rows[0].clone(), 2);

        let reimport = preview_csv(two_sips, &existing, &PolicyConfig::default());
        assert_eq!(reimport.new_rows.len(), 0);
        assert_eq!(reimport.duplicate_count, 2);

        let three_sips = format!("{two_sips}F1,INF879O01027,2026-01-15,SIP,10.0,1000.00\n");
        let extra = preview_csv(&three_sips, &existing, &PolicyConfig::default());
        assert_eq!(extra.new_rows.len(), 1);
        assert_eq!(extra.duplicate_count, 2);
    }

    #[test]
    fn malformed_and_negative_values_handled_safely() {
        let csv = "\
folio,isin,date,type,units,amount
F1,INF879O01027,2026-01-15,SELL,-5.25,-500.50
F1,INF879O01027,2026-01-15,BUY,-1.0,-100.00
F1,INF879O01027,2026-01-16,BUY,bad,100.00
F1,INF879O01027,2026-01-17,BUY,1.0,oops
";
        let preview = preview_csv(csv, &HashMap::new(), &PolicyConfig::default());
        assert_eq!(preview.new_rows.len(), 1);
        assert_eq!(preview.new_rows[0].tx_type, "SELL");
        assert_eq!(preview.new_rows[0].units_micros, 5_250_000);
        assert_eq!(preview.new_rows[0].amount_paise, 50_050);
        assert_eq!(preview.warnings.len(), 3);
    }
}

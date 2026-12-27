use std::collections::HashSet;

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

fn normalize_tx_type(raw: &str) -> String {
    let upper = raw.trim().to_uppercase();
    if upper.contains("SELL") || upper.contains("RED") || upper.contains("SWITCH OUT") {
        "SELL".to_string()
    } else if upper.contains("DIV") {
        "DIVIDEND".to_string()
    } else {
        "BUY".to_string()
    }
}

/// Builds a dry-run diff preview without mutating the database.
pub fn preview_csv(
    csv_text: &str,
    existing_keys: &HashSet<ParsedTx>,
    policy: &PolicyConfig,
) -> CsvImportPreview {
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
    let date_idx = find_col(&headers, &["tx_date", "date", "transaction_date", "trade_date"]);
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
    let mut seen_in_file = HashSet::new();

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
        let tx_type = type_idx
            .and_then(|i| cols.get(i))
            .map(|v| normalize_tx_type(v))
            .unwrap_or_else(|| "BUY".to_string());
        let folio_no = folio_idx
            .and_then(|i| cols.get(i))
            .map(|v| v.trim().to_string())
            .unwrap_or_default();

        let Some(units_micros) = parse_scaled_decimal(&cols[units_i], 6) else {
            warnings.push(format!("Row {}: invalid units '{}'.", line_no + 2, cols[units_i]));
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

        let tx = ParsedTx {
            folio_no,
            isin: isin.clone(),
            tx_date,
            tx_type,
            units_micros: units_micros.abs(),
            amount_paise: amount_paise.abs(),
        };

        if existing_keys.contains(&tx) || !seen_in_file.insert(tx.clone()) {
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

use lopdf::Document;
use serde::{Deserialize, Serialize};

use crate::bucket_suggest::{BucketSuggestion, suggest_bucket};
use crate::csv_import::ParsedTx;
use crate::nav::parse_scaled_decimal;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CasSchemeSummary {
    pub folio_no: String,
    pub isin: String,
    pub scheme_name: String,
    pub suggestion: BucketSuggestion,
    pub transaction_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParsedCasText {
    pub schemes: Vec<CasSchemeSummary>,
    pub transactions: Vec<ParsedTx>,
    pub warnings: Vec<String>,
}

fn month_to_num(m: &str) -> Option<&'static str> {
    match m.to_ascii_lowercase().as_str() {
        "jan" => Some("01"),
        "feb" => Some("02"),
        "mar" => Some("03"),
        "apr" => Some("04"),
        "may" => Some("05"),
        "jun" => Some("06"),
        "jul" => Some("07"),
        "aug" => Some("08"),
        "sep" => Some("09"),
        "oct" => Some("10"),
        "nov" => Some("11"),
        "dec" => Some("12"),
        _ => None,
    }
}

/// Converts CAMS/KFintech dates like `15-Jan-2026` to ISO `2026-01-15`.
fn parse_cas_date(raw: &str) -> Option<String> {
    let mut parts = raw.trim().split('-');
    let day = parts.next()?;
    let mon = parts.next()?;
    let year = parts.next()?;
    if parts.next().is_some() || year.len() != 4 || !year.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let day_num: u8 = day.parse().ok()?;
    if !(1..=31).contains(&day_num) {
        return None;
    }
    let mon_num = month_to_num(mon)?;
    Some(format!("{year}-{mon_num}-{day_num:02}"))
}

fn extract_isin(line: &str) -> Option<String> {
    for token in line.split(|c: char| !c.is_ascii_alphanumeric()) {
        if token.len() == 12 && token.starts_with("INF") {
            return Some(token.to_string());
        }
    }
    None
}

/// Pure-Rust CAMS/KFintech CAS text extractor (zero Python required).
/// Parses folio headers, ISIN scheme lines, and dated transaction lines into exact integer units/paise.
pub fn parse_cas_text(text: &str) -> ParsedCasText {
    let mut current_folio = String::new();
    let mut current_isin = String::new();

    let mut schemes: Vec<CasSchemeSummary> = Vec::new();
    let mut transactions: Vec<ParsedTx> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(idx) = line.to_lowercase().find("folio no:") {
            let after = line[idx + "folio no:".len()..].trim();
            current_folio = after
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_matches('/')
                .to_string();
            continue;
        }

        if let Some(isin) = extract_isin(line) {
            current_isin = isin.clone();
            let current_scheme = line
                .split("ISIN:")
                .next()
                .unwrap_or(line)
                .trim()
                .trim_matches('-')
                .trim()
                .to_string();
            if !schemes
                .iter()
                .any(|s| s.folio_no == current_folio && s.isin == current_isin)
            {
                schemes.push(CasSchemeSummary {
                    folio_no: current_folio.clone(),
                    isin: current_isin.clone(),
                    scheme_name: current_scheme.clone(),
                    suggestion: suggest_bucket(&current_scheme),
                    transaction_count: 0,
                });
            }
            continue;
        }

        // Look for transaction lines starting with DD-Mon-YYYY
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 4 || current_isin.is_empty() {
            continue;
        }
        let Some(tx_date) = parse_cas_date(tokens[0]) else {
            continue;
        };

        // CAMS/KFintech rows typically end with: ... <amount> <units> <nav> <balance>
        // or <amount> <units>
        let lower = line.to_lowercase();
        let tx_type = if lower.contains("redemption")
            || lower.contains("switch out")
            || lower.contains("sell")
        {
            "SELL"
        } else if lower.contains("dividend") || lower.contains("idcw") {
            "DIVIDEND"
        } else {
            "BUY"
        };

        let mut numeric: Vec<&str> = tokens[1..]
            .iter()
            .copied()
            .filter(|t| {
                let cleaned = t.trim_matches(|c: char| c == '(' || c == ')' || c == ',');
                !cleaned.is_empty()
                    && cleaned
                        .chars()
                        .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
                    && cleaned.chars().any(|c| c.is_ascii_digit())
            })
            .collect();

        if numeric.len() >= 2 {
            // Strip parenthesized negatives cleanly.
            let raw_amt = numeric.remove(0).trim_matches(|c: char| c == '(' || c == ')');
            let raw_units = numeric.remove(0).trim_matches(|c: char| c == '(' || c == ')');

            let (Some(amount_paise), Some(units_micros)) = (
                parse_scaled_decimal(raw_amt, 2),
                parse_scaled_decimal(raw_units, 6),
            ) else {
                warnings.push(format!("Skipped unparseable CAS row: {line}"));
                continue;
            };

            transactions.push(ParsedTx {
                folio_no: current_folio.clone(),
                isin: current_isin.clone(),
                tx_date,
                tx_type: tx_type.to_string(),
                units_micros: units_micros.abs(),
                amount_paise: amount_paise.abs(),
            });

            if let Some(summary) = schemes
                .iter_mut()
                .find(|s| s.folio_no == current_folio && s.isin == current_isin)
            {
                summary.transaction_count += 1;
            }
        }
    }

    ParsedCasText {
        schemes,
        transactions,
        warnings,
    }
}

/// Hard safety caps to prevent PDF decompression bombs / OOM crashes.
pub const MAX_PDF_BYTES: usize = 15 * 1024 * 1024; // 15 MB
pub const MAX_PDF_PAGES: usize = 200;
pub const MAX_EXTRACTED_TEXT_BYTES: usize = 10 * 1024 * 1024; // 10 MB

/// Decrypts (if password-protected) and extracts text from a CAMS/KFintech CAS PDF in pure Rust.
/// Enforces strict size/page limits and isolates parser panics.
pub fn parse_cas_pdf_bytes(pdf_bytes: &[u8], password: &str) -> Result<ParsedCasText, String> {
    if pdf_bytes.len() > MAX_PDF_BYTES {
        return Err(format!(
            "PDF exceeds maximum allowed size of {} MB.",
            MAX_PDF_BYTES / (1024 * 1024)
        ));
    }

    let bytes = pdf_bytes.to_vec();
    let pw = zeroize::Zeroizing::new(password.to_string());

    let extracted = std::panic::catch_unwind(move || -> Result<String, String> {
        let mut doc =
            Document::load_mem(&bytes).map_err(|e| format!("Failed to load PDF: {e}"))?;

        if doc.is_encrypted() {
            doc.decrypt(pw.as_str())
                .map_err(|e| format!("Failed to decrypt PDF (check password): {e}"))?;
        }

        let page_numbers: Vec<u32> = doc.get_pages().keys().copied().collect();
        if page_numbers.is_empty() {
            return Err("PDF contains no readable pages.".to_string());
        }
        if page_numbers.len() > MAX_PDF_PAGES {
            return Err(format!(
                "PDF exceeds maximum allowed page count ({MAX_PDF_PAGES})."
            ));
        }

        let text = doc
            .extract_text(&page_numbers)
            .map_err(|e| format!("Failed to extract PDF text: {e}"))?;

        if text.len() > MAX_EXTRACTED_TEXT_BYTES {
            return Err("Extracted PDF text exceeds safety limit.".to_string());
        }
        Ok(text)
    })
    .map_err(|_| "PDF parser encountered an unexpected error on malformed input.".to_string())??;

    Ok(parse_cas_text(&extracted))
}

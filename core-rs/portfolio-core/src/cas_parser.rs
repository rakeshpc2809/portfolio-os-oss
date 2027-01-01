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
    let iso = format!("{year}-{mon_num}-{day_num:02}");
    crate::csv_import::is_iso_date(&iso).then_some(iso)
}

fn is_valid_mf_isin(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 12
        && &b[..3] == b"INF"
        && b.iter().all(|c| c.is_ascii_alphanumeric())
        && b[3..].iter().filter(|c| c.is_ascii_digit()).count() >= 4
}

fn extract_isin(line: &str) -> Option<String> {
    // Fast path: scan all alphanumeric tokens for a real 12-char Indian MF ISIN.
    for token in line.split(|c: char| !c.is_ascii_alphanumeric()) {
        let up = token.to_ascii_uppercase();
        if is_valid_mf_isin(&up) {
            return Some(up);
        }
        // Handle tokens where a prefix like "ISIN" is glued directly onto INF...
        for (pos, _) in up.match_indices("INF") {
            let cand = &up[pos..];
            if cand.len() >= 12 && is_valid_mf_isin(&cand[..12]) {
                return Some(cand[..12].to_string());
            }
        }
    }
    // Fallback: scan EVERY "INF" occurrence in case an earlier word like "Infrastructure" appears first.
    let upper = line.to_ascii_uppercase();
    for (pos, _) in upper.match_indices("INF") {
        let compact: String = upper[pos..]
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .take(12)
            .collect();
        if is_valid_mf_isin(&compact) {
            return Some(compact);
        }
    }
    None
}

fn extract_folio(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let after = if let Some(idx) = lower.find("folio no") {
        let rest = &line[idx + "folio no".len()..];
        rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ':' || c == '.')
    } else {
        let idx = lower.find("folio:")?;
        line[idx + "folio:".len()..].trim()
    };
    // Keep folio sub-account suffix without spaces (e.g. "12345678 / 90" -> "12345678/90")
    // so dedup matches broker CSV exports that keep "/90".
    let parts: Vec<&str> = after.split_whitespace().collect();
    let token = if parts.len() >= 3 && parts[1] == "/" {
        format!(
            "{}/{}",
            parts[0].trim_matches('/'),
            parts[2].trim_matches('/')
        )
    } else {
        parts
            .first()
            .copied()
            .unwrap_or("")
            .trim_matches('/')
            .to_string()
    };
    if token.is_empty() { None } else { Some(token) }
}

fn flush_cas_record(
    record: &str,
    folio_no: &str,
    isin: &str,
    tx_date: &str,
    schemes: &mut [CasSchemeSummary],
    transactions: &mut Vec<ParsedTx>,
    warnings: &mut Vec<String>,
) {
    if isin.is_empty() || record.is_empty() {
        return;
    }
    let lower = record.to_ascii_lowercase();
    if lower.contains("stamp duty")
        || lower.contains("stt paid")
        || lower.contains("opening unit")
        || lower.contains("closing unit")
        || lower.contains("nav on")
        || lower.contains("total cost")
        || lower.contains("market value")
        || lower.contains("valuation on")
        || lower.contains("***")
    {
        return;
    }

    let tx_type = if lower.contains("reinvest") {
        // Reinvested dividends/IDCW create new units -> BUY (must match csv_import.rs).
        "BUY"
    } else if lower.contains("redemption")
        || lower.contains("redeem")
        || lower.contains("switch out")
        || lower.contains("switch-out")
        || lower.contains("switchout")
        || lower.contains("stp out")
        || lower.contains("stp-out")
        || lower.contains("transfer out")
        || lower.contains("merger out")
        || lower.contains("sell")
        || lower.contains("swp")
    {
        "SELL"
    } else if lower.contains("dividend") || lower.contains("idcw") {
        "DIVIDEND"
    } else if lower.contains("purchase")
        || lower.contains("sip")
        || lower.contains("switch in")
        || lower.contains("switch-in")
        || lower.contains("switchin")
        || lower.contains("stp in")
        || lower.contains("stp-in")
        || lower.contains("transfer in")
        || lower.contains("allotment")
        || lower.contains("buy")
    {
        "BUY"
    } else {
        warnings.push(format!(
            "Skipped unrecognized CAS row for {isin} on {tx_date}."
        ));
        return;
    };
    let mut tx_type = tx_type;

    let numeric: Vec<&str> = record
        .split_whitespace()
        .filter(|t| {
            let cleaned = t.trim_matches(|c: char| c == '(' || c == ')' || c == ',');
            cleaned.contains('.')
                && cleaned
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == ',')
                && cleaned.chars().any(|c| c.is_ascii_digit())
        })
        .collect();

    if numeric.len() >= 2 {
        // CAMS/KFintech rows end strictly with: <Amount> <Units> <NAV> <Unit Balance>.
        // Read from the tail when >= 4 decimals exist so any decimal in the description
        // (e.g. "1.00%" or reference numbers) cannot shift Amount/Units.
        let (amt_token, units_token) = if numeric.len() >= 4 {
            let n = numeric.len();
            (numeric[n - 4], numeric[n - 3])
        } else {
            (numeric[0], numeric[1])
        };
        // CAMS/KFintech wrap outflows in parentheses `(1,234.56)` or prefix with `-`.
        // Always treat negative amount or units as SELL (catches SwitchOut/STP Out variants).
        let is_negative_flow = (amt_token.starts_with('(') && amt_token.ends_with(')'))
            || amt_token.starts_with('-')
            || (units_token.starts_with('(') && units_token.ends_with(')'))
            || units_token.starts_with('-');
        if is_negative_flow && tx_type == "BUY" {
            tx_type = "SELL";
        }
        let raw_amt = amt_token.trim_matches(|c: char| c == '(' || c == ')');
        let raw_units = units_token.trim_matches(|c: char| c == '(' || c == ')');

        let (Some(amount_paise), Some(units_micros)) = (
            parse_scaled_decimal(raw_amt, 2),
            parse_scaled_decimal(raw_units, 6),
        ) else {
            warnings.push(format!("Skipped unparseable CAS row on {tx_date}."));
            return;
        };

        transactions.push(ParsedTx {
            folio_no: folio_no.to_string(),
            isin: isin.to_string(),
            tx_date: tx_date.to_string(),
            tx_type: tx_type.to_string(),
            units_micros: units_micros.abs(),
            amount_paise: amount_paise.abs(),
        });

        if let Some(summary) = schemes
            .iter_mut()
            .find(|s| s.folio_no == folio_no && s.isin == isin)
        {
            summary.transaction_count += 1;
        }
    }
}

fn join_split_isin_lines(text: &str) -> Vec<String> {
    let raw: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let mut line = raw[i].to_string();
        let up = line.to_ascii_uppercase();
        // When lopdf breaks "ISIN:" onto its own line, merge up to the next 2 short fragments
        // so the full "ISIN: INF..." header sits on one line.
        if (up.ends_with("ISIN") || up.ends_with("ISIN:") || up == ":")
            && extract_isin(&line).is_none()
        {
            for _ in 0..2 {
                if i + 1 < raw.len() && extract_isin(&line).is_none() {
                    i += 1;
                    line.push(' ');
                    line.push_str(raw[i]);
                }
            }
        }
        out.push(line);
        i += 1;
    }
    out
}

/// Pure-Rust CAMS/KFintech CAS text extractor (zero Python required).
/// Parses folio headers, ISIN scheme lines, and single-line or multi-line wrapped
/// dated transaction records into exact integer units/paise.
pub fn parse_cas_text(text: &str) -> ParsedCasText {
    let mut current_folio = String::new();
    let mut current_isin = String::new();
    let mut pending_date: Option<String> = None;
    let mut pending_text = String::new();

    let mut schemes: Vec<CasSchemeSummary> = Vec::new();
    let mut transactions: Vec<ParsedTx> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    for line in join_split_isin_lines(text) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(folio) = extract_folio(line) {
            if let Some(d) = pending_date.take() {
                flush_cas_record(
                    &pending_text,
                    &current_folio,
                    &current_isin,
                    &d,
                    &mut schemes,
                    &mut transactions,
                    &mut warnings,
                );
                pending_text.clear();
            }
            current_folio = folio;
            continue;
        }

        if let Some(isin) = extract_isin(line) {
            if let Some(d) = pending_date.take() {
                flush_cas_record(
                    &pending_text,
                    &current_folio,
                    &current_isin,
                    &d,
                    &mut schemes,
                    &mut transactions,
                    &mut warnings,
                );
                pending_text.clear();
            }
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

        let first_tok = line.split_whitespace().next().unwrap_or("");
        if let Some(tx_date) = parse_cas_date(first_tok) {
            if let Some(d) = pending_date.take() {
                flush_cas_record(
                    &pending_text,
                    &current_folio,
                    &current_isin,
                    &d,
                    &mut schemes,
                    &mut transactions,
                    &mut warnings,
                );
                pending_text.clear();
            }
            pending_date = Some(tx_date);
            pending_text.push_str(line);
            continue;
        }

        if pending_date.is_some() {
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("closing unit")
                || lower.starts_with("total cost")
                || lower.starts_with("market value")
                || lower.starts_with("page ")
            {
                if let Some(d) = pending_date.take() {
                    flush_cas_record(
                        &pending_text,
                        &current_folio,
                        &current_isin,
                        &d,
                        &mut schemes,
                        &mut transactions,
                        &mut warnings,
                    );
                    pending_text.clear();
                }
            } else {
                pending_text.push(' ');
                pending_text.push_str(line);
            }
        }
    }

    if let Some(d) = pending_date.take() {
        flush_cas_record(
            &pending_text,
            &current_folio,
            &current_isin,
            &d,
            &mut schemes,
            &mut transactions,
            &mut warnings,
        );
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

/// Pipes an already-decrypted PDF through `pdftotext -layout - -` when available
/// (zero temp files, zero password on argv/procfs, zeroized decrypted bytes, 15s timeout).
fn extract_text_layout(doc: &mut Document, page_numbers: &[u32]) -> Result<String, String> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let mut raw_decrypted = Vec::new();
    if doc.save_to(&mut raw_decrypted).is_ok() {
        let decrypted = zeroize::Zeroizing::new(raw_decrypted);
        #[cfg(unix)]
        let pdftotext_bin = ["/usr/bin/pdftotext", "/usr/local/bin/pdftotext"]
            .into_iter()
            .find(|p| std::path::Path::new(p).is_file());
        #[cfg(not(unix))]
        let pdftotext_bin: Option<&str> = None;

        if let Some(bin) = pdftotext_bin
            && let Ok(mut child) = Command::new(bin)
                .args(["-layout", "-enc", "UTF-8", "-", "-"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
        {
            let writer = child.stdin.take().map(|mut stdin| {
                std::thread::spawn(move || {
                    let _ = stdin.write_all(&decrypted);
                })
            });

            let stdout = child.stdout.take();
            let reader = stdout.map(|s| {
                std::thread::spawn(move || {
                    let mut text = String::new();
                    let ok = s
                        .take(MAX_EXTRACTED_TEXT_BYTES as u64 + 1)
                        .read_to_string(&mut text)
                        .is_ok();
                    (ok, text)
                })
            });

            let deadline = Instant::now() + Duration::from_secs(15);
            let mut timed_out = false;
            let status_ok = loop {
                match child.try_wait() {
                    Ok(Some(status)) => break status.success(),
                    Ok(None) if Instant::now() >= deadline => {
                        let _ = child.kill();
                        let _ = child.wait();
                        timed_out = true;
                        break false;
                    }
                    Ok(None) => std::thread::sleep(Duration::from_millis(25)),
                    Err(_) => break false,
                }
            };

            if let Some(h) = writer {
                let _ = h.join();
            }
            if timed_out {
                return Err("CAS PDF text extraction timed out after 15s.".to_string());
            }
            if status_ok
                && let Some(r) = reader
                && let Ok((true, text)) = r.join()
                && !text.trim().is_empty()
            {
                return Ok(text);
            }
        }
    }

    doc.extract_text(page_numbers)
        .map_err(|e| format!("Failed to extract PDF text: {e}"))
}

/// Decrypts (if password-protected) and extracts text from a CAMS/KFintech CAS PDF.
/// Uses `lopdf` in-memory decryption, then `pdftotext -layout` (via stdin/stdout, no password
/// on argv) when installed, falling back to `lopdf::extract_text`.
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
        let mut doc = if pw.is_empty() {
            Document::load_mem(&bytes).map_err(|e| format!("Failed to load PDF: {e}"))?
        } else {
            Document::load_mem_with_options(&bytes, lopdf::LoadOptions::with_password(pw.as_str()))
                .map_err(|e| format!("Failed to load/decrypt PDF (check password): {e}"))?
        };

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

        let text = extract_text_layout(&mut doc, &page_numbers)?;

        if text.len() > MAX_EXTRACTED_TEXT_BYTES {
            return Err("Extracted PDF text exceeds safety limit.".to_string());
        }
        Ok(text)
    })
    .map_err(|_| "PDF parser encountered an unexpected error on malformed input.".to_string())??;

    let mut result = parse_cas_text(&extracted);
    // Remove the temporary shape-mask spam; just report concise counts if nothing matched.
    if result.schemes.is_empty() || result.transactions.is_empty() {
        let line_count = extracted.lines().filter(|l| !l.trim().is_empty()).count();
        let isin_lines = extracted
            .lines()
            .filter(|l| l.to_ascii_uppercase().contains("ISIN"))
            .count();
        let folio_lines = extracted
            .lines()
            .filter(|l| extract_folio(l).is_some())
            .count();
        let date_lines = extracted
            .lines()
            .filter(|l| {
                l.split_whitespace()
                    .next()
                    .and_then(parse_cas_date)
                    .is_some()
            })
            .count();
        result.warnings.push(format!(
            "CAS parse diagnostics: {} chars, {} lines, {} ISIN lines, {} folio lines, {} DD-Mon-YYYY lines, {} schemes, {} txns.",
            extracted.trim().len(), line_count, isin_lines, folio_lines, date_lines, result.schemes.len(), result.transactions.len()
        ));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wrapped_multiline_cas_rows_and_ignores_stamp_duty() {
        let cas = "\
Folio No : 12345678 / 90
Parag Parikh Flexi Cap - Direct Growth - ISIN:INF879O01027
15-Jan-2026
Purchase - SIP
10,000.00
120.500
82.9875
120.500
15-Jan-2026
*** Stamp Duty ***
0.50
20-Feb-2026
Redemption
(5,000.00)
(60.000)
83.3333
60.500
";
        let parsed = parse_cas_text(cas);
        assert_eq!(parsed.schemes.len(), 1);
        assert_eq!(parsed.transactions.len(), 2);
        assert_eq!(parsed.transactions[0].tx_type, "BUY");
        assert_eq!(parsed.transactions[0].amount_paise, 1_000_000);
        assert_eq!(parsed.transactions[0].units_micros, 120_500_000);
        assert_eq!(parsed.transactions[1].tx_type, "SELL");
        assert_eq!(parsed.transactions[1].amount_paise, 500_000);
        assert_eq!(parsed.transactions[1].units_micros, 60_000_000);
    }

    #[test]
    fn negative_parenthesized_units_and_switchout_classify_as_sell() {
        let cas = "\
Folio No: 11112222
Nippon India Consumption Fund - ISIN: INF204K01001
01-Jan-2026 Purchase 10,000.00 100.000 100.0000 100.000
15-Feb-2026 SwitchOut to Small Cap (10,500.00) (100.000) 105.0000 0.000
";
        let parsed = parse_cas_text(cas);
        assert_eq!(parsed.transactions.len(), 2);
        assert_eq!(parsed.transactions[0].tx_type, "BUY");
        assert_eq!(parsed.transactions[1].tx_type, "SELL");
        assert_eq!(parsed.transactions[1].units_micros, 100_000_000);
    }

    #[test]
    fn dividend_reinvestment_maps_to_buy_not_dividend() {
        let cas = "\
Folio No: 11112222
Test Fund - ISIN: INF204K01001
01-Jan-2026 IDCW Reinvestment 1,000.00 10.000 100.0000 10.000
15-Feb-2026 Dividend Payout 500.00 0.000 100.0000 10.000
";
        let parsed = parse_cas_text(cas);
        assert_eq!(parsed.transactions.len(), 2);
        assert_eq!(parsed.transactions[0].tx_type, "BUY");
        assert_eq!(parsed.transactions[1].tx_type, "DIVIDEND");
    }

    #[test]
    fn preserves_folio_sub_account_suffix_normalized() {
        let cas = "\
Folio No : 12345678 / 90
Test Fund - ISIN: INF204K01001
01-Jan-2026 Purchase 1,000.00 10.000 100.0000 10.000
";
        let parsed = parse_cas_text(cas);
        assert_eq!(parsed.schemes[0].folio_no, "12345678/90");
        assert_eq!(parsed.transactions[0].folio_no, "12345678/90");
    }
}

use serde::{Deserialize, Serialize};

/// Parsed mutual fund NAV entry stored in exact integer micros (scale 10^6, preserves 4+ decimal AMFI NAVs).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NavEntry {
    pub isin: String,
    pub nav_micros: i64,
    pub nav_date: String,
}

pub const NAV_STALE_DAYS: i64 = 3;

/// Returns `true` when there is no cached NAV date or the latest date is older than `NAV_STALE_DAYS`.
pub fn is_nav_date_stale(latest_nav_date: Option<&str>, today_iso: &str) -> bool {
    let Some(latest) = latest_nav_date else {
        return true;
    };
    crate::fifo::days_between_iso(latest, today_iso) > NAV_STALE_DAYS
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NavCacheStatus {
    pub cached_count: usize,
    pub latest_nav_date: Option<String>,
    pub stale: bool,
}

/// Parses an integer decimal string (e.g. "123.4567" or "45.6") into scaled `i64`
/// without going through `f64`. `scale` is the number of decimal digits (e.g. 2 for paise, 6 for micros).
pub fn parse_scaled_decimal(raw: &str, scale: u32) -> Option<i64> {
    let trimmed = raw.trim().replace(',', "");
    if trimmed.is_empty() {
        return None;
    }

    let (neg, unsigned) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest)
    } else {
        (false, trimmed.as_str())
    };

    let mut parts = unsigned.split('.');
    let int_part = parts.next()?;
    let frac_part = parts.next().unwrap_or("");
    if parts.next().is_some() {
        return None;
    }
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    if !int_part.chars().all(|c| c.is_ascii_digit())
        || !frac_part.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }

    let factor = 10_i64.checked_pow(scale)?;
    let whole: i64 = if int_part.is_empty() {
        0
    } else {
        int_part.parse().ok()?
    };

    let mut frac_val: i64 = 0;
    let frac_bytes = frac_part.as_bytes();
    for i in 0..(scale as usize) {
        frac_val = frac_val.checked_mul(10)?;
        if i < frac_bytes.len() {
            frac_val = frac_val.checked_add(i64::from(frac_bytes[i] - b'0'))?;
        }
    }

    let combined = whole.checked_mul(factor)?.checked_add(frac_val)?;
    Some(if neg { -combined } else { combined })
}

/// AMFI publishes `26-Dec-2026`; store ISO so `MAX(nav_date)` is chronological.
fn to_iso_date(raw: &str) -> Option<String> {
    if crate::csv_import::is_iso_date(raw) {
        return Some(raw.to_string());
    }
    const M: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut p = raw.split('-');
    let day: u32 = p.next()?.parse().ok()?;
    let mon = p.next()?;
    let month = M.iter().position(|m| m.eq_ignore_ascii_case(mon))? + 1;
    let iso = format!("{}-{month:02}-{day:02}", p.next()?);
    crate::csv_import::is_iso_date(&iso).then_some(iso)
}

/// Parses AMFI India's `NAVAll.txt` semicolon-delimited feed.
/// Supports both legacy 6-column format:
///   `Scheme Code;ISIN Div Payout/ISIN Growth;ISIN Div Reinvestment;Scheme Name;Net Asset Value;Date`
/// and the 8-column format (with `Plan;Option` inserted before `Net Asset Value`):
///   `Scheme Code;ISIN Div Payout/ ISIN Growth;ISIN Div Reinvestment;Scheme Name;Plan;Option;Net Asset Value;Date`
pub fn parse_amfi_nav_txt(body: &str) -> Vec<NavEntry> {
    let mut out = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Scheme Code") {
            continue;
        }
        let cols: Vec<&str> = trimmed.split(';').collect();
        if cols.len() < 6 {
            continue;
        }
        let isin_primary = cols[1].trim();
        let isin_reinv = cols[2].trim();
        // NAV and Date are always the last two columns in both 6-col and 8-col AMFI feeds.
        let nav_str = cols[cols.len() - 2].trim();
        let date_str = cols[cols.len() - 1].trim();

        let Some(nav_micros) = parse_scaled_decimal(nav_str, 6) else {
            continue;
        };
        let Some(date_str) = to_iso_date(date_str) else {
            continue;
        };
        if nav_micros <= 0 {
            continue;
        }

        if isin_primary.starts_with("INF") {
            out.push(NavEntry {
                isin: isin_primary.to_string(),
                nav_micros,
                nav_date: date_str.clone(),
            });
        }
        if isin_reinv.starts_with("INF") && isin_reinv != isin_primary {
            out.push(NavEntry {
                isin: isin_reinv.to_string(),
                nav_micros,
                nav_date: date_str.clone(),
            });
        }
    }
    out
}

/// Official public AMFI India daily NAV feed (zero API key required).
pub const AMFI_NAV_URL: &str = "https://portal.amfiindia.com/spages/NAVAll.txt";
pub const AMFI_NAV_FALLBACK_URL: &str = "https://www.amfiindia.com/spages/NAVAll.txt";
const MAX_NAV_BODY_BYTES: u64 = 15 * 1024 * 1024; // 15 MB hard cap

/// Fetches AMFI's daily `NAVAll.txt` feed synchronously using pure-Rust TLS
/// with explicit timeout, HTTPS-only redirects, User-Agent header, and a bounded body size.
pub fn fetch_amfi_nav_txt() -> Result<String, String> {
    use std::io::Read;
    use std::time::Duration;

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(5)
        .https_only(true)
        .build()
        .into();

    let mut last_err = String::new();
    for url in [AMFI_NAV_URL, AMFI_NAV_FALLBACK_URL] {
        match agent
            .get(url)
            .header("User-Agent", "Mozilla/5.0 (compatible; PortfolioOS/0.1)")
            .call()
        {
            Ok(mut response) => {
                let mut body = String::new();
                response
                    .body_mut()
                    .as_reader()
                    .take(MAX_NAV_BODY_BYTES)
                    .read_to_string(&mut body)
                    .map_err(|e| format!("Failed to read AMFI NAV response: {e}"))?;
                if !body.trim().is_empty() {
                    return Ok(body);
                }
                last_err = format!("AMFI returned an empty body from {url}");
            }
            Err(e) => {
                last_err = format!("Failed to fetch AMFI NAV feed from {url}: {e}");
            }
        }
    }
    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_scaled_decimal_handles_commas_signs_padding_and_overflow() {
        assert_eq!(parse_scaled_decimal(" 1,234.5678 ", 6), Some(1_234_567_800));
        assert_eq!(parse_scaled_decimal("+42.5", 2), Some(4_250));
        assert_eq!(parse_scaled_decimal("-10.259", 2), Some(-1_025));
        assert_eq!(parse_scaled_decimal(".5", 6), Some(500_000));
        assert_eq!(parse_scaled_decimal("1.2.3", 2), None);
        assert_eq!(parse_scaled_decimal("12a.34", 2), None);
        assert_eq!(parse_scaled_decimal("", 2), None);
        assert_eq!(parse_scaled_decimal("9999999999999999999", 6), None);
    }

    #[test]
    fn parse_amfi_nav_txt_supports_6_col_8_col_dual_isin_and_filters_invalid() {
        let sample = "\
Scheme Code;ISIN Div Payout/ISIN Growth;ISIN Div Reinvestment;Scheme Name;Net Asset Value;Date
119551;INF209K01157;INF209K01165;Legacy Dual Fund;123.4567;26-Dec-2026
120001;INF879O01027;INF879O01027;Same ISIN Fund;Direct;Growth;82.9875;26-Dec-2026
120002;-;-;No ISIN Fund;10.00;26-Dec-2026
120003;INF111111111;-;Zero NAV;0.00;26-Dec-2026
120004;INF222222222;-;Neg NAV;-5.00;26-Dec-2026
120005;INF333333333;-;Bad Date;10.00;31-Feb-2026

";
        let entries = parse_amfi_nav_txt(sample);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].isin, "INF209K01157");
        assert_eq!(entries[0].nav_micros, 123_456_700);
        assert_eq!(entries[0].nav_date, "2026-12-26");
        assert_eq!(entries[1].isin, "INF209K01165");
        assert_eq!(entries[2].isin, "INF879O01027");
        assert_eq!(entries[2].nav_micros, 82_987_500);
    }

    #[test]
    fn to_iso_date_parses_amfi_and_rejects_invalid_calendar_dates() {
        assert_eq!(to_iso_date("26-dec-2026").as_deref(), Some("2026-12-26"));
        assert_eq!(to_iso_date("2026-12-26").as_deref(), Some("2026-12-26"));
        assert_eq!(to_iso_date("31-Feb-2026"), None);
        assert_eq!(to_iso_date("29-Feb-2025"), None);
    }

    #[test]
    fn is_nav_date_stale_checks_threshold() {
        assert!(is_nav_date_stale(None, "2026-12-28"));
        assert!(!is_nav_date_stale(Some("2026-12-28"), "2026-12-28"));
        assert!(!is_nav_date_stale(Some("2026-12-25"), "2026-12-28"));
        assert!(is_nav_date_stale(Some("2026-12-24"), "2026-12-28"));
    }
}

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
/// without going through `f64` or allocating on the heap.
/// `scale` is the number of decimal digits (e.g. 2 for paise, 6 for micros).
pub fn parse_scaled_decimal(raw: &str, scale: u32) -> Option<i64> {
    let bytes = raw.trim().as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let (neg, rest) = match bytes[0] {
        b'-' => (true, &bytes[1..]),
        b'+' => (false, &bytes[1..]),
        _ => (false, bytes),
    };
    let mut whole: i64 = 0;
    let mut frac: i64 = 0;
    let mut frac_digits: u32 = 0;
    let mut seen_dot = false;
    let mut seen_digit = false;
    for &b in rest {
        match b {
            b',' => continue,
            b'.' if !seen_dot => seen_dot = true,
            b'0'..=b'9' => {
                seen_digit = true;
                let d = i64::from(b - b'0');
                if !seen_dot {
                    whole = whole.checked_mul(10)?.checked_add(d)?;
                } else if frac_digits < scale {
                    frac = frac.checked_mul(10)?.checked_add(d)?;
                    frac_digits += 1;
                }
            }
            _ => return None,
        }
    }
    if !seen_digit {
        return None;
    }
    let pad = 10_i64.checked_pow(scale - frac_digits)?;
    let factor = 10_i64.checked_pow(scale)?;
    let combined = whole
        .checked_mul(factor)?
        .checked_add(frac.checked_mul(pad)?)?;
    Some(if neg {
        combined.checked_neg()?
    } else {
        combined
    })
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
fn is_valid_mf_isin(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 12 && &b[..3] == b"INF" && b[3..].iter().all(|c| c.is_ascii_alphanumeric())
}

pub fn parse_amfi_nav_txt(body: &str) -> Vec<NavEntry> {
    let mut out = Vec::new();
    let mut last_raw_date = String::new();
    let mut last_iso_date = String::new();

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Scheme Code") {
            continue;
        }
        let mut iter = trimmed.split(';');
        let _col0 = iter.next();
        let Some(isin_primary) = iter.next().map(str::trim) else {
            continue;
        };
        let Some(isin_reinv) = iter.next().map(str::trim) else {
            continue;
        };
        let Some(_col3) = iter.next() else {
            continue;
        };
        let Some(mut prev) = iter.next().map(str::trim) else {
            continue;
        };
        let Some(mut last) = iter.next().map(str::trim) else {
            continue;
        };
        for col in iter {
            prev = last;
            last = col.trim();
        }

        let Some(nav_micros) = parse_scaled_decimal(prev, 6) else {
            continue;
        };
        if nav_micros <= 0 {
            continue;
        }
        let date_iso = if last == last_raw_date.as_str() {
            last_iso_date.clone()
        } else {
            let Some(iso) = to_iso_date(last) else {
                continue;
            };
            last_raw_date.clear();
            last_raw_date.push_str(last);
            last_iso_date = iso.clone();
            iso
        };

        if is_valid_mf_isin(isin_primary) {
            out.push(NavEntry {
                isin: isin_primary.to_string(),
                nav_micros,
                nav_date: date_iso.clone(),
            });
        }
        if is_valid_mf_isin(isin_reinv) && isin_reinv != isin_primary {
            out.push(NavEntry {
                isin: isin_reinv.to_string(),
                nav_micros,
                nav_date: date_iso,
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
                    .take(MAX_NAV_BODY_BYTES + 1)
                    .read_to_string(&mut body)
                    .map_err(|e| format!("Failed to read AMFI NAV response: {e}"))?;
                if body.len() as u64 > MAX_NAV_BODY_BYTES {
                    return Err("AMFI NAV response exceeds 15 MB safety cap.".to_string());
                }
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

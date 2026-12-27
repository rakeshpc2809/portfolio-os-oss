use serde::{Deserialize, Serialize};

/// Parsed mutual fund NAV entry stored in exact integer paise (zero float rounding).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NavEntry {
    pub isin: String,
    pub nav_paise: i64,
    pub nav_date: String,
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

/// Parses AMFI India's `NAVAll.txt` semicolon-delimited feed.
/// Format: `Scheme Code;ISIN Div Payout/ISIN Growth;ISIN Div Reinvestment;Scheme Name;Net Asset Value;Date`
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
        let nav_str = cols[4].trim();
        let date_str = cols[5].trim();

        let Some(nav_paise) = parse_scaled_decimal(nav_str, 2) else {
            continue;
        };
        if nav_paise <= 0 || date_str.is_empty() {
            continue;
        }

        if isin_primary.starts_with("INF") {
            out.push(NavEntry {
                isin: isin_primary.to_string(),
                nav_paise,
                nav_date: date_str.to_string(),
            });
        }
        if isin_reinv.starts_with("INF") && isin_reinv != isin_primary {
            out.push(NavEntry {
                isin: isin_reinv.to_string(),
                nav_paise,
                nav_date: date_str.to_string(),
            });
        }
    }
    out
}

/// Official public AMFI India daily NAV feed (zero API key required).
pub const AMFI_NAV_URL: &str = "https://www.amfiindia.com/spages/NAVAll.txt";
const MAX_NAV_BODY_BYTES: u64 = 15 * 1024 * 1024; // 15 MB hard cap

/// Fetches AMFI's daily `NAVAll.txt` feed synchronously using pure-Rust TLS
/// with explicit timeout, HTTPS-only redirects, and a bounded body size.
pub fn fetch_amfi_nav_txt() -> Result<String, String> {
    use std::io::Read;
    use std::time::Duration;

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .max_redirects(5)
        .https_only(true)
        .build()
        .into();

    let mut response = agent
        .get(AMFI_NAV_URL)
        .call()
        .map_err(|e| format!("Failed to fetch AMFI NAV feed: {e}"))?;

    let mut body = String::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_NAV_BODY_BYTES)
        .read_to_string(&mut body)
        .map_err(|e| format!("Failed to read AMFI NAV response: {e}"))?;
    Ok(body)
}

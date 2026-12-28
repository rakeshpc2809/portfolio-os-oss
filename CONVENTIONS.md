# Engineering Conventions & Domain Invariants

This document defines the non-negotiable engineering invariants for **Portfolio OS `v0.1.x`**.

## 1. Exact Integer Math
- Represent **currency** in integer `paise` (`i64`; ₹1.00 = `100`).
- Represent **mutual fund units** in integer `micros` (`i64`; 1.000000 unit = `1_000_000`).
- Represent **weights, target allocations, and tax rates** in integer basis points (`u16`/`i64`; 1% = `100` bps, total active targets = `10_000` bps).
- Use `i128` intermediates for multiplication/division to prevent overflow; never introduce `f64` for money, unit balances, or allocation sums. (`f64` is permitted only for numerical root-finding in XIRR display and chart rendering.)

## 2. Folio-Isolated FIFO & Holding Rules
- FIFO queues are strictly keyed by `(folio_no, isin)`. Units bought in one folio can never satisfy a redemption in another.
- Holding period thresholds (`fifo.rs`):
  - `EquityDomestic`: strictly more than **12 calendar months** for LTCG (Section 112A).
  - `Debt50Aa` acquired on/after `2023-04-01`: always taxed at slab rate (never LTCG).
  - `GoldSilverFof`, `OverseasFof`, `HybridMid`, `Custom`, `Unmapped`: conservatively require strictly more than **24 calendar months**.
- `IDCW` / dividend **reinvestment** rows must classify as `BUY` (before checking plain `dividend`/`idcw`), so reinvested units enter FIFO queues.
- Validate all ISO dates strictly (`YYYY-MM-DD`, leap-year and calendar-day aware) via `csv_import::is_iso_date`.
- Multiset deduplication must preserve legitimate identical same-day SIPs within a single import while skipping already-stored duplicates on re-import.

## 3. Rebalancer & Waterfall Safety
- `build_trim_waterfall` pulls lots only from `BucketRole::LegacyPhaseOut` and overweight active buckets—never from underweight or balanced buckets.
- Partial lot consumption mutates remaining queue units/value/gain in place so no lot is double-sold across tiers.
- When `tax_jurisdiction == TaxJurisdiction::None`, tax drag is `0` and Indian Section 112A caps are bypassed.

## 4. Fail-Closed Auth, Privacy & Security
- Zero personal data in git: never commit real folios, PANs, local home paths, `.db` files, `.env` files, or `.api_auth_token`.
- `portfolio-server` binds strictly to loopback (`127.0.0.1`, `localhost`, `::1`), enforces `Host` validation, and compares Bearer tokens in constant time (`subtle::ConstantTimeEq`).
- Generate auth tokens via `getrandom` (cross-platform CSPRNG) and write Unix token files with mode `0o600`.
- Keep Tauri CSP strict (`default-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`, `freezePrototype: true`). No external Google Fonts or CDN assets in `web/index.html`.
- Never register `/sw.js` inside Tauri desktop mode.
- Avoid `.unwrap()` / `.expect()` in non-test library/server runtime paths; return structured `Result` errors instead.

## 5. Verification Gate
Run before every commit/release:
```bash
just check
```
All four package manifests (`core-rs/Cargo.toml`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `web/package.json`) and internal `portfolio-core` path dependencies must stay in exact version parity (`./scripts/check_versions.sh`).

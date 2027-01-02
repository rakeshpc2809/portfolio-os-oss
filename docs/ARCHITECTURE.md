# Portfolio OS Architecture

Portfolio OS is a local-first, single-user personal portfolio rebalancer and Indian FIFO tax-lot tracker built with **Rust**, **Tauri v2**, and **Svelte 5**.

```text
┌─────────────────────────────────────────────────────────────────────────┐
│                             web/ (Svelte 5)                             │
│   5-Tab Workspace: Overview · Tax Lots · Projections · Buckets · Import  │
│        Zen Blur · Light/Dark Mode · web/src/lib/desktop-api.ts           │
└───────────────────┬──────────────────────────────────┬──────────────────┘
                    │ Tauri v2 IPC (in-process)        │ Optional HTTP (127.0.0.1)
                    ▼                                  ▼
┌────────────────────────────────────┐   ┌─────────────────────────────────┐
│         src-tauri/ (Desktop)       │   │  core-rs/portfolio-server/      │
│  Strict CSP · freezePrototype      │   │  Axum · 0600 Bearer Token       │
│  capabilities/default.json         │   │  Host DNS-rebinding guard       │
└───────────────────┬────────────────┘   └─────────────────┬───────────────┘
                    │                                      │
                    └──────────────────┬───────────────────┘
                                       ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                       core-rs/portfolio-core/                           │
│  SQLite (WAL) · Exact Integer Math · Multiset Dedup · AMFI NAV Sync     │
│  Folio-Isolated FIFO · XIRR · v3.0 Trim Waterfall & Deficit Router      │
│  Pure-Rust CAS PDF Parser (lopdf, zeroize, subprocess timeout)          │
└─────────────────────────────────────────────────────────────────────────┘
```

## Crates & Packages

### `core-rs/portfolio-core`
Pure Rust domain library with zero web framework dependencies:
- **SQLite Storage (`db.rs`):** Bundled `rusqlite` with WAL mode, atomic import batches (`undo_import_batch`), policy storage, and NAV cache.
- **Policy Engine (`policy.rs`):** Bucket definitions (`Active`, `LegacyPhaseOut`, `Excluded`), target weights summing strictly to `10_000` bps (`100.0%`), drift modes, tax categories (`EquityDomestic`, `Debt50Aa`, `GoldSilverFof`, `OverseasFof`, `HybridMid`, `Custom`, `Unmapped`), and `TaxJurisdiction` (`IN` / `NONE`).
- **Exact Integer Arithmetic:** All currency amounts are `i64` paise (₹1 = `100`), mutual fund units are `i64` micros (`1.000000` unit = `1_000_000`), and weights/rates are `u16`/`i64` basis points (`1%` = `100` bps). Intermediate products use `i128` to prevent overflow.
- **AMFI NAV Sync (`nav.rs`):** Parses legacy 6-column and portal 8-column `NAVAll.txt`, supports dual-ISIN rows, rejects invalid calendar dates and non-`INF` placeholders, and fetches over `ureq` + `rustls` with no API keys.
- **CSV & CAS PDF Import (`csv_import.rs`, `cas_parser.rs`):**
  - Header alias resolution, quoted CSV parsing, strict whole-word `normalize_tx_type`, and multiset deduplication (preserves legitimate same-day SIPs while skipping duplicates on re-import).
  - Password-protected CAMS/KFintech PDF parsing via `lopdf` with `zeroize::Zeroizing` buffers and optional `pdftotext` fallback bounded by a 15-second timeout.
- **FIFO Tax & XIRR Engine (`fifo.rs`):** Folio-isolated FIFO queues, category-specific holding periods (12m equity, 24m FoF/other, Sec 50AA slab post-`2023-04-01`), Indian FY Section 112A ₹1.25L exemption tracking, non-112A LTCG tracking, and Newton-Raphson + bisection XIRR.
- **Rebalancer & Trim Waterfall (`rebalance.rs`):** Routes fresh inflows to underweight active buckets; `build_trim_waterfall` prioritizes `LegacyPhaseOut` → `LossHarvest` → `LtcgWithinExemption` → `LtcgBeyondExemption` → `StcgUrgent` with mutable partial-lot accounting so no lot is double-sold.

### `core-rs/portfolio-server`
Optional headless loopback HTTP wrapper (`axum`):
- Refuses non-loopback bind hosts (`127.0.0.1`, `localhost`, `::1` only).
- Constant-time Bearer token auth (`subtle::ConstantTimeEq`) backed by `API_AUTH_TOKEN` or an auto-generated `0600` `.api_auth_token` file created using `getrandom`.
- Strict `Host` header validation against DNS rebinding.
- Raised request body limits (`15 MiB` for CSV/CAS commit/AMFI `NAVAll.txt`, `25 MiB` for CAS PDF parse).

### `src-tauri/`
Native cross-platform desktop shell (Linux `.AppImage`/`.deb`, macOS `.dmg`/`.app`, Windows `.msi`/`.exe`):
- Calls `portfolio-core` directly in-process over Tauri v2 IPC commands.
- Strict Content Security Policy (`default-src 'self'`, `connect-src ipc: http://ipc.localhost https://ipc.localhost`, `object-src 'none'`, `frame-ancestors 'none'`) with `freezePrototype: true`.
- Minimal permissions defined in `src-tauri/capabilities/default.json`.

### `web/`
Svelte 5 + TypeScript + Vite UI:
- Modular 5-tab workspace (`Overview`, `Tax Lots`, `Projections`, `Buckets`, `Import`).
- Dual-mode bridge (`web/src/lib/desktop-api.ts`) transparently routing between Tauri IPC and the optional HTTP server.
- Offline-first: zero external font CDN requests; service worker registration gated off inside Tauri desktop builds.
- **Light & Dark themes** (`data-theme`) and **Zen Blur** privacy mask (`••••••••`, currency-agnostic) across all numeric readouts.

## Security & Privacy Model
- Zero telemetry, zero analytics, zero cloud accounts.
- All financial data remains inside the local SQLite database (`tax_ledger.db`).
- Secrets (`.env`, `.api_auth_token`, `*.db`, `*.pdf`) are excluded via `.gitignore`.
- See [SECURITY.md](../SECURITY.md) for vulnerability reporting and supported versions.

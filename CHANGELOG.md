# Changelog

All notable changes to **Portfolio OS** are documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

## [0.2.2] - 2027-01-02

### Added
- **Fund-wise buy breakdown in Rebalance Waterfall:** Each bucket row with a suggested buy now expands inline sub-rows showing the exact `₹` allocation per fund (deficit-proportional when `weight_bps` are configured, equal split otherwise), before → after % share within the bucket, target weight, and % share of the bucket buy.

## [0.2.1] - 2027-01-02

### Added
- **In-app SQLite backup & restore:** Export an atomic `VACUUM INTO` ledger snapshot or restore a validated `.db` backup (magic header, `PRAGMA integrity_check`, schema version, and required tables) from **Import → Backup & Restore Ledger** in both Tauri desktop and local HTTP modes.
- **Intra-bucket fund allocations & drift bands:** Optional per-scheme `band_lower_bps` / `band_upper_bps` and validation in `portfolio-core` (`<= 10,000` bps sum per bucket), plus editable **Weight %**, **Band ±%**, **Split equally**, weight sum indicator, and live drift pills/bullet bars in `BucketsTab.svelte`.
- **Light & dark mode:** Complete OKLCH `:root[data-theme="light"]` token theme, CSP-safe initialization (`web/src/lib/state/theme.ts`), topbar Sun/Moon toggle, and Command Palette action.
- **Third-party notices & enriched SBOM:** `scripts/generate_notices.mjs` generates `THIRD_PARTY_NOTICES.txt` (452 Rust crates, 106 npm packages, plus OFL-1.1 font notices) bundled in `.deb`/installers alongside `LICENSE`, and enriches SPDX SBOM license metadata during release.
- **Security & quality workflows:** Reused `ci.yml` via `workflow_call` in `release.yml` (enforcing `cargo-deny`, `npm audit`, and `webkit-smoke` under `xvfb`), extracted `CHANGELOG.md` release notes automatically, and added `codeql.yml`, `scorecard.yml`, and `cargo-llvm-cov` coverage.
- **Expanded tax & rebalancer tests:** Added 13 new unit tests covering FY boundaries, leap-year/category holding periods, Section 70 matrices, multi-lot partial FIFO consumption, pre-FY25 exemption limits, XIRR accuracy, Finance Act 2024 tax drag, drift modes, dampening, and reconciliation-error guards (68 Rust tests total).

### Fixed
- **Backup script safety:** `scripts/backup_ledger.sh` now accepts `--db <path>` / `LEDGER_DB_PATH`, auto-detects the Tauri app database (`org.portfolioos.desktop/tax_ledger.db`), and exits `1` when the database is missing.
- **Pre-`2024-07-23` legacy debt holding period:** Fixed `is_long_term` in `fifo.rs` so pre-`2023-04-01` `Debt50Aa` lots sold before `2024-07-23` require `> 36` calendar months (and `> 24` months on/after `2024-07-23`).
- **Waterfall deferral reasons:** `build_trim_waterfall_for_buckets` now reports `₹0 tax budget` before exit-load checks when `allow_taxable = false`, and only flags `dampening` when a taxable lot is actually dampened or suppressed below `min_trade_paise`.
- **Stale docs & CI parity:** Updated `SECURITY.md` (`0.2.x`), `README.md` (`0.2.1` attestation example, 5 tabs, platform architectures, tag signing note), `docs/ARCHITECTURE.md` (5 tabs, light/dark mode), and `CONTRIBUTING.md` (`just check`), and extended `scripts/check_versions.sh` to enforce doc version parity.

## [0.2.0] - 2027-01-02

### Added
- **Full-bleed desktop cockpit shell:** Collapsible `224px` / `68px` `SidebarRail` (auto-collapses below `1120px`), sticky `52px` command bar, and fluid `max-width: 1760px` bento canvas.
- **Command Palette & shortcuts:** Native `<dialog>` `⌘K` / `Ctrl+K` palette filtering views, actions, and live portfolio schemes/ISINs, plus `1`–`5` view switching, `Z` Zen Blur, and `[` sidebar toggle.
- **Floating toasts with 1-click Undo:** `ToastViewport` + `toast.svelte.ts` queue surfacing immediate Undo actions after CSV/CAS commits.
- **Overview Hero Bento & Playable Rebalance Sandbox:** Asymmetric net worth pulse (`clamp(2.1rem, 2.8vw, 2.75rem)`), interactive hover SVG donut, paired slider + exact `₹` input with safe-band corridor and `subgrid` alignment, and collapsible `<details>` explanation.
- **Fund Performance & Tax Lot upgrades:** Tonal `oklch(from var(--bucket-color) ...)` intra-bucket shades, sort toggle (`Return %` / `Gain ₹` / `Value ₹`), missing-NAV footer, and `Xd → LTCG` cliff countdown pills in `TaxLotsTab.svelte`.
- **Responsive Projections SVG:** Full-width `360px` curve chart with gradient area fill, legend toggle/solo, and `userEditedSip` preservation (using pure-TS `charts.ts` — zero `d3-*` dependencies).

### Changed
- **Immutable policy draft editor:** `BucketsTab.svelte` now edits a cloned local draft with an `Unsaved changes` pill and `Revert` button, saving only on explicit click.
- **Self-contained Import tab:** `ImportTab.svelte` now owns its CSV/CAS/NAV form state (reduced from 23 props to 4) and uses a native `<dialog>` confirmation modal for clearing the ledger.
- **Typography & color hygiene:** Bumped base font to `15.5px`, removed all legacy Tokyo Night hex codes and sub-12px micro-labels, and tightened Zen Blur masking (including `₹` values in the Overview verdict banner).
- **Consolidated formatters:** Added `fmtUnits` and `fmtPct` to `web/src/lib/formatters.ts` and removed duplicate helpers from `portfolio-helpers.ts`.

### Fixed
- Eliminated `ResizeObserver loop` notifications in `ProjectionsTab.svelte` under WebKit2 4.1.
- Updated `scripts/smoke_freeze_prototype.py` selectors for the new cockpit layout and verified zero errors under `freezePrototype: true`.

## [0.1.9] - 2027-01-01

### Fixed
- **Tab-switch crash (`SIGSEGV`) in WebKitGTK 4.1:** Removed `document.startViewTransition(apply)` from `switchTab()` in `SetupRebalancePanel.svelte`, which triggered a NULL-pointer dereference inside the bundled `libwebkit2gtk-4.1.so.0` (and unhandled `InvalidStateError` rejections when hidden) despite having no `view-transition-name` CSS.
- **Debt Sec 50AA enum mismatch:** Fixed `BucketsTab.svelte` sending `DEBT_50_AA` instead of `DEBT50_AA`, which broke saving any policy containing a Debt Sec 50AA scheme (`422` deserialize error).
- **Chart edge-case guards:** Clamped donut segment fraction to `[0, 1]` in `DashboardCharts.svelte` and guarded `rect.width <= 0` in `ProjectionsTab.svelte`.

### Changed
- Upgraded `scripts/smoke_freeze_prototype.py` to mock populated Desktop IPC data and click through every tab, chart, tax-lot accordion, and projection crosshair under frozen built-in prototypes in WebKit2 4.1.

## [0.1.8] - 2027-01-01

### Fixed
- **Blank screen on startup with `freezePrototype: true`:** Replaced `d3-scale` / `d3-shape` in `ProjectionsTab.svelte` (which transitively pulled in `d3-color`, whose prototype setup throws `TypeError: Attempted to assign to readonly property.` under a frozen `Object.prototype`) with pure-TS helpers (`web/src/lib/charts.ts`) and removed `d3-array`, `d3-scale`, and `d3-shape` dependencies while keeping Tauri's `"freezePrototype": true` hardening enabled.

### Added
- Unit tests for chart scaling and monotone SVG path generation (`web/src/lib/charts.test.ts`).
- WebKit2 4.1 smoke test script (`scripts/smoke_freeze_prototype.py`) that verifies `web/dist` mounts with zero errors when built-in prototypes are frozen at document start.

## [0.1.7] - 2027-01-01

### Added
- **SIP Scenario Projector (`projector.rs` + `ProjectionsTab.svelte`):** Deterministic `i128` monthly compounding comparing Stop Now, Coast (`Stop After N Years`), Continue Current (auto-seeded from detected SIP), Annual Step-Up %, and Custom SIP across **Nominal**, **Today's ₹ (Real)**, and **Estimated Post-Tax** views with optional annual ₹1.25L March LTCG harvest step-up, `d3-scale`/`d3-shape` smooth curves, and `svelte/motion` `Spring` hover crosshair.
- **Section 70 asymmetric loss set-off (`fifo.rs`):** Intra-head netting + STCL → non-112A LTCG → 112A LTCG before exemption; LTCL never offsets STCG; CFL carry-forward fields (`unabsorbed_stcl_paise`, `unabsorbed_ltcl_paise`) exposed in UI.
- **Finance Act (No. 2) 2024 regime dispatch (`rebalance.rs`):** Pre/post-`2024-07-23` rate dispatch (`15%`/`10%` vs `20%`/`12.5%`), `₹1L` pre-FY25 vs `₹1.25L` FY25+ exemption, and configurable `marginal_slab_bps` (`0/5/10/15/20/30%`) selector in `BucketsTab.svelte`.
- **Visual craft & offline typography:** Self-hosted `Host Grotesk Variable` (incl. `₹`) and `Atkinson Hyperlegible Mono` (Latin 400/600, `slashed-zero`) WOFF2 subsets; CVD-safe OKLCH tokens (`--bucket-legacy`, `--bucket-gold`, `--state-warn`); interactive Donut chart; animated Rebalance Waterfall; Section 112A ₹1.25L exemption gauge bar; `@lucide/svelte` icons; View Transitions API on tab switches.
- **Unified root Cargo workspace:** Single `Cargo.toml` and `Cargo.lock` across `portfolio-core`, `portfolio-server`, and `src-tauri` (with `default-members` keeping `cargo test` fast without WebKitGTK).
- **Supply chain & CI:** Pinned `rust-toolchain.toml` (`1.94.1`), MSRV `1.88` CI check, and SPDX SBOM generation (`portfolio-os-sbom.spdx.json`) in `release.yml`.

### Fixed
- Per-bucket trim budgets (`HashMap<String, i64>`) in `get_workspace_snapshot` and `build_trim_waterfall_for_buckets` preventing underweight/balanced bucket sells and cross-bucket oversells.
- `plan_fresh_inflow` remainder sweep capped strictly at unmet deficits (no overshoot); `urgent = true` bypasses `taxable_trim_fraction_bps` dampening; `LossHarvest` guard uses Section 70 net fields; lowest gain/value ratio sorting inside taxable FIFO tiers.
- Resilient oversell reconciliation diagnostics (`reconciliation_errors`) surfaced persistently in the UI and excluded from trim waterfall.
- IST (`UTC+05:30`) FY rollover, exact multi-lot proceeds conservation, zero-gain LTCG lot deadlock fix, `min_trade_paise` / zero-unit sell guards, and negative-signed `SELL` CSV handling.
- Underwater cost-basis preservation and Year 1 double-exemption fix in `projector.rs`, plus bounds validation in `PolicyConfig::validate()`.
- Base64-encoded UTF-8 `x-cas-password-b64` header for non-ASCII CAS PDF passwords, `spawn_blocking` Tauri commands, raw binary CAS PDF IPC, `src-tauri` `[profile.release]`, `ureq` default-features trim, SQLite v2 indexes + `prepare_cached` + WAL tuning + filtered `load_nav_map`, and Dependabot root `/` Cargo entry.

### Removed
- Dormant `FireProfile` / `FireScenario` endpoints, `SpotlightCard.svelte`, and `CountUp.svelte`.

## [0.1.6] - 2026-12-31

### Fixed
- Synced `core-rs/Cargo.lock` and `src-tauri/Cargo.lock` with package versions (now `0.1.6`), updated `just bump` to refresh both lockfiles, and extended `scripts/check_versions.sh` to verify lockfile parity.
- Removed wall-clock dependency from `amfi_nav_parser_and_sqlite_cache` by asserting staleness on fixed dates.
- Gated `.github/workflows/release.yml` behind a `verify` job (`check_versions.sh`, `cargo fmt --check`, `cargo test --workspace --locked`, `clippy`, and `web` check/test/build) and passed `-- --locked` to Tauri builds.

### Added
- `SHA256SUMS.txt` generation and `actions/attest-build-provenance` attestation in `release.yml`, plus documented optional code-signing secrets.
- `rust-toolchain.toml` and `rust-version = "1.88"` MSRV declarations.
- `PRAGMA user_version` schema migration runner with migration tests in `db.rs`.
- `.github/CODEOWNERS` and structured GitHub issue templates.

### Changed
- Pinned all GitHub Actions in `ci.yml` to full 40-character commit SHAs, added `licenses` to `cargo-deny`, added `cargo fmt --check` to CI, and added `clippy` for `src-tauri`.
- Renamed `scripts/agy_quick_check.sh` to `scripts/repo_guard.sh` and wired it into CI.

## [0.1.5] - 2026-12-30

### Changed
- Redesigned Svelte 5 UI with OKLCH color system, cleaner hierarchy, and refined motion/polish.
- Bumped package manifests to `0.1.5`.

## [0.1.4] - 2026-12-28

### Added
- Version-drift guard script (`scripts/check_versions.sh`), `just check-versions`, and `just bump VERSION`.
- Pre-build release tag version assertion in `.github/workflows/release.yml`.
- `docs/ARCHITECTURE.md`, `CONVENTIONS.md`, `CHANGELOG.md`, and `docs/examples/README.md`.
- Modular Svelte 5 workspace architecture (4 tab components + pure TypeScript helpers).
- Expanded Rust module tests (`csv_import.rs`, `nav.rs`, regressions) and Vitest frontend test suite.

### Changed
- Synced all package versions (`core-rs/Cargo.toml`, `core-rs/portfolio-server/Cargo.toml`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `web/package.json`) to `0.1.4`.
- Updated `SECURITY.md` supported versions table to `0.1.x (latest)`.
- Pinned `@tauri-apps/cli` (`2.9.6`) as a `web/` devDependency and pinned GitHub Actions in `release.yml` to full 40-character commit SHAs.
- Cleaned `.gitignore` to remove legacy Java/Maven/Gradle/Python rules while keeping Rust, Node, SQLite, and secret ignores.
- Moved optional reference YAML configs from `config/` to `docs/examples/` and replaced `docs/OPTION_A_ARCHITECTURE.md` with `docs/ARCHITECTURE.md`.
- Hardened `portfolio-server` startup error handling (`main.rs`) to exit cleanly without panicking.

## [0.1.3] - 2026-12-28

### Security & Fixes
- Upgraded `rusqlite` to `0.41.1` (resolving `RUSTSEC-2026-0459`) and `getrandom` to `0.4`.
- Pinned internal `portfolio-core` path dependency versions for reproducible builds.
- Fixed `clippy::question-mark` warning.

## [0.1.2] - 2026-12-28

### Fixed
- Resolved CI Clippy lints, `cargo-deny` manifest inputs (`src-tauri/Cargo.toml`), and `tauri.conf.json` working directory paths for release builds.

## [0.1.1] - 2026-12-28

### Fixed
- Fixed `build_trim_waterfall` bucket scoping and mutable partial-lot accounting (preventing sells from underweight buckets and double-selling partial lots).
- Fixed CAS parser IDCW/dividend reinvestment classification (`BUY`) and preserved folio sub-account suffixes (`12345678/90`).
- Replaced `/dev/urandom` token generation with `getrandom` for Windows compatibility and enforced atomic `0600` token creation on Unix.
- Raised Axum body size limits for AMFI `NAVAll.txt` and bulk CSV/CAS commits.
- Removed external font CDN links and gated service worker registration off inside Tauri desktop builds.
- Removed leftover starter/legacy assets in `web/`.

## [0.1.0] - 2026-12-28

### Added
- Initial open-source pure-Rust (`core-rs/portfolio-core`, `core-rs/portfolio-server`) + Tauri v2 (`src-tauri/`) + Svelte 5 (`web/`) release.
- Exact integer arithmetic (`paise`, `micros`, `bps`), folio-isolated FIFO tax engine, Section 112A exemption tracking, AMFI 6- and 8-column `NAVAll.txt` sync, pure-Rust CAS PDF parser (`lopdf` + `zeroize`), XIRR, v3.0 trim waterfall and deficit routing, fund charts, and Zen Blur.
- Cross-platform Tauri v2 release workflow (Linux `.AppImage`/`.deb`, macOS `.dmg`/`.app`, Windows `.msi`/`.exe`).

# Changelog

All notable changes to **Portfolio OS** are documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

## [0.1.4] - Unreleased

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

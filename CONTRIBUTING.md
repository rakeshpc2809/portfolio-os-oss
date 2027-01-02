# Contributing to Portfolio OS

Thanks for your interest in contributing! Portfolio OS is a local-first personal portfolio rebalancer and Indian tax-lot (FIFO) app built with **Rust**, **Tauri v2**, and **Svelte 5**.

## Getting Started

1. **Fork and clone** the repository.
2. **Run the full check suite before opening a PR:**
   ```bash
   just check
   ```
   Or run each layer individually:
   - Repo guard & version parity: `./scripts/repo_guard.sh && ./scripts/check_versions.sh`
   - Rust core (`core-rs/`): `cargo fmt --all -- --check && cargo test --locked && cargo clippy --all-targets --locked -- -D warnings`
   - Tauri desktop shell (`src-tauri/`): `cargo check -p portfolio-os-desktop --locked && cargo clippy -p portfolio-os-desktop --all-targets --locked -- -D warnings`
   - Web UI (`web/`): `npm ci --ignore-scripts && npm run check && npm test && npm run build`
   - Third-party notices: `node scripts/generate_notices.mjs` (re-run whenever Rust or npm dependencies change)

## Guidelines

- Keep PRs small and focused on one change.
- Never commit personal financial data, folio numbers, PANs, birth dates, `.db` files, `.env` files, or API keys.
- Any tax-calculation or rebalancing changes must include unit tests covering exact integer math and edge cases (e.g., Indian FY boundaries, FIFO `(folio_no, isin)` isolation).
- Prefer plain-English labels and helpful tooltips in the UI.

## Disclaimer

Portfolio OS is for personal tracking and educational use only and does not constitute certified tax or investment advice.

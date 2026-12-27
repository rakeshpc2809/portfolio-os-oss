# Contributing to Portfolio OS

Thanks for your interest in contributing! Portfolio OS is a local-first personal portfolio rebalancer and Indian tax-lot (FIFO) app built with **Rust**, **Tauri v2**, and **Svelte 5**.

## Getting Started

1. **Fork and clone** the repository.
2. **Run the checks relevant to your change:**
   - Rust core (`core-rs/`): `cargo test --workspace`
   - Tauri desktop shell (`src-tauri/`): `cargo check`
   - Web UI (`web/`): `npm ci && npm run build`

## Guidelines

- Keep PRs small and focused on one change.
- Never commit personal financial data, folio numbers, PANs, birth dates, `.db` files, `.env` files, or API keys.
- Any tax-calculation or rebalancing changes must include unit tests covering exact integer math and edge cases (e.g., Indian FY boundaries, FIFO `(folio_no, isin)` isolation).
- Prefer plain-English labels and helpful tooltips in the UI.

## Disclaimer

Portfolio OS is for personal tracking and educational use only and does not constitute certified tax or investment advice.

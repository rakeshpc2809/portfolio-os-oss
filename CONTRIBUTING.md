# Contributing to Portfolio OS

Thanks for your interest in contributing! Portfolio OS is a local-first personal portfolio, Indian tax-lot FIFO, and rebalancing app transitioning to a lean Rust backend + friendly Svelte 5 UI.

## Getting Started

1. **Fork and clone** the repository.
2. **Copy example configs** (never commit personal data or `.env` files):
   ```bash
   cp .env.example .env
   cp core-node/rules/fire_profile.example.yaml core-node/rules/fire_profile.yaml
   cp config/sip_schedule.example.yaml config/sip_schedule.yaml
   ```
3. **Run the checks relevant to your change:**
   - Rust backend (`core-rs/`): `cargo test`
   - Java legacy core (`core-node/`): `just check` (or Maven test inside `core-node/`)
   - Web UI (`web/`): `npm run check && npm run build`
   - Python CAS parser (`quant-sidecar/`): `pytest`

## Guidelines

- Keep PRs small and focused on one change.
- Never commit personal financial data, folio numbers, PANs, birth dates, `.db` files, `.env` files, or API keys.
- Any tax-calculation changes must include unit tests covering the rule (e.g., Section 112A, Section 50AA, FIFO lot order).
- Prefer plain-English labels and helpful tooltips in the UI — hide advanced tax/quant controls behind **Pro Mode**.

## Financial Disclaimer

Portfolio OS is for personal tracking and educational use only and does not constitute certified tax or investment advice. Always verify tax filings with a qualified Chartered Accountant or official government portals.

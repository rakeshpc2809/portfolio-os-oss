# Portfolio OS

A local-first, low-memory personal portfolio rebalancer and Indian tax-lot (FIFO) tracker built with **Rust**, **Tauri v2**, and **Svelte 5**.

- **Rebalance-first:** Know in seconds which bucket is underweight and where your next investment should go.
- **Zero-file configuration:** Configure buckets, drift bands, minimum trade amounts, and goals inside the app (saved in local SQLite — no YAML editing required).
- **Offline-first & private:** Your financial data stays strictly on your machine. No cloud account, no ads, no telemetry.
- **Built-in AMFI NAV sync:** Fetches India's public daily `NAVAll.txt` directly in Rust with zero API keys and zero Python required.
- **Desktop app or local web:** Runs as a native **Tauri v2** desktop app (calling `portfolio-core` in-process over IPC) or via an optional `127.0.0.1` HTTP server.

> **Disclaimer:** Portfolio OS is for personal tracking and educational use only. It does **not** constitute certified tax or investment advice. Always verify tax filings with a qualified Chartered Accountant or official tax portals.

---

## Architecture

```text
portfolio-os/
├── core-rs/
│   ├── portfolio-core/     # Pure Rust library: SQLite, Policy, Rebalancer, CSV Import, AMFI NAV, FIFO Tax
│   └── portfolio-server/   # Optional localhost HTTP wrapper (127.0.0.1) for headless/companion use
├── src-tauri/              # Tauri v2 native desktop shell (in-process IPC to portfolio-core)
├── web/                    # Svelte 5 UI (Setup & Planner, Zen Blur Mode, Rebalance, Tax & Lots)
├── core-node/              # Legacy Java 21 / Spring Boot reference (being replaced by core-rs)
├── quant-sidecar/          # Optional Python CLI for CAMS/KFintech CAS PDF parsing
├── portfolio-android/      # Optional Kotlin / Jetpack Compose companion app
├── config/                 # Sample YAML templates (*.example.yaml) & public holiday calendar
├── systemd/                # Optional Linux systemd user unit templates (%h-relative)
└── docs/                   # Architecture & open-source roadmap
```

---

## Key Features

- **Configurable Policy Engine:** Choose a preset (*Balanced*, *Two-Fund*, *Conservative*) or customize your own buckets, target weights (validated to `100.0%` using exact integer basis points), and drift bands (`±5%`).
- **Role-Aware Buckets:** Separate `ACTIVE` target buckets from `LEGACY_PHASE_OUT` and `EXCLUDED` funds so old holdings or lock-ins never distort your rebalance math.
- **Interactive What-If Planner:** Drag the investment slider (or pick `₹10k` / `₹25k` / `₹50k` / `₹1L`) to preview *Before* vs. *After* allocation bars before investing.
- **Zero-Python CSV Import:** Paste or import broker CSVs with a dry-run diff preview (New rows, Duplicates skipped, Unmapped ISINs) and **1-click Undo Last Import**.
- **Strict FIFO Tax Estimator:** Section 45(2A) lot tracking keyed strictly by `(folio_no, isin)` with Indian Section 112A annual LTCG exemption tracking (set `tax_jurisdiction: "NONE"` for non-Indian portfolios).
- **Zen Blur Mode:** Mask all currency figures with one click while keeping percentages and drift bars visible.

---

## Quickstart

### Prerequisites
- **Rust** (stable, tested with `1.94+`)
- **Node.js** (`20+`) and `npm`
- **Linux only (for Tauri desktop build):** `webkit2gtk-4.1` dev libraries

### 1. Run Rust Core Tests
```bash
cd core-rs
cargo test --workspace
```

### 2. Build & Check Web UI
```bash
cd web
npm install
npm run check
npm run build
```

### 3. Verify Tauri v2 Desktop App
```bash
cd src-tauri
cargo check
```

To run the optional headless HTTP server (`127.0.0.1:8080`):
```bash
cd core-rs
cargo run -p portfolio-server
```

*(Optional configuration overrides live in `.env.example` — copy to `.env` only if you want custom paths or ports.)*

---

## Contributing & Security

- Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a PR.
- Report security or privacy issues privately following [SECURITY.md](SECURITY.md).
- Licensed under the [MIT License](LICENSE).

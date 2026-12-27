# Portfolio OS

A local-first, low-memory personal portfolio rebalancer and Indian tax-lot (FIFO) tracker built with **Rust**, **Tauri v2**, and **Svelte 5**.

- **Rebalance-first:** Know in seconds which bucket is underweight and where your next investment should go.
- **Zero-file configuration:** Configure buckets, drift bands, minimum trade amounts, and goals inside the app (saved in local SQLite — no YAML editing required).
- **Offline-first & private:** Your financial data stays strictly on your machine with zero cloud accounts, ads, or telemetry.
- **Built-in AMFI NAV sync:** Fetches India's public daily `NAVAll.txt` directly in Rust (`ureq` + `rustls`) with zero API keys and zero Python required.
- **Pure-Rust CAS PDF & CSV import:** Password-protected CAMS/KFintech CAS PDF parsing (`lopdf`, zeroized passwords, strict size/page caps) runs in-process inside the Tauri desktop app, and broker CSV dry-run diff previews with 1-click undo work in both desktop and local HTTP modes.
- **Desktop app or optional local HTTP:** Runs as a native **Tauri v2** desktop app (calling `portfolio-core` in-process over IPC) or via an optional `127.0.0.1` HTTP server with Bearer auth + DNS rebinding protection.

> **Disclaimer:** Portfolio OS is not a SEBI-registered Investment Adviser (RIA) or Research Analyst (RA), and does **not** constitute certified tax or investment advice under the Income Tax Act, 1961. Always reconcile outputs against official RTA (CAMS/KFintech) statements, Form 26AS/AIS, and a qualified Chartered Accountant.

---

## Architecture

```text
portfolio-os-oss/
├── core-rs/
│   ├── portfolio-core/     # Pure Rust library: SQLite, Policy, Rebalancer, CSV/CAS Import, AMFI NAV, FIFO Tax
│   └── portfolio-server/   # Optional localhost HTTP wrapper (127.0.0.1, Bearer auth + Host guard)
├── src-tauri/              # Tauri v2 native desktop shell (strict CSP, in-process IPC to portfolio-core)
├── web/                    # Svelte 5 UI (Dashboard Charts, Rebalance Waterfall, Setup & Planner, Zen Blur)
├── config/                 # Sample YAML templates (*.example.yaml) & public holiday calendar
├── scripts/                # Optional utility scripts
└── docs/                   # Architecture & open-source roadmap
```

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

### 2. Build Web UI
```bash
cd web
npm ci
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

---

## Contributing & Security

- Read [CONTRIBUTING.md](CONTRIBUTING.md) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- Report security or privacy issues privately following [SECURITY.md](SECURITY.md).
- Licensed under the [MIT License](LICENSE).

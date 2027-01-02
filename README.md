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

## Screenshots

All screenshots use synthetic demo data with **Zen Blur** enabled.

### Overview & Fund Performance
![Portfolio OS Overview](docs/screenshots/overview.png)

### Rebalance Waterfall & v3.0 Decision Flow
![Portfolio OS Rebalance Waterfall](docs/screenshots/rebalance-waterfall.png)

### FIFO Tax Lots & Section 112A Tracker
![Portfolio OS Tax Lots](docs/screenshots/tax-lots.png)

---

## Architecture

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [CONVENTIONS.md](CONVENTIONS.md) for full details and domain invariants.

```text
portfolio-os/
├── core-rs/
│   ├── portfolio-core/     # Pure Rust library: SQLite, Policy, Rebalancer, CSV/CAS Import, AMFI NAV, FIFO Tax
│   └── portfolio-server/   # Optional localhost HTTP wrapper (127.0.0.1, Bearer auth + Host guard)
├── src-tauri/              # Tauri v2 native desktop shell (strict CSP, in-process IPC to portfolio-core)
├── web/                    # Svelte 5 UI (5-tab workspace, Dashboard Charts, Rebalance Waterfall, Zen Blur)
├── scripts/                # Version-parity checker & SQLite backup helper
└── docs/                   # Architecture, optional reference configs (docs/examples/), screenshots
```

---

## Quickstart

### Prerequisites
- **Rust** (stable, tested with `1.94+`)
- **Node.js** (`22+`) and `npm`
- **Linux only (for Tauri desktop build):** `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`

### 1. Run All Checks (Version Parity, Rust Core, Tauri Shell, Web UI)
```bash
just check
```

Or run each layer individually:

```bash
# Rust core tests & clippy
cd core-rs && cargo test --workspace --locked

# Web UI install, type-check, tests, and build
cd web && npm ci --ignore-scripts && npm run check && npm test && npm run build

# Tauri v2 desktop shell check
cd src-tauri && cargo check --locked
```

### 2. Run Desktop Dev / Build (from repo root)
Using the pinned `@tauri-apps/cli` devDependency in `web/`:
```bash
npm --prefix web exec tauri -- dev
npm --prefix web exec tauri -- build
```

### 3. Run Optional Headless HTTP Server (`127.0.0.1:8080`)
```bash
cd core-rs
cargo run -p portfolio-server
```

---

## Verifying Downloads & Unsigned Installers

Release installers are currently **unsigned** (no Apple Developer ID or Windows Authenticode certificate configured yet). Release tags should be GPG/SSH signed (`git tag -s vX.Y.Z`) when maintainers have signing keys configured.

**Published platform architectures:**
- **Linux:** `x86_64` (`amd64` `.deb` and `.AppImage`)
- **macOS:** Apple Silicon (`aarch64` `.dmg`/`.app`)
- **Windows:** `x86_64` (`.msi` and NSIS `.exe`)

- **macOS Gatekeeper:** Right-click the app → **Open**, or run `xattr -cr /Applications/"Portfolio OS.app"` after verifying the checksum.
- **Windows SmartScreen:** Click **More info → Run anyway** only after verifying the checksum and provenance below.

Verify downloads against the published `SHA256SUMS.txt` and GitHub build provenance attestation:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
gh attestation verify Portfolio.OS_0.2.1_amd64.deb -R rakeshpc2809/portfolio-os-oss
```

---

## Releases & Documentation

- [CHANGELOG.md](CHANGELOG.md) — Release history (`v0.1.0`–`v0.2.0`).
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — System design and security boundaries.
- [CONVENTIONS.md](CONVENTIONS.md) — Exact integer math, FIFO rules, and contributor invariants.
- [docs/examples/](docs/examples/) — Optional reference YAML configs (Litestream, NSE holidays, sample SIP schedule).

## Contributing & Security

- Read [CONTRIBUTING.md](CONTRIBUTING.md) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- Report security or privacy issues privately following [SECURITY.md](SECURITY.md).
- Licensed under the [MIT License](LICENSE).

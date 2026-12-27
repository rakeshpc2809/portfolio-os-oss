# Option A Architecture & Open-Source Roadmap

This document tracks the transition of **Portfolio OS** from a multi-process Java/Spring Boot setup into a **single-binary, low-memory Rust backend (`core-rs/`) + beginner-friendly Svelte 5 UI (`web/`)** (optionally packaged with **Tauri** for desktop users on Linux, macOS, and Windows).

---

## Why Option A?

| Goal | How Option A Delivers It |
| :--- | :--- |
| **Minimal memory footprint** | Single Rust (`axum` + `rusqlite`) binary targeting ~15–40 MB idle RAM instead of a JVM heap. |
| **Friendly for basic users** | Keep & simplify the Svelte 5 web UI with wizards, drag-and-drop import, plain-English verdicts, and tooltips. |
| **Cross-platform** | Runs in any browser on `http://127.0.0.1:8080`, or wraps cleanly in Tauri later for Win/Mac/Linux installers. |
| **Optional heavy features** | Python CAS PDF parser (`quant-sidecar/parse_cas.py`), Gmail polling, mobile sync, and AI audit stay optional and off by default. |
| **Safe incremental migration** | `core-node/` stays intact while endpoints are ported slice-by-slice and verified against existing tests. |

---

## Target Directory Structure

```text
portfolio-os/
├── LICENSE                 # MIT License
├── README.md               # Beginner-friendly overview & quickstart
├── CONTRIBUTING.md         # Contribution guide & safety rules
├── SECURITY.md             # Private vulnerability reporting & privacy principles
├── .env.example            # Relative paths & safe placeholders
├── core-rs/                # New lean Rust backend (axum + rusqlite + rust-embed)
├── web/                    # Svelte 5 UI (Simple Mode default + Pro Mode toggle)
├── core-node/              # Existing Java 21 / Spring Boot backend (reference during migration)
├── quant-sidecar/          # On-demand Python CAS PDF parser & optional quant CLI
├── config/                 # Sample YAML templates (fire_profile, sip_schedule, holidays)
├── portfolio-android/      # Android companion app
├── scripts/                # Backup & market data helper scripts
├── systemd/                # Optional Linux systemd user unit templates (%h relative)
└── docs/                   # Technical documentation & this roadmap
```

---

## Beginner-Friendly UI Roadmap (`web/`)

1. **Try with Demo Data (1 click):** Instant sample portfolio so new users can explore before uploading real statements.
2. **First-Run Setup Wizard:** Collect retirement age, monthly SIP, and risk profile in the UI and save to `fire_profile.yaml` — zero manual YAML or `.env` editing.
3. **Drag-and-Drop CAS/CSV Import:** Drop a CAMS/KFintech PDF or CSV and review a plain-English preview before importing.
4. **Simple Mode (default) vs. Pro Mode (toggle):**
   - *Simple Mode:* Plain-English status ("Balanced", "Add ₹10,000 to Mid Cap", "₹X tax-free gain left this FY"), simple progress bars, and tooltips explaining Indian tax terms (Section 112A, LTCG, STCG, exit load).
   - *Pro Mode:* Full FIFO tax lots, K-Map / tax-harvest matrix, HMAC ledger verification, drawdown ladder, and `plan_digest`.
5. **In-App Settings Page:** Manage SIPs, target allocation sliders, and optional integrations (Gmail, Drive sync, AI).

---

## Backend Migration Slices (`core-node/` → `core-rs/`)

The existing `core-node` API surface spans only 5 controllers (~35 endpoints). Port in this order:

1. **Slice 1 — Foundation (current):** `core-rs/` scaffold (`axum`, `tokio`, `rusqlite` bundled, `serde`, `config.rs`, `db.rs`), `/api/v1/health`, `/api/v1/fire/profile` (GET/POST), and `/api/v1/demo/summary`.
2. **Slice 2 — Event Store & HMAC Ledger:** Port `SqliteEventStore` (append-only `tax_events` table + SHA-256 HMAC hash-chain verification).
3. **Slice 3 — Tax & FIFO Matching Engine:** Port `FifoMatcher`, `TaxClassifier` (Sec 112A / 112 / 50AA / 55(2)(ac) grandfathering), and `FundTierClassifier` — verify 1:1 against `core-node` golden tests.
4. **Slice 4 — Reports & Rebalancer:** Port `/reports/*`, `/rebalance/*`, `/fire/summary`, and ITR-2 CSV/ZIP exports.
5. **Slice 5 — Statement Ingestion & Optional Sync:** Invoke `quant-sidecar/parse_cas.py` on demand; add feature-gated mobile sync & AI audit.
6. **Slice 6 — Static UI Embedding / Tauri:** Serve `web/dist` directly from the single `core-rs` binary (and optionally add a `src-tauri/` wrapper for desktop installers).

---

## Before Flipping the GitHub Repo to Public

- Confirm no personal values remain in `core-node/rules/`, `config/`, or `docs/`.
- Remove unused internal review artifacts (`argon-evidence/`, `artifacts/`, etc.) if you don't want them published.
- Squash commit history into a clean initial commit if you don't want past personal config values visible in git history.

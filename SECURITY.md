# Security Policy

Portfolio OS handles sensitive personal financial data locally. Security and privacy are first-class priorities.

## Supported Versions

| Version | Supported |
| :--- | :--- |
| 0.2.x (latest) | Yes |
| 0.1.x | Security fixes only / upgrade recommended |
| < 0.1 | Best effort / unsupported |

## Reporting a Vulnerability

If you discover a security vulnerability, **please do not open a public GitHub issue**.

Instead, report it privately via GitHub Private Vulnerability Reporting / Security Advisories on this repository with:
- A brief description of the issue and its potential impact.
- Steps to reproduce or a proof of concept.
- Affected files/versions, if known.

## Response Targets

- **Initial acknowledgement:** within 72 hours.
- **Triage & severity assessment:** within 7 days.
- **Out of scope:** Physical access to an unlocked host OS where `tax_ledger.db` resides, or vulnerabilities in optional third-party tools not shipped by Portfolio OS.

## Security Principles

- **Local-first by default:** Desktop app runs in-process over Tauri IPC; optional HTTP server binds strictly to `127.0.0.1` and enforces `Host` validation + Bearer auth.
- **No PII in outbound sync:** Exported/synced payloads must never include PAN numbers, folio numbers, or email addresses.
- **Secrets stay out of git:** `.env`, `*.db`, `*.duckdb`, and credential files are gitignored. Never commit real tokens or statements.

## Regulatory & Tax Disclaimer

Portfolio OS is free, MIT-licensed open-source software that performs deterministic arithmetic based strictly on user-supplied portfolio rules and transaction data. It is **not** a SEBI-registered Investment Adviser (RIA) or Research Analyst (RA), does **not** execute trades, and does **not** constitute certified tax or legal advice under the Income Tax Act, 1961. Always reconcile outputs against official RTA (CAMS/KFintech) statements, Form 26AS/AIS, and a qualified Chartered Accountant prior to filing returns. All data is processed 100% locally on your device with zero telemetry.

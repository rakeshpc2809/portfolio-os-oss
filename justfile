# Portfolio OS Task Runner
# Requires 'just'

set dotenv-load := true

# Default: list available commands
default:
    @just --list

# Run all checks (repo guard, version parity, Rust core + clippy, Tauri shell, web UI + tests + build)
check: repo-guard check-versions test-core clippy-core check-tauri check-web test-web build-web

# Run repository security & hygiene guards
repo-guard:
    ./scripts/repo_guard.sh

# Regenerate THIRD_PARTY_NOTICES.txt from Cargo metadata and npm lockfile
notices:
    node scripts/generate_notices.mjs

# Run clippy across Rust core crates with warnings denied
clippy-core:
    cargo clippy --all-targets --locked -- -D warnings

# Verify all package manifests and Cargo.lock share the same version
check-versions:
    ./scripts/check_versions.sh

# Bump version across all manifests and Cargo.lock (usage: just bump 0.1.7)
bump VERSION:
    @set -euo pipefail; \
    v="{{VERSION}}"; v="${v#v}"; \
    sed -i 's/^version = "[^"]*"/version = "'"$v"'"/' Cargo.toml; \
    sed -i 's/^portfolio-core = { version = "[^"]*"/portfolio-core = { version = "'"$v"'"/' core-rs/portfolio-server/Cargo.toml src-tauri/Cargo.toml; \
    node -e "const fs=require('fs'); for (const p of ['src-tauri/tauri.conf.json','web/package.json']) { const j=JSON.parse(fs.readFileSync(p,'utf8')); j.version=process.argv[1]; fs.writeFileSync(p, JSON.stringify(j,null,2)+'\n'); }" "$v"; \
    cargo update -p portfolio-core -p portfolio-server -p portfolio-os-desktop; \
    ./scripts/check_versions.sh "$v"

# Run Rust core workspace tests (default-members: portfolio-core, portfolio-server)
test-core:
    cargo test --locked

# Type-check Tauri v2 desktop shell
check-tauri:
    cargo check -p portfolio-os-desktop --locked

# Run optional local HTTP server (127.0.0.1:8080)
run-server:
    cargo run -p portfolio-server

# Install web dependencies
install-web:
    cd web && npm ci

# Type-check web UI
check-web:
    cd web && npm run check

# Run web UI unit tests (Vitest)
test-web:
    cd web && npm test

# Build web UI
build-web:
    cd web && npm run build

# Run web dev server
dev-web:
    cd web && npm run dev

# Atomic local SQLite backup of primary tax ledger
backup:
    ./scripts/backup_ledger.sh

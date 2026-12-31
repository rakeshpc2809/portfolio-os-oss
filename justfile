# Portfolio OS Task Runner
# Requires 'just'

set dotenv-load := true

# Default: list available commands
default:
    @just --list

# Run all checks (version parity, Rust core, Tauri shell, web UI + tests)
check: check-versions test-core check-tauri check-web test-web

# Verify all package manifests share the same version
check-versions:
    ./scripts/check_versions.sh

# Bump version across all manifests (usage: just bump 0.1.5)
bump VERSION:
    @set -euo pipefail; \
    v="{{VERSION}}"; v="${v#v}"; \
    sed -i 's/^version = "[^"]*"/version = "'"$v"'"/' core-rs/Cargo.toml src-tauri/Cargo.toml; \
    sed -i 's/^portfolio-core = { version = "[^"]*"/portfolio-core = { version = "'"$v"'"/' core-rs/portfolio-server/Cargo.toml src-tauri/Cargo.toml; \
    node -e "const fs=require('fs'); for (const p of ['src-tauri/tauri.conf.json','web/package.json']) { const j=JSON.parse(fs.readFileSync(p,'utf8')); j.version=process.argv[1]; fs.writeFileSync(p, JSON.stringify(j,null,2)+'\n'); }" "$v"; \
    (cd core-rs && cargo update -p portfolio-core -p portfolio-server); \
    (cd src-tauri && cargo update -p portfolio-core -p portfolio-os-desktop); \
    ./scripts/check_versions.sh "$v"

# Run Rust core workspace tests
test-core:
    cd core-rs && cargo test --workspace --locked

# Type-check Tauri v2 desktop shell
check-tauri:
    cd src-tauri && cargo check --locked

# Run optional local HTTP server (127.0.0.1:8080)
run-server:
    cd core-rs && cargo run -p portfolio-server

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

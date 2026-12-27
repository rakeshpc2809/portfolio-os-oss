# Portfolio OS Task Runner
# Requires 'just'

set dotenv-load := true

# Default: list available commands
default:
    @just --list

# Run all checks (Rust core, Tauri shell, web UI)
check: test-core check-tauri check-web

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

# Build web UI
build-web:
    cd web && npm run build

# Run web dev server
dev-web:
    cd web && npm run dev

# Atomic local SQLite backup of primary tax ledger
backup:
    ./scripts/backup_ledger.sh

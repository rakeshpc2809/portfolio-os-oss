#!/usr/bin/env bash
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BACKUP_DIR="${BACKUP_DIR:-${REPO_DIR}/data/backups}"
DB_PATH="${LEDGER_DB_PATH:-}"
ALLOW_PLAINTEXT=false

usage() {
    cat <<'EOF'
Usage: backup_ledger.sh [--db <path>] [--backup-dir <dir>] [--plaintext] [db_path]

Creates an atomic, compressed SQLite backup of the Portfolio OS ledger database.
By default, auto-detects the Tauri desktop app database (org.portfolioos.desktop)
and falls back to <repo>/data/tax_ledger.db.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --plaintext)
            ALLOW_PLAINTEXT=true
            shift
            ;;
        --db)
            if [[ $# -lt 2 ]]; then
                echo "[-] --db requires a file path." >&2
                exit 1
            fi
            DB_PATH="$2"
            shift 2
            ;;
        --backup-dir)
            if [[ $# -lt 2 ]]; then
                echo "[-] --backup-dir requires a directory path." >&2
                exit 1
            fi
            BACKUP_DIR="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        -*)
            echo "[-] Unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
        *)
            if [[ -z "${DB_PATH}" ]]; then
                DB_PATH="$1"
                shift
            else
                echo "[-] Unexpected positional argument: $1" >&2
                usage >&2
                exit 1
            fi
            ;;
    esac
done

detect_default_db() {
    local candidates=()
    if [[ -n "${XDG_DATA_HOME:-}" ]]; then
        candidates+=("${XDG_DATA_HOME}/org.portfolioos.desktop/tax_ledger.db")
    fi
    if [[ -n "${HOME:-}" ]]; then
        candidates+=(
            "${HOME}/.local/share/org.portfolioos.desktop/tax_ledger.db"
            "${HOME}/Library/Application Support/org.portfolioos.desktop/tax_ledger.db"
        )
    fi
    if [[ -n "${APPDATA:-}" ]]; then
        candidates+=("${APPDATA}/org.portfolioos.desktop/tax_ledger.db")
    fi
    candidates+=("${REPO_DIR}/data/tax_ledger.db")

    for candidate in "${candidates[@]}"; do
        if [[ -f "${candidate}" ]]; then
            echo "${candidate}"
            return 0
        fi
    done
    # Default reported path if none found
    echo "${candidates[0]}"
    return 1
}

if [[ -z "${DB_PATH}" ]]; then
    DB_PATH="$(detect_default_db || true)"
fi

if [[ -z "${DB_PATH}" || ! -f "${DB_PATH}" ]]; then
    echo "[-] Ledger database not found at ${DB_PATH:-<none>}" >&2
    echo "    Pass --db <path> (or set LEDGER_DB_PATH) to specify the SQLite file." >&2
    exit 1
fi

mkdir -p "${BACKUP_DIR}"
chmod 700 "${BACKUP_DIR}"

TIMESTAMP="$(date +%Y%m%d_%H%M%S)"
DEST_DB="${BACKUP_DIR}/tax_ledger_${TIMESTAMP}.db"

echo "[*] Creating atomic SQLite backup from ${DB_PATH}..."
sqlite3 "${DB_PATH}" "VACUUM INTO '${DEST_DB}'"

if [[ -n "${BACKUP_ENCRYPTION_KEY:-}" ]]; then
    echo "[*] Encrypting backup with openssl enc (AES-256-CBC, dedicated BACKUP_ENCRYPTION_KEY)..."
    openssl enc -aes-256-cbc -salt -pbkdf2 -iter 200000 -in "${DEST_DB}" -out "${DEST_DB}.enc" -pass env:BACKUP_ENCRYPTION_KEY
    rm -f "${DEST_DB}"
    gzip -9 "${DEST_DB}.enc"
    chmod 600 "${DEST_DB}.enc.gz"
    echo "[+] Encrypted backup created: ${DEST_DB}.enc.gz"
elif [[ "${ALLOW_PLAINTEXT}" == "true" ]]; then
    echo "[!] Warning: --plaintext specified; writing unencrypted backup."
    gzip -9 "${DEST_DB}"
    chmod 600 "${DEST_DB}.gz"
    echo "[+] Compressed plaintext backup created: ${DEST_DB}.gz"
else
    rm -f "${DEST_DB}"
    echo "[-] Refusing to write an unencrypted backup. Set BACKUP_ENCRYPTION_KEY or pass --plaintext explicitly." >&2
    exit 1
fi

# Retention: Prune backups older than 30 days
find "${BACKUP_DIR}" -type f \( -name "tax_ledger_*.gz" -o -name "tax_ledger_*.db" \) -mtime +30 -delete
echo "[+] Backup complete."

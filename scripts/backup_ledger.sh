#!/usr/bin/env bash
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BACKUP_DIR="${REPO_DIR}/data/backups"
DB_PATH="${REPO_DIR}/data/tax_ledger.db"
ALLOW_PLAINTEXT=false

if [[ "${1:-}" == "--plaintext" ]]; then
    ALLOW_PLAINTEXT=true
fi

mkdir -p "${BACKUP_DIR}"
chmod 700 "${BACKUP_DIR}"

if [[ ! -f "${DB_PATH}" ]]; then
    echo "[-] Ledger database not found at ${DB_PATH}"
    exit 0
fi

TIMESTAMP="$(date +%Y%m%d_%H%M%S)"
DEST_DB="${BACKUP_DIR}/tax_ledger_${TIMESTAMP}.db"

echo "[*] Creating atomic SQLite backup..."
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
    echo "[-] Refusing to write an unencrypted backup. Set BACKUP_ENCRYPTION_KEY or pass --plaintext explicitly."
    exit 1
fi

# Retention: Prune backups older than 30 days
find "${BACKUP_DIR}" -type f \( -name "tax_ledger_*.gz" -o -name "tax_ledger_*.db" \) -mtime +30 -delete
echo "[+] Backup complete."

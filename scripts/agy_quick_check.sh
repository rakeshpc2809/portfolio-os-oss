#!/usr/bin/env bash
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
cd "$ROOT"

FAIL=0
err() { echo "[agy-guard] FAIL: $1" >&2; FAIL=1; }

# 1. Block sensitive/local files from being tracked or staged
FORBIDDEN_FILES="$(git ls-files --cached --others --exclude-standard | grep -E '(^|/)(\.env(\..*)?$|\.api_auth_token$)|(\.(db|db-wal|db-shm|pdf|zip)$)' | grep -vE '(^|/)\.env\.example$' || true)"
if [[ -n "$FORBIDDEN_FILES" ]]; then
  err "Sensitive or binary files are unignored/staged:"
  echo "$FORBIDDEN_FILES" >&2
fi

# 2. Block hardcoded local user paths & Indian PAN patterns in source/docs
SCAN_PATHS=()
for p in core-rs src-tauri web/src web/index.html docs config README.md SECURITY.md CONTRIBUTING.md; do
  [[ -e "$p" ]] && SCAN_PATHS+=("$p")
done

if [[ ${#SCAN_PATHS[@]} -gt 0 ]]; then
  PATH_HITS="$(grep -rnE --exclude='*.lock' --exclude-dir=target --exclude-dir=node_modules --exclude-dir=dist '(/home/[A-Za-z0-9._-]+/|/Users/[A-Za-z0-9._-]+/)' "${SCAN_PATHS[@]}" || true)"
  if [[ -n "$PATH_HITS" ]]; then
    err "Hardcoded local home path found:"
    echo "$PATH_HITS" >&2
  fi

  PAN_HITS="$(grep -rnE --exclude='*.lock' --exclude-dir=target --exclude-dir=node_modules --exclude-dir=dist '(^|[^A-Za-z0-9])[A-Z]{5}[0-9]{4}[A-Z]([^A-Za-z0-9]|$)' "${SCAN_PATHS[@]}" || true)"
  if [[ -n "$PAN_HITS" ]]; then
    err "Possible Indian PAN pattern found (remove real PII):"
    echo "$PAN_HITS" >&2
  fi
fi

# 3. Block new .unwrap() / .expect() outside #[cfg(test)] in Rust runtime code
while IFS= read -r -d '' rs_file; do
  HITS="$(awk '
    /^[[:space:]]*#\[cfg\(test\)\]/ { exit }
    /\.(unwrap|expect)\(/ && !/agy-allow-expect/ { printf "%s:%d:%s\n", FILENAME, NR, $0 }
  ' "$rs_file")"
  if [[ -n "$HITS" ]]; then
    err "Non-test unwrap()/expect() detected (handle Result or add // agy-allow-expect):"
    echo "$HITS" >&2
  fi
done < <(find core-rs/portfolio-core/src core-rs/portfolio-server/src src-tauri/src -type f -name '*.rs' -print0 2>/dev/null)

# 4. Enforce strict Tauri CSP & zero external CDN leaks in web/
if [[ -f src-tauri/tauri.conf.json ]] && grep -qE '"csp"[[:space:]]*:[[:space:]]*null' src-tauri/tauri.conf.json; then
  err "src-tauri/tauri.conf.json has csp: null (must keep strict CSP)."
fi

CDN_HITS="$(grep -rnE '(fonts\.googleapis\.com|fonts\.gstatic\.com|cdn\.jsdelivr\.net|unpkg\.com)' web/index.html web/src 2>/dev/null || true)"
if [[ -n "$CDN_HITS" ]]; then
  err "External CDN URL detected in web/ (violates offline-first / Tauri CSP):"
  echo "$CDN_HITS" >&2
fi

# 5. Check version parity across all 4 release manifests
extract_toml_ver() { awk -F'"' '/^version[[:space:]]*=/ { print $2; exit }' "$1"; }
extract_json_ver() { awk -F'"' '/"version"[[:space:]]*:/ { print $4; exit }' "$1"; }

V_CORE="$(extract_toml_ver core-rs/Cargo.toml)"
V_TAURI_TOML="$(extract_toml_ver src-tauri/Cargo.toml)"
V_TAURI_CONF="$(extract_json_ver src-tauri/tauri.conf.json)"
V_WEB="$(extract_json_ver web/package.json)"

if [[ "$V_CORE" != "$V_TAURI_TOML" || "$V_CORE" != "$V_TAURI_CONF" || "$V_CORE" != "$V_WEB" ]]; then
  err "Manifest version mismatch: core-rs=$V_CORE, src-tauri/Cargo.toml=$V_TAURI_TOML, tauri.conf.json=$V_TAURI_CONF, web/package.json=$V_WEB"
fi

if [[ "$FAIL" -ne 0 ]]; then
  exit 1
fi

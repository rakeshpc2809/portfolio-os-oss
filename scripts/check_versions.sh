#!/usr/bin/env bash
set -euo pipefail

extract_toml_version() {
  awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' "$1"
}

extract_json_version() {
  node -e "const fs = require('fs'); console.log(JSON.parse(fs.readFileSync(process.argv[1], 'utf8')).version);" "$1"
}

extract_lock_version() {
  awk -v pkg="$2" '
    $0 == "name = \"" pkg "\"" { found = 1; next }
    found && /^version[[:space:]]*=/ { split($0, a, "\""); print a[2]; exit }
  ' "$1"
}

v_workspace="$(extract_toml_version Cargo.toml)"
v_server_dep="$(awk -F'"' '/^portfolio-core[[:space:]]*=/{print $2; exit}' core-rs/portfolio-server/Cargo.toml)"
v_tauri_dep="$(awk -F'"' '/^portfolio-core[[:space:]]*=/{print $2; exit}' src-tauri/Cargo.toml)"
v_tauri_conf="$(extract_json_version src-tauri/tauri.conf.json)"
v_web="$(extract_json_version web/package.json)"
v_lock_core="$(extract_lock_version Cargo.lock portfolio-core)"
v_lock_server="$(extract_lock_version Cargo.lock portfolio-server)"
v_lock_tauri="$(extract_lock_version Cargo.lock portfolio-os-desktop)"

echo "Cargo.toml (workspace):           $v_workspace"
echo "core-rs/portfolio-server dep:     $v_server_dep"
echo "src-tauri/Cargo.toml core dep:    $v_tauri_dep"
echo "src-tauri/tauri.conf.json:        $v_tauri_conf"
echo "web/package.json:                 $v_web"
echo "Cargo.lock portfolio-core:        $v_lock_core"
echo "Cargo.lock portfolio-server:      $v_lock_server"
echo "Cargo.lock portfolio-os-desktop:  $v_lock_tauri"

expected="${1:-$v_workspace}"
expected="${expected#v}"

failed=0
for pair in \
  "Cargo.toml:$v_workspace" \
  "core-rs/portfolio-server/Cargo.toml (portfolio-core dep):$v_server_dep" \
  "src-tauri/Cargo.toml (portfolio-core dep):$v_tauri_dep" \
  "src-tauri/tauri.conf.json:$v_tauri_conf" \
  "web/package.json:$v_web" \
  "Cargo.lock (portfolio-core):$v_lock_core" \
  "Cargo.lock (portfolio-server):$v_lock_server" \
  "Cargo.lock (portfolio-os-desktop):$v_lock_tauri"; do
  name="${pair%%:*}"
  actual="${pair#*:}"
  if [[ "$actual" != "$expected" ]]; then
    echo "ERROR: $name has version '$actual', expected '$expected'" >&2
    failed=1
  fi
done

if [[ "$failed" -ne 0 ]]; then
  exit 1
fi

# Verify documentation references stay in sync with the current release version
major_minor="${expected%.*}"
if [[ -f SECURITY.md ]] && ! grep -qE "^\|[[:space:]]*${major_minor}\.x" SECURITY.md; then
  echo "ERROR: SECURITY.md does not list ${major_minor}.x as supported" >&2
  failed=1
fi
if [[ -f README.md ]] && ! grep -qF "Portfolio.OS_${expected}_amd64.deb" README.md; then
  echo "ERROR: README.md attestation example does not reference Portfolio.OS_${expected}_amd64.deb" >&2
  failed=1
fi

if [[ "$failed" -ne 0 ]]; then
  exit 1
fi
echo "OK: all versions and docs match $expected"

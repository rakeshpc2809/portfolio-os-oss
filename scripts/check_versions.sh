#!/usr/bin/env bash
set -euo pipefail

extract_toml_version() {
  awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' "$1"
}

extract_json_version() {
  node -e "const fs = require('fs'); console.log(JSON.parse(fs.readFileSync(process.argv[1], 'utf8')).version);" "$1"
}

v_core="$(extract_toml_version core-rs/Cargo.toml)"
v_server_dep="$(awk -F'"' '/^portfolio-core[[:space:]]*=/{print $2; exit}' core-rs/portfolio-server/Cargo.toml)"
v_tauri="$(extract_toml_version src-tauri/Cargo.toml)"
v_tauri_dep="$(awk -F'"' '/^portfolio-core[[:space:]]*=/{print $2; exit}' src-tauri/Cargo.toml)"
v_tauri_conf="$(extract_json_version src-tauri/tauri.conf.json)"
v_web="$(extract_json_version web/package.json)"

echo "core-rs/Cargo.toml:               $v_core"
echo "core-rs/portfolio-server dep:     $v_server_dep"
echo "src-tauri/Cargo.toml:             $v_tauri"
echo "src-tauri/Cargo.toml core dep:    $v_tauri_dep"
echo "src-tauri/tauri.conf.json:        $v_tauri_conf"
echo "web/package.json:                 $v_web"

expected="${1:-$v_core}"
expected="${expected#v}"

failed=0
for pair in \
  "core-rs/Cargo.toml:$v_core" \
  "core-rs/portfolio-server/Cargo.toml (portfolio-core dep):$v_server_dep" \
  "src-tauri/Cargo.toml:$v_tauri" \
  "src-tauri/Cargo.toml (portfolio-core dep):$v_tauri_dep" \
  "src-tauri/tauri.conf.json:$v_tauri_conf" \
  "web/package.json:$v_web"; do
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
echo "OK: all versions match $expected"

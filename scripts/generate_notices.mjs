#!/usr/bin/env node
/**
 * Generates THIRD_PARTY_NOTICES.txt and optionally enriches an SPDX JSON SBOM
 * with exact license identifiers collected from Cargo metadata and npm package-lock.json.
 *
 * Usage:
 *   node scripts/generate_notices.mjs
 *   node scripts/generate_notices.mjs --sbom portfolio-os-sbom.spdx.json
 */

import { execSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, '..');

function parseArgs(argv) {
  let sbomPath = null;
  let outPath = path.join(ROOT, 'THIRD_PARTY_NOTICES.txt');
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--sbom' && argv[i + 1]) {
      sbomPath = path.resolve(argv[i + 1]);
      i += 1;
    } else if (argv[i] === '--out' && argv[i + 1]) {
      outPath = path.resolve(argv[i + 1]);
      i += 1;
    }
  }
  return { sbomPath, outPath };
}

function collectRustPackages() {
  const raw = execSync('cargo metadata --format-version=1 --locked --no-deps', {
    cwd: ROOT,
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
  });
  let allMeta;
  try {
    allMeta = JSON.parse(
      execSync('cargo metadata --format-version=1 --locked', {
        cwd: ROOT,
        encoding: 'utf8',
        maxBuffer: 64 * 1024 * 1024,
      })
    );
  } catch {
    allMeta = JSON.parse(raw);
  }
  const pkgs = [];
  const seen = new Set();
  for (const pkg of allMeta.packages || []) {
    // Skip workspace root crates themselves
    if (pkg.source === null) continue;
    const key = `${pkg.name}@${pkg.version}`;
    if (seen.has(key)) continue;
    seen.add(key);
    pkgs.push({
      ecosystem: 'cargo',
      name: pkg.name,
      version: pkg.version,
      license: pkg.license || (pkg.license_file ? `Custom (${pkg.license_file})` : 'UNKNOWN'),
      repository: pkg.repository || '',
    });
  }
  pkgs.sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
  return pkgs;
}

function collectNpmPackages() {
  const lockPath = path.join(ROOT, 'web', 'package-lock.json');
  if (!fs.existsSync(lockPath)) return [];
  const lock = JSON.parse(fs.readFileSync(lockPath, 'utf8'));
  const pkgs = [];
  const seen = new Set();
  const entries = lock.packages || {};
  for (const [pkgPath, info] of Object.entries(entries)) {
    if (!pkgPath || !info.version) continue;
    const name = info.name || pkgPath.replace(/^.*node_modules\//, '');
    const key = `${name}@${info.version}`;
    if (seen.has(key)) continue;
    seen.add(key);
    let license = info.license || '';
    if (!license) {
      const pjPath = path.join(ROOT, 'web', pkgPath, 'package.json');
      if (fs.existsSync(pjPath)) {
        try {
          const pj = JSON.parse(fs.readFileSync(pjPath, 'utf8'));
          license = typeof pj.license === 'string' ? pj.license : (pj.license?.type || '');
        } catch {
          // ignore
        }
      }
    }
    pkgs.push({
      ecosystem: 'npm',
      name,
      version: info.version,
      license: license || 'UNKNOWN',
      repository: '',
    });
  }
  pkgs.sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
  return pkgs;
}

function buildNoticesText(rustPkgs, npmPkgs) {
  const lines = [
    'Portfolio OS — Third-Party Software & Font Notices',
    '====================================================',
    '',
    'Portfolio OS is licensed under the MIT License (see LICENSE).',
    'It bundles or depends on the following open-source libraries and fonts:',
    '',
    'Bundled Fonts',
    '-------------',
    '- Host Grotesk Variable (@fontsource-variable/host-grotesk) — SIL Open Font License 1.1 (OFL-1.1)',
    '- Atkinson Hyperlegible Mono (@fontsource/atkinson-hyperlegible-mono) — SIL Open Font License 1.1 (OFL-1.1)',
    '',
    `Rust Crates (${rustPkgs.length} packages)`,
    '----------------------------------------',
  ];

  for (const p of rustPkgs) {
    lines.push(`- ${p.name} ${p.version} — ${p.license}${p.repository ? ` (${p.repository})` : ''}`);
  }

  lines.push('');
  lines.push(`Web / npm Packages (${npmPkgs.length} packages)`);
  lines.push('----------------------------------------');
  for (const p of npmPkgs) {
    lines.push(`- ${p.name} ${p.version} — ${p.license}`);
  }
  lines.push('');
  return lines.join('\n');
}

function enrichSbom(sbomPath, rustPkgs, npmPkgs) {
  if (!fs.existsSync(sbomPath)) {
    throw new Error(`SBOM file not found: ${sbomPath}`);
  }
  const licenseByKey = new Map();
  for (const p of [...rustPkgs, ...npmPkgs]) {
    if (p.license && p.license !== 'UNKNOWN') {
      licenseByKey.set(`${p.name}@${p.version}`.toLowerCase(), p.license);
    }
  }

  const sbom = JSON.parse(fs.readFileSync(sbomPath, 'utf8'));
  let enriched = 0;
  let total = 0;
  for (const pkg of sbom.packages || []) {
    total += 1;
    const current = pkg.licenseConcluded || pkg.licenseDeclared || '';
    const isUnknown = !current || current === 'NOASSERTION' || current === 'NONE';
    if (!isUnknown) continue;
    const name = String(pkg.name || '');
    const version = String(pkg.versionInfo || '');
    const match = licenseByKey.get(`${name}@${version}`.toLowerCase());
    if (match) {
      pkg.licenseDeclared = match;
      if (!pkg.licenseConcluded || pkg.licenseConcluded === 'NOASSERTION') {
        pkg.licenseConcluded = match;
      }
      enriched += 1;
    }
  }
  fs.writeFileSync(sbomPath, JSON.stringify(sbom, null, 2) + '\n', 'utf8');
  console.log(`SBOM enrichment complete: updated ${enriched} of ${total} packages in ${sbomPath}`);
}

const { sbomPath, outPath } = parseArgs(process.argv.slice(2));
const rustPkgs = collectRustPackages();
const npmPkgs = collectNpmPackages();
const text = buildNoticesText(rustPkgs, npmPkgs);
fs.writeFileSync(outPath, text, 'utf8');
console.log(`Wrote ${outPath} (${rustPkgs.length} Rust crates, ${npmPkgs.length} npm packages)`);

if (sbomPath) {
  enrichSbom(sbomPath, rustPkgs, npmPkgs);
}

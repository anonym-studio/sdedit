// リリースタグに合わせて package.json / tauri.conf.json / Cargo.toml / Cargo.lock の版を同期する（R3-3）
import { readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const raw = process.argv[2] || process.env.TAG;
if (!raw) {
  console.error('Usage: node scripts/sync-version.mjs <version-or-tag>');
  process.exit(1);
}

const version = raw.replace(/^v/, '');
if (!/^[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.-]+)?$/.test(version)) {
  console.error(`Invalid SemVer version: ${raw}`);
  process.exit(1);
}

const root = process.cwd();

function replaceJsonVersion(relativePath) {
  const fullPath = path.join(root, relativePath);
  const content = readFileSync(fullPath, 'utf8');
  const updated = content.replace(/("version"\s*:\s*")[^"]+(")/, `$1${version}$2`);
  if (updated === content && !content.includes(`"version": "${version}"`)) {
    throw new Error(`Could not update version in ${relativePath}`);
  }
  writeFileSync(fullPath, updated, 'utf8');
}

function replaceCargoTomlVersion(relativePath) {
  const fullPath = path.join(root, relativePath);
  const content = readFileSync(fullPath, 'utf8');
  const updated = content.replace(
    /(\[package\][\s\S]*?\nversion\s*=\s*")[^"]+(")/,
    `$1${version}$2`,
  );
  if (updated === content && !content.includes(`version = "${version}"`)) {
    throw new Error(`Could not update version in ${relativePath}`);
  }
  writeFileSync(fullPath, updated, 'utf8');
}

function replaceCargoLockVersions(relativePath, packageNames) {
  const fullPath = path.join(root, relativePath);
  let content = readFileSync(fullPath, 'utf8');
  for (const name of packageNames) {
    const pattern = new RegExp(`(\\[\\[package\\]\\]\\r?\\nname = "${name}"\\r?\\nversion = ")[^"]+(")`, 'g');
    content = content.replace(pattern, `$1${version}$2`);
  }
  writeFileSync(fullPath, content, 'utf8');
}

replaceJsonVersion('package.json');
replaceJsonVersion('src-tauri/tauri.conf.json');
replaceCargoTomlVersion('src-tauri/Cargo.toml');
replaceCargoTomlVersion('cli/Cargo.toml');
replaceCargoLockVersions('src-tauri/Cargo.lock', ['sdedit', 'sdedit-control']);
replaceCargoLockVersions('cli/Cargo.lock', ['sdedit-control']);

console.log(`Synchronized package versions to ${version}`);

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

// 版の番号は、次に公開する版にそろえる（docs/process/git_workflow.md の4章）
const read = path => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const json = path => JSON.parse(read(path));
const lockVersion = (path, name) => new RegExp(`name = "${name}"\\r?\\nversion = "([^"]+)"`).exec(read(path))?.[1];
const version = json('package.json').version;

test('every file holds the same version', () => {
  const found = {
    'package-lock.json': json('package-lock.json').version,
    'package-lock.json packages': json('package-lock.json').packages[''].version,
    'tauri.conf.json': json('src-tauri/tauri.conf.json').version,
    'src-tauri/Cargo.toml': /^version = "([^"]+)"/m.exec(read('src-tauri/Cargo.toml'))?.[1],
    'cli/Cargo.toml': /^version = "([^"]+)"/m.exec(read('cli/Cargo.toml'))?.[1],
    'core/Cargo.toml': /^version = "([^"]+)"/m.exec(read('core/Cargo.toml'))?.[1],
    'native/Cargo.toml': /^version = "([^"]+)"/m.exec(read('native/Cargo.toml'))?.[1],
    'native/Cargo.lock': lockVersion('native/Cargo.lock', 'sdedit-native'),
    'native/Cargo.lock core': lockVersion('native/Cargo.lock', 'sdedit-core'),
    'core/Cargo.lock': lockVersion('core/Cargo.lock', 'sdedit-core'),
    'core/Cargo.lock control': lockVersion('core/Cargo.lock', 'sdedit-control'),
    'src-tauri/Cargo.lock core': lockVersion('src-tauri/Cargo.lock', 'sdedit-core'),
    'src-tauri/Cargo.lock': lockVersion('src-tauri/Cargo.lock', 'sdedit'),
    'src-tauri/Cargo.lock control': lockVersion('src-tauri/Cargo.lock', 'sdedit-control'),
    'cli/Cargo.lock': lockVersion('cli/Cargo.lock', 'sdedit-control'),
  };
  for (const [file, value] of Object.entries(found)) assert.equal(value, version, file);
});

test('the version is that of the release being prepared', () => {
  const changelog = read('CHANGELOG.md');
  const released = /^## \[(\d+\.\d+\.\d+)\]/m.exec(changelog)[1];
  const unreleased = /^## \[Unreleased\]\r?\n([\s\S]*?)^## \[/m.exec(changelog)?.[1].trim();
  const order = version.localeCompare(released, 'en', { numeric: true });
  assert.ok(unreleased ? order > 0 : order >= 0, `version ${version}, latest release ${released}`);
});

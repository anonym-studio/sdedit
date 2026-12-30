// Runs the same verification for every contributor, agent and platform.
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const npm = process.env.npm_execpath;

if (!npm) {
  console.error('Run this script with: npm run check');
  process.exit(2);
}
if (!existsSync(join(root, 'node_modules'))) {
  console.error('Dependencies are missing. Run: npm ci');
  process.exit(2);
}

const desktop = ['--manifest-path', 'src-tauri/Cargo.toml'];
const cli = ['--manifest-path', 'cli/Cargo.toml'];
const core = ['--manifest-path', 'core/Cargo.toml'];
const native = ['--manifest-path', 'native/Cargo.toml'];
const embedded = ['--features', 'custom-protocol'];

const steps = [
  { name: 'frontend build', command: process.execPath, args: [npm, 'run', 'build'] },
  { name: 'test (frontend)', command: process.execPath, args: [npm, 'run', 'test:frontend'] },
  { name: 'format (cli)', command: 'cargo', args: ['fmt', ...cli, '--check'] },
  { name: 'format (core)', command: 'cargo', args: ['fmt', ...core, '--check'] },
  { name: 'format (desktop)', command: 'cargo', args: ['fmt', ...desktop, '--check'] },
  { name: 'clippy (cli)', command: 'cargo', args: ['clippy', '--locked', ...cli, '--all-targets'] },
  { name: 'clippy (core)', command: 'cargo', args: ['clippy', '--locked', ...core, '--all-targets'] },
  { name: 'clippy (desktop)', command: 'cargo', args: ['clippy', '--locked', ...desktop, ...embedded, '--all-targets'], needsBuild: true },
  { name: 'test (cli)', command: 'cargo', args: ['test', '--locked', ...cli] },
  { name: 'test (core)', command: 'cargo', args: ['test', '--locked', ...core] },
  { name: 'test (desktop)', command: 'cargo', args: ['test', '--locked', ...desktop, ...embedded], needsBuild: true },
];

// The GPUI app (v0.2.0) targets macOS only.
if (process.platform === 'darwin') {
  steps.push(
    { name: 'format (native)', command: 'cargo', args: ['fmt', ...native, '--check'] },
    { name: 'clippy (native)', command: 'cargo', args: ['clippy', '--locked', ...native, '--all-targets'] },
    { name: 'test (native)', command: 'cargo', args: ['test', '--locked', ...native] },
  );
}

const results = [];
let built = true;
for (const step of steps) {
  if (step.needsBuild && !built) {
    results.push([step.name, 'skipped (frontend build failed)']);
    continue;
  }
  console.log(`\n== ${step.name}`);
  const run = spawnSync(step.command, step.args, { cwd: root, stdio: 'inherit' });
  if (run.error) console.error(run.error.message);
  const passed = run.status === 0;
  if (step.name === 'frontend build') built = passed;
  results.push([step.name, passed ? 'passed' : 'FAILED']);
}

console.log('\n== summary');
for (const [name, result] of results) console.log(`${name.padEnd(20)} ${result}`);
process.exit(results.every(([, result]) => result === 'passed') ? 0 : 1);

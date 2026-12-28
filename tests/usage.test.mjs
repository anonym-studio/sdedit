import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith('./') && !/\.[a-z]+$/i.test(specifier)) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const { buildStatusLinePreview } = await import('../src/services/agentHooks.ts');
const { checkedSettings } = await import('../src/services/settings.ts');
const { formatPercent, formatRemaining, highestWindow, leadingGroup, usageAgentForProcess, usageLevel, windowExpired } = await import('../src/services/usage.ts');

const base = { fontSize: 14, scrollback: 1000 };

test('US0: every agent is off in settings saved by an earlier version', () => {
  assert.deepEqual(checkedSettings(base).usage, {
    claude: { enabled: false, statusBar: true, terminal: true },
    codex: { enabled: false, statusBar: true, terminal: true, path: '' },
    antigravity: { enabled: false, statusBar: true, terminal: true, path: '', minutes: 15 },
  });
  const partial = checkedSettings({ ...base, usage: { codex: { enabled: true, path: '/data/codex' } } }).usage;
  assert.deepEqual(partial.codex, { enabled: true, statusBar: true, terminal: true, path: '/data/codex' });
  assert.equal(partial.claude.enabled, false);
  assert.equal(checkedSettings({ ...base, usage: { antigravity: { minutes: 0 } } }).usage.antigravity.minutes, 0);
});

test('US0: invalid usage settings are refused', () => {
  for (const usage of [
    { claude: { enabled: 'yes' } }, { claude: { statusBar: 1 } }, { claude: { terminal: 'no' } }, { codex: { path: 'relative' } },
    { antigravity: { minutes: 1 } }, { antigravity: { minutes: '15' } }, { antigravity: { path: '/a\nb' } },
  ]) assert.throws(() => checkedSettings({ ...base, usage }), /usage\./, JSON.stringify(usage));
});

test('US5: the highest limit that has not been reset is shown', () => {
  const window = (usedPercent, resetsAt) => ({ minutes: 300, label: null, usedPercent, resetsAt });
  const usage = { agent: 'antigravity', state: 'ok', observedAt: 1, error: null, groups: [
    { name: 'A', windows: [window(95, 10), window(20, 100)] }, { name: 'B', windows: [window(40, null)] },
  ] };
  assert.equal(highestWindow(usage, 50_000).group, 'B');
  assert.equal(highestWindow(usage, 5_000).window.usedPercent, 95);
  assert.equal(highestWindow({ ...usage, groups: [{ name: null, windows: [window(5, 10)] }] }, 10_000), undefined);
  assert.equal(windowExpired(window(0, null), 1e15), false);
  assert.deepEqual([69.9, 70, 90].map(usageLevel), ['normal', 'warning', 'high']);
  assert.deepEqual([0, 99.9, 100, 28.999999999].map(formatPercent), ['0%', '99%', '100%', '29%']);
  assert.deepEqual([30, 3600, 90_000].map(seconds => formatRemaining(seconds, 0)), ['1m', '1h 0m', '1d 1h']);
});

test('US6: a terminal shows the group closest to its limit for the agent it runs', () => {
  const window = (usedPercent, resetsAt) => ({ minutes: 300, label: null, usedPercent, resetsAt });
  const usage = { agent: 'antigravity', state: 'ok', observedAt: 1, error: null, groups: [
    { name: 'A', windows: [window(95, 10), window(20, 100)] }, { name: 'B', windows: [window(40, 100)] },
  ] };
  assert.equal(leadingGroup(usage, 5_000).name, 'A');
  assert.equal(leadingGroup(usage, 50_000).name, 'B');
  assert.equal(leadingGroup(usage, 200_000).name, 'A');
  assert.equal(leadingGroup({ ...usage, groups: [] }, 0), undefined);
  assert.deepEqual(['claude', 'codex', 'agy', 'Claude.exe', 'zsh', 'node', 'constructor', '', null].map(usageAgentForProcess),
    ['claude', 'codex', 'antigravity', 'claude', undefined, undefined, undefined, undefined, undefined]);
});

test('US1: the status line preview keeps other settings and is applied once', () => {
  const existing = JSON.stringify({ model: 'x', statusLine: { type: 'command', command: 'my-line', padding: 0 } });
  const first = buildStatusLinePreview(existing, false);
  assert.ok(first.ok);
  const merged = JSON.parse(first.merged);
  assert.equal(merged.model, 'x');
  assert.equal(merged.statusLine.padding, 0);
  assert.equal(buildStatusLinePreview(first.merged, false).merged, first.merged);
  assert.equal(buildStatusLinePreview(existing, true).ok, false);
  assert.equal(JSON.parse(buildStatusLinePreview('', true).merged).statusLine.command, 'wsctl statusline claude');
  for (const bad of ['{', '[]', '{"statusLine":"x"}', '{"statusLine":{"command":1}}']) assert.equal(buildStatusLinePreview(bad, false).ok, false, bad);
});

test('US1: the wrapped command runs unchanged inside and outside sdedit', { skip: process.platform === 'win32' }, () => {
  const directory = mkdtempSync(join(tmpdir(), 'sdedit-usage-'));
  try {
    // wsctl の代わり。渡されたコマンドを、印を付けて実行する
    writeFileSync(join(directory, 'wsctl'), '#!/bin/sh\nprintf "[wsctl]"\n[ -z "$3" ] || exec sh -c "$3"\n');
    chmodSync(join(directory, 'wsctl'), 0o755);
    const command = `v="it's"; printf '%s|' "$v" 'a "b" $HOME \\n'; cat`;
    const run = (text, env) => execFileSync('sh', ['-c', JSON.parse(text).statusLine.command], { input: 'INPUT', encoding: 'utf8', env });
    const direct = execFileSync('sh', ['-c', command], { input: 'INPUT', encoding: 'utf8' });
    const { merged } = buildStatusLinePreview(JSON.stringify({ statusLine: { command } }), false);
    const system = '/usr/bin:/bin';
    const inside = { PATH: `${directory}:${system}`, APP_PANE_ID: 'pane' };
    assert.equal(run(merged, inside), `[wsctl]${direct}`);
    assert.equal(run(merged, { PATH: `${directory}:${system}` }), direct);
    assert.equal(run(merged, { PATH: system, APP_PANE_ID: 'pane' }), direct);
    const empty = buildStatusLinePreview('', false).merged;
    // 標準入力を読まずに終わるので、入力を渡すと書き込みが EPIPE になることがある
    const runWithoutInput = env => execFileSync('sh', ['-c', JSON.parse(empty).statusLine.command], { encoding: 'utf8', env, stdio: ['ignore', 'pipe', 'pipe'] });
    assert.equal(runWithoutInput(inside), '[wsctl]');
    assert.equal(runWithoutInput({ PATH: system }), '');
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});

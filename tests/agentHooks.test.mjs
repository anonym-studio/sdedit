import test from 'node:test';
import assert from 'node:assert/strict';
import {
  agentHookTemplates,
  buildHookPreview,
  formatLineDiffPreview,
  mergeJsonHookPreview,
} from '../src/services/agentHooks.ts';

test('mergeJsonHookPreview appends to existing event hooks without replacing or duplicating them (B2)', () => {
  const claude = agentHookTemplates.find(item => item.id === 'claude-code');
  assert.ok(claude);
  assert.ok(claude.snippet.includes('wsctl hook claude'));

  const existing = JSON.stringify({
    permissions: { allow: ['Read'] },
    hooks: {
      Notification: [{ matcher: 'custom', hooks: [{ type: 'command', command: 'echo user-hook' }] }],
      PreToolUse: [],
    },
  }, null, 2);

  const first = mergeJsonHookPreview(existing, claude.snippet);
  assert.equal(first.ok, true);
  const parsed = JSON.parse(first.merged);
  assert.deepEqual(parsed.permissions, { allow: ['Read'] });
  assert.deepEqual(parsed.hooks.PreToolUse, []);
  // 既存の Notification フックが消されず、テンプレートのフックが追記される
  assert.equal(parsed.hooks.Notification.length, 2);
  assert.equal(parsed.hooks.Notification[0].hooks[0].command, 'echo user-hook');
  assert.ok(parsed.hooks.Notification[1].hooks[0].command.includes('wsctl hook claude waiting'));

  // 同じ内容をもう一度マージしても重複して増えない
  const second = mergeJsonHookPreview(first.merged, claude.snippet);
  assert.equal(second.ok, true);
  assert.equal(JSON.parse(second.merged).hooks.Notification.length, 2);

  const diff = formatLineDiffPreview(existing, first.merged);
  assert.ok(diff.includes('+'));
  assert.ok(diff.includes('wsctl hook claude'));
});

test('mergeJsonHookPreview reports an error on invalid JSON instead of overwriting (B2)', () => {
  const claude = agentHookTemplates.find(item => item.id === 'claude-code');
  assert.ok(claude);
  const result = mergeJsonHookPreview('{ invalid json', claude.snippet);
  assert.equal(result.ok, false);
  assert.ok(result.error);
});

test('buildHookPreview inserts TOML notify before the first table and rejects existing notify (B2)', () => {
  const codex = agentHookTemplates.find(item => item.id === 'codex-cli');
  assert.ok(codex);
  assert.ok(codex.snippet.includes('"wsctl", "hook", "codex"'));

  const existing = 'model = "gpt-5"\n\n[sandbox]\nmode = "workspace-write"\n';
  const merged = buildHookPreview(codex, existing);
  assert.equal(merged.ok, true);
  const notifyIndex = merged.merged.indexOf('notify =');
  const tableIndex = merged.merged.indexOf('[sandbox]');
  assert.ok(notifyIndex !== -1 && tableIndex !== -1 && notifyIndex < tableIndex);

  const conflict = buildHookPreview(codex, 'notify = ["echo", "hi"]\n[sandbox]\n');
  assert.equal(conflict.ok, false);
  assert.ok(conflict.error);
});

test('agentHookTemplates includes Claude Code, Gemini CLI, and Codex CLI presets (AG-03)', () => {
  const ids = agentHookTemplates.map(item => item.id);
  assert.deepEqual(ids, ['claude-code', 'gemini-cli', 'codex-cli']);
});

test('hook templates disclose unverified agent behavior and the external PATH prerequisite (R2, R3)', () => {
  for (const template of agentHookTemplates) {
    assert.match(template.descriptionEn, /not verified/i);
    assert.match(template.descriptionJa, /未確認/);
    assert.match(template.descriptionEn, /PATH/);
    assert.match(template.descriptionJa, /PATH/);
  }
});

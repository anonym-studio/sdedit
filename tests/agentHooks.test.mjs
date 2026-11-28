import test from 'node:test';
import assert from 'node:assert/strict';
import { agentHookTemplates, formatLineDiffPreview, mergeJsonHookPreview } from '../src/services/agentHooks.ts';

test('mergeJsonHookPreview preserves existing keys and merges hooks without mutating input (AG-03)', () => {
  const claude = agentHookTemplates.find(item => item.id === 'claude-code');
  assert.ok(claude);
  const existing = JSON.stringify({ permissions: { allow: ['Read'] }, hooks: { PreToolUse: [] } }, null, 2);
  const merged = mergeJsonHookPreview(existing, claude.snippet);
  const parsed = JSON.parse(merged);
  assert.deepEqual(parsed.permissions, { allow: ['Read'] });
  assert.deepEqual(parsed.hooks.PreToolUse, []);
  assert.ok(Array.isArray(parsed.hooks.Notification));
  assert.ok(Array.isArray(parsed.hooks.Stop));

  const diff = formatLineDiffPreview(existing, merged);
  assert.ok(diff.includes('+'));
  assert.ok(diff.includes('wsctl notify'));
});

test('agentHookTemplates includes Claude Code, Gemini CLI, and Codex CLI presets (AG-03)', () => {
  const ids = agentHookTemplates.map(item => item.id);
  assert.deepEqual(ids, ['claude-code', 'gemini-cli', 'codex-cli']);
});

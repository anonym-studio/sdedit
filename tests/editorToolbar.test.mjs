import assert from 'node:assert/strict';
import test from 'node:test';
import { checkedSettings } from '../src/services/settings.ts';
import { paletteCommands } from '../src/services/keybindingService.ts';

const base = { fontSize: 14, scrollback: 1000 };

test('GU3: the editor toolbar is shown unless the setting turns it off', () => {
  assert.equal(checkedSettings(base).editorShowToolbar, true);
  assert.equal(checkedSettings({ ...base, editorShowToolbar: false }).editorShowToolbar, false);
  assert.throws(() => checkedSettings({ ...base, editorShowToolbar: 'no' }), /editorShowToolbar/);
});

test('GU3: the command palette can toggle the editor toolbar', () => {
  const command = paletteCommands.find(item => item.id === 'toggle-editor-toolbar');
  assert.equal(command?.category, 'view');
  assert.equal(command?.availability, 'global');
});

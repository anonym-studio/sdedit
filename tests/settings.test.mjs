import assert from 'node:assert/strict';
import test from 'node:test';
import { checkedSettings, resolveUiTheme } from '../src/services/settings.ts';

test('checkedSettings fills defaults for legacy saved settings JSON', () => {
  const migrated = checkedSettings({
    fontSize: 15,
    scrollback: 2000,
    theme: 'dark',
    shellPath: '',
    language: 'ja',
  });
  assert.equal(migrated.uiTheme, 'dark');
  assert.equal(migrated.editorTheme, 'abyss');
  assert.equal(migrated.editorFontSize, 13);
  assert.equal(migrated.editorFontFamily, '');
  assert.equal(migrated.editorWordWrap, false);
  assert.equal(migrated.editorTrimTrailingWhitespace, false);
  assert.equal(migrated.editorInsertFinalNewline, false);
  assert.equal(migrated.editorAutoSave, 'off');
  assert.equal(migrated.terminalFontFamily, '');
  assert.equal(migrated.terminalPaneShortcuts, true);
  assert.equal(migrated.language, 'ja');
});

test('checkedSettings accepts custom UI, editor, and terminal themes and fonts', () => {
  const custom = checkedSettings({
    uiTheme: 'light',
    editorTheme: 'nord',
    editorFontSize: 16,
    editorFontFamily: 'JetBrains Mono, monospace',
    editorWordWrap: true,
    fontSize: 13,
    terminalFontFamily: 'MesloLGS NF, monospace',
    scrollback: 5000,
    theme: 'monokai',
    shellPath: '/bin/zsh',
    language: 'en',
    terminalPaneShortcuts: false,
  });
  assert.equal(custom.uiTheme, 'light');
  assert.equal(custom.editorTheme, 'nord');
  assert.equal(custom.editorFontSize, 16);
  assert.equal(custom.editorFontFamily, 'JetBrains Mono, monospace');
  assert.equal(custom.editorWordWrap, true);
  assert.equal(custom.terminalFontFamily, 'MesloLGS NF, monospace');
  assert.equal(custom.theme, 'monokai');
  assert.equal(custom.terminalPaneShortcuts, false);
});

test('checkedSettings rejects invalid theme names, font sizes, and control characters in font families', () => {
  assert.throws(() => checkedSettings({ fontSize: 14, scrollback: 1000, uiTheme: 'neon' }), /UI theme/);
  assert.throws(() => checkedSettings({ fontSize: 14, scrollback: 1000, editorTheme: 'unknown' }), /editor theme/);
  assert.throws(() => checkedSettings({ fontSize: 14, scrollback: 1000, editorFontSize: 4 }), /Editor font size/);
  assert.throws(() => checkedSettings({ fontSize: 14, scrollback: 1000, editorFontFamily: 'Mono\nInject' }), /Editor font family/);
  assert.throws(() => checkedSettings({ fontSize: 14, scrollback: 1000, terminalFontFamily: 'Mono\x00' }), /Terminal font family/);
  assert.throws(() => checkedSettings({ fontSize: 14, scrollback: 1000, editorAutoSave: 'always' }), /auto save/);
});

test('resolveUiTheme follows OS preference when set to system (VW-04)', () => {
  const sys = checkedSettings({ fontSize: 14, scrollback: 1000, uiTheme: 'system' });
  assert.equal(sys.uiTheme, 'system');
  assert.equal(resolveUiTheme('system', true), 'dark');
  assert.equal(resolveUiTheme('system', false), 'light');
  assert.equal(resolveUiTheme('midnight', false), 'midnight');

  const autoSave = checkedSettings({
    fontSize: 14,
    scrollback: 1000,
    editorAutoSave: 'afterDelay',
    editorFormatOnSave: true,
  });
  assert.equal(autoSave.editorAutoSave, 'afterDelay');
  assert.equal(autoSave.editorFormatOnSave, true);
});

import assert from 'node:assert/strict';
import test from 'node:test';
import {
  adjacentTabIndex,
  bindingToCodeMirrorKey,
  captureCommandCombo,
  captureShortcutBinding,
  detectShortcutConflicts,
  exportShortcutOverrides,
  findShortcutConflicts,
  formatShortcut,
  getCommandShortcuts,
  getDefaultShortcut,
  getEffectiveShortcut,
  getReservedShortcutReason,
  getShortcutRevision,
  importShortcutOverrides,
  matchesAppShortcut,
  matchesCommandShortcut,
  matchesFixedShortcut,
  matchNavigationShortcut,
  matchPaneShortcut,
  matchTabSwitchShortcut,
  matchWorksetShortcut,
  matchZoomShortcut,
  paletteCommands,
  reassignAppShortcut,
  resetAllAppShortcuts,
  resetAppShortcut,
  shortcutTooltip,
  setAppShortcut,
  setCommandShortcut,
  resetCommandShortcut,
} from '../src/services/keybindingService.ts';

function keyEvent(overrides = {}) {
  return {
    key: '',
    altKey: false,
    shiftKey: false,
    metaKey: false,
    ctrlKey: false,
    defaultPrevented: false,
    isComposing: false,
    target: { closest: () => null },
    ...overrides,
  };
}

const terminalTarget = {
  closest: selector => (selector === '.terminal-host' ? {} : null),
};

const editorTarget = {
  closest: selector => (selector === '.editor-source' ? {} : null),
};

test('terminal focus allows pane split and navigation shortcuts by default', () => {
  assert.deepEqual(
    matchPaneShortcut(keyEvent({ key: 'ArrowRight', altKey: true, shiftKey: true, target: terminalTarget }), true),
    { action: 'split', direction: 'right' },
  );
  assert.deepEqual(
    matchPaneShortcut(keyEvent({ key: 'ArrowDown', altKey: true, shiftKey: true, target: terminalTarget }), false),
    { action: 'split', direction: 'below' },
  );
  assert.deepEqual(
    matchPaneShortcut(keyEvent({ key: 'PageUp', altKey: true, target: terminalTarget }), true),
    { action: 'previous-pane' },
  );
  assert.deepEqual(
    matchPaneShortcut(keyEvent({ key: 'PageDown', altKey: true, target: terminalTarget }), false),
    { action: 'next-pane' },
  );
});

test('tooltip shortcuts use current bindings and platform notation (KB4)', () => {
  assert.equal(shortcutTooltip('Maximize Pane', 'zoom-pane', true), 'Maximize Pane (⌘⇧M)');
  assert.equal(shortcutTooltip('Maximize Pane', 'zoom-pane', false), 'Maximize Pane (Ctrl+Shift+M)');
  assert.equal(shortcutTooltip('Settings', 'settings', true), 'Settings');
  assert.equal(getEffectiveShortcut('go-to-line', true), 'Control+KeyG');
  assert.equal(formatShortcut(getEffectiveShortcut('navigate-back', false), false), 'Alt+Left');
});

test('tooltip shortcut updates immediately when a configurable binding changes (KB4)', () => {
  const original = globalThis.localStorage;
  const values = new Map();
  globalThis.localStorage = {
    getItem: key => values.get(key) ?? null,
    setItem: (key, value) => values.set(key, value),
    removeItem: key => values.delete(key),
  };
  try {
    const revision = getShortcutRevision();
    setCommandShortcut('zoom-pane', 'Alt+Shift+M');
    assert.equal(shortcutTooltip('Maximize Pane', 'zoom-pane', true), 'Maximize Pane (⌘⌥⇧M)');
    assert.equal(getShortcutRevision(), revision + 1);
    resetCommandShortcut('zoom-pane');
    assert.equal(shortcutTooltip('Maximize Pane', 'zoom-pane', true), 'Maximize Pane (⌘⇧M)');
  } finally {
    if (original === undefined) delete globalThis.localStorage;
    else globalThis.localStorage = original;
  }
});

test('palette command definitions have unique IDs and platform defaults (KB1)', () => {
  const ids = paletteCommands.map(command => command.id);
  assert.equal(new Set(ids).size, ids.length);
  assert.equal(ids[0], 'open-folder');
  assert.equal(paletteCommands.filter(command => command.availability === 'global').length, 21);
  assert.equal(getDefaultShortcut('new-window', true), 'Meta+Shift+KeyN');
  assert.equal(getDefaultShortcut('new-window', false), 'Control+Shift+KeyN');
  assert.equal(getDefaultShortcut('save-as', true), 'Meta+Shift+KeyS');
  assert.equal(getDefaultShortcut('go-to-line', true), 'Control+KeyG');
  assert.equal(getDefaultShortcut('terminal-find', false), null);
  assert.deepEqual(getCommandShortcuts(), {
    'quick-open': 'P', palette: 'Shift+P', search: 'Shift+F',
    'next-attention': 'Shift+J', 'zoom-pane': 'Shift+M',
    'toggle-explorer': 'B', 'close-tab': 'W', 'save-all': 'Alt+S',
  });
  assert.equal(matchesAppShortcut(keyEvent({ code: 'KeyN', metaKey: true }), 'new-file', true), true);
  assert.equal(matchesAppShortcut(keyEvent({ code: 'KeyN', metaKey: true, isComposing: true }), 'new-file', true), false);
});

test('matchWorksetShortcut handles platform defaults, physical digits, and AltGr guard (TG2)', () => {
  // macOS: Cmd+1..9, Cmd+Option+Left/Right, Cmd+Shift+E
  assert.deepEqual(matchWorksetShortcut(keyEvent({ code: 'Digit1', metaKey: true }), true), { action: 'select', index: 0 });
  assert.deepEqual(matchWorksetShortcut(keyEvent({ code: 'Digit9', metaKey: true }), true), { action: 'select', index: 8 });
  assert.deepEqual(matchWorksetShortcut(keyEvent({ code: 'ArrowLeft', metaKey: true, altKey: true }), true), { action: 'previous' });
  assert.deepEqual(matchWorksetShortcut(keyEvent({ code: 'ArrowRight', metaKey: true, altKey: true }), true), { action: 'next' });
  assert.deepEqual(matchWorksetShortcut(keyEvent({ code: 'KeyE', metaKey: true, shiftKey: true }), true), { action: 'switch' });

  // Windows / Linux: Ctrl+Alt+1..9, Ctrl+Alt+PageUp/PageDown, Ctrl+Shift+E
  assert.deepEqual(matchWorksetShortcut(keyEvent({ code: 'Digit3', ctrlKey: true, altKey: true }), false), { action: 'select', index: 2 });
  assert.deepEqual(matchWorksetShortcut(keyEvent({ code: 'PageUp', ctrlKey: true, altKey: true }), false), { action: 'previous' });
  assert.deepEqual(matchWorksetShortcut(keyEvent({ code: 'PageDown', ctrlKey: true, altKey: true }), false), { action: 'next' });
  assert.deepEqual(matchWorksetShortcut(keyEvent({ code: 'KeyE', ctrlKey: true, shiftKey: true }), false), { action: 'switch' });

  // AltGr 状態では切り替えない
  assert.equal(
    matchWorksetShortcut({
      ...keyEvent({ code: 'Digit2', ctrlKey: true, altKey: true }),
      getModifierState: key => key === 'AltGraph',
    }, false),
    undefined,
  );
  // IME 変換中は切り替えない
  assert.equal(matchWorksetShortcut(keyEvent({ code: 'Digit1', metaKey: true, isComposing: true }), true), undefined);
});

test('v2 shortcuts support capture, reservation, conflict reassignment, clearing, and v1 migration (KB2)', () => {
  const store = new Map();
  const original = globalThis.localStorage;
  globalThis.localStorage = {
    getItem: key => (store.has(key) ? store.get(key) : null),
    setItem: (key, value) => { store.set(key, String(value)); },
    removeItem: key => { store.delete(key); },
    clear: () => { store.clear(); },
  };
  try {
    // v1 の割り当てを v2 が引き継ぐ
    store.set('sdedit.shortcuts.v1', JSON.stringify({ 'quick-open': 'Alt+O', invalid: 'nope' }));
    assert.equal(getEffectiveShortcut('quick-open', true), 'Meta+Alt+KeyO');
    assert.equal(getEffectiveShortcut('quick-open', false), 'Control+Alt+KeyO');

    // captureShortcutBinding は修飾キー必須（F キーは単独可）かつ IME 変換中は無視
    assert.equal(captureShortcutBinding(keyEvent({ code: 'KeyK' })), undefined);
    assert.equal(captureShortcutBinding(keyEvent({ code: 'F2' })), 'F2');
    assert.equal(captureShortcutBinding(keyEvent({ code: 'KeyK', metaKey: true, shiftKey: true })), 'Meta+Shift+KeyK');
    assert.equal(captureShortcutBinding(keyEvent({ code: 'KeyK', metaKey: true, isComposing: true })), undefined);

    // 予約キー・端末制御キーの判定
    assert.ok(getReservedShortcutReason('Meta+KeyC', true));
    assert.ok(getReservedShortcutReason('Control+KeyC', true));
    assert.ok(getReservedShortcutReason('Control+KeyD', false));
    assert.equal(getReservedShortcutReason('Meta+Shift+KeyK', true), null);

    // 任意コマンド（初期値なし）への割り当て・解除・元キー無効化
    setAppShortcut('settings', 'Meta+Comma', true);
    assert.equal(getEffectiveShortcut('settings', true), 'Meta+Comma');
    assert.equal(matchesAppShortcut(keyEvent({ code: 'Comma', metaKey: true }), 'settings', true), true);

    setAppShortcut('save', null, true);
    assert.equal(getEffectiveShortcut('save', true), null);
    assert.equal(matchesAppShortcut(keyEvent({ code: 'KeyS', metaKey: true }), 'save', true), false);

    // 重複検出と移し替え
    const conflicts = findShortcutConflicts('output', 'Meta+Comma', true);
    assert.deepEqual(conflicts, ['settings']);
    reassignAppShortcut('output', 'Meta+Comma', conflicts, true);
    assert.equal(getEffectiveShortcut('output', true), 'Meta+Comma');
    assert.equal(getEffectiveShortcut('settings', true), null);

    // CodeMirror キー変換
    assert.equal(bindingToCodeMirrorKey('Meta+KeyS'), 'Cmd-s');
    assert.equal(bindingToCodeMirrorKey('Alt+Shift+KeyF'), 'Alt-Shift-f');
    assert.equal(bindingToCodeMirrorKey('Meta+Period'), 'Cmd-.');
    assert.equal(bindingToCodeMirrorKey('F2'), 'F2');
    assert.equal(bindingToCodeMirrorKey(null), null);

    // 個別リセットと全リセット
    resetAppShortcut('save', true);
    assert.equal(getEffectiveShortcut('save', true), 'Meta+KeyS');

    // JSON 入出力（KB3）
    importShortcutOverrides({ settings: 'Meta+Comma', save: null }, true);
    assert.deepEqual(exportShortcutOverrides(true), { settings: 'Meta+Comma', save: null });
    assert.throws(() => importShortcutOverrides({ settings: 'Meta+KeyC' }, true));

    resetAllAppShortcuts();
    assert.equal(getEffectiveShortcut('output', true), null);
    assert.equal(getEffectiveShortcut('quick-open', true), 'Meta+KeyP');
  } finally {
    if (original === undefined) delete globalThis.localStorage;
    else globalThis.localStorage = original;
  }
});

test('terminal pane shortcuts can be disabled to pass keys through to the shell', () => {
  assert.equal(
    matchPaneShortcut(keyEvent({ key: 'ArrowRight', altKey: true, shiftKey: true, target: terminalTarget }), true, false),
    undefined,
  );
  assert.equal(
    matchPaneShortcut(keyEvent({ key: 'PageDown', altKey: true, target: terminalTarget }), true, false),
    undefined,
  );
  assert.deepEqual(
    matchPaneShortcut(keyEvent({ key: 'PageDown', altKey: true, target: editorTarget }), true, false),
    { action: 'next-pane' },
  );
});

test('editor focus preserves Alt+Shift+arrows for line duplication and word selection (N18)', () => {
  for (const key of ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight']) {
    assert.equal(
      matchPaneShortcut(keyEvent({ key, altKey: true, shiftKey: true, target: editorTarget }), true),
      undefined,
    );
  }
});

test('pane zoom uses Cmd/Ctrl+Shift+M so Cmd/Ctrl+Shift+Z remains available for Redo (N17)', () => {
  const redoMac = { code: 'KeyZ', metaKey: true, ctrlKey: false, altKey: false, shiftKey: true };
  const zoomMac = { code: 'KeyM', metaKey: true, ctrlKey: false, altKey: false, shiftKey: true };
  const redoLinux = { code: 'KeyZ', metaKey: false, ctrlKey: true, altKey: false, shiftKey: true };
  const zoomLinux = { code: 'KeyM', metaKey: false, ctrlKey: true, altKey: false, shiftKey: true };

  assert.equal(matchesCommandShortcut(redoMac, 'zoom-pane', true), false);
  assert.equal(matchesCommandShortcut(zoomMac, 'zoom-pane', true), true);
  assert.equal(matchesCommandShortcut(redoLinux, 'zoom-pane', false), false);
  assert.equal(matchesCommandShortcut(zoomLinux, 'zoom-pane', false), true);
});

test('close-tab, save-all, and Ctrl+Tab switching match expected shortcuts (B7)', () => {
  assert.equal(
    matchesCommandShortcut({ code: 'KeyW', metaKey: true, ctrlKey: false, altKey: false, shiftKey: false }, 'close-tab', true),
    true,
  );
  assert.equal(
    matchesCommandShortcut({ code: 'KeyS', metaKey: true, ctrlKey: false, altKey: true, shiftKey: false }, 'save-all', true),
    true,
  );
  assert.equal(
    matchTabSwitchShortcut({ ctrlKey: true, metaKey: false, altKey: false, shiftKey: false, key: 'Tab', defaultPrevented: false, isComposing: false }),
    'next',
  );
  assert.equal(
    matchTabSwitchShortcut({ ctrlKey: true, metaKey: false, altKey: false, shiftKey: true, key: 'Tab', defaultPrevented: false, isComposing: false }),
    'previous',
  );
  // R3-7: 同一ペイン内タブの循環切替
  assert.equal(adjacentTabIndex(3, 0, false), 1);
  assert.equal(adjacentTabIndex(3, 2, false), 0);
  assert.equal(adjacentTabIndex(3, 0, true), 2);
  assert.equal(adjacentTabIndex(1, 0, false), 0);
});

test('zoom and navigation history shortcuts match per platform without conflicts (VW-05, NV-03)', () => {
  assert.equal(
    matchZoomShortcut({ metaKey: true, ctrlKey: false, altKey: false, shiftKey: false, key: '=', code: 'Equal', defaultPrevented: false, isComposing: false }, true),
    'in',
  );
  assert.equal(
    matchZoomShortcut({ metaKey: true, ctrlKey: false, altKey: false, shiftKey: false, key: '-', code: 'Minus', defaultPrevented: false, isComposing: false }, true),
    'out',
  );
  assert.equal(
    matchZoomShortcut({ metaKey: false, ctrlKey: true, altKey: false, shiftKey: false, key: '0', code: 'Digit0', defaultPrevented: false, isComposing: false }, false),
    'reset',
  );
  // macOS は Ctrl+- / Ctrl+Shift+-、Windows/Linux は Alt+Left / Alt+Right
  assert.equal(
    matchNavigationShortcut({ metaKey: false, ctrlKey: true, altKey: false, shiftKey: false, key: '-', code: 'Minus', defaultPrevented: false, isComposing: false }, true),
    'back',
  );
  assert.equal(
    matchNavigationShortcut({ metaKey: false, ctrlKey: true, altKey: false, shiftKey: true, key: '_', code: 'Minus', defaultPrevented: false, isComposing: false }, true),
    'forward',
  );
  assert.equal(
    matchNavigationShortcut({ metaKey: false, ctrlKey: false, altKey: true, shiftKey: false, key: 'ArrowLeft', code: 'ArrowLeft', defaultPrevented: false, isComposing: false }, true),
    undefined,
  );
  assert.equal(
    matchNavigationShortcut({ metaKey: false, ctrlKey: false, altKey: true, shiftKey: false, key: 'ArrowLeft', code: 'ArrowLeft', defaultPrevented: false, isComposing: false }, false),
    'back',
  );
  assert.equal(
    matchNavigationShortcut({ metaKey: false, ctrlKey: false, altKey: true, shiftKey: false, key: 'ArrowRight', code: 'ArrowRight', defaultPrevented: false, isComposing: false }, false),
    'forward',
  );
});

test('captureCommandCombo and detectShortcutConflicts catch reserved and duplicate bindings (ST-02)', () => {
  assert.equal(captureCommandCombo({ altKey: false, shiftKey: true, code: 'KeyK' }), 'Shift+K');
  assert.equal(captureCommandCombo({ altKey: true, shiftKey: false, code: 'KeyS' }), 'Alt+S');
  assert.equal(captureCommandCombo({ altKey: false, shiftKey: false, code: 'Space' }), undefined);

  const conflicts = detectShortcutConflicts({
    'quick-open': 'P',
    palette: 'P',
    search: 'Shift+Z',
    'next-attention': 'Shift+J',
    'zoom-pane': 'Shift+M',
    'toggle-explorer': 'B',
    'close-tab': 'W',
    'save-all': 'Alt+S',
  });
  assert.deepEqual(conflicts['quick-open'], ['palette']);
  assert.deepEqual(conflicts.palette, ['quick-open']);
  assert.deepEqual(conflicts.search, ['Redo']);
  assert.equal(conflicts['zoom-pane'], undefined);
});

test('fixed app shortcuts use physical keys and preserve platform and composition behavior (KB1)', () => {
  const macSave = keyEvent({ code: 'KeyS', metaKey: true });
  assert.equal(matchesFixedShortcut(macSave, 'save', true), true);
  assert.equal(matchesFixedShortcut(macSave, 'save', false), true);
  assert.equal(matchesFixedShortcut(keyEvent({ code: 'KeyS', ctrlKey: true }), 'save', true), true);
  assert.equal(matchesFixedShortcut(keyEvent({ code: 'KeyS', metaKey: true, shiftKey: true }), 'save-as', true), true);
  assert.equal(matchesFixedShortcut(keyEvent({ code: 'KeyF', ctrlKey: true }), 'terminal-find', false), false);
  assert.equal(matchesFixedShortcut({ ...macSave, isComposing: true }, 'save', true), false);
  assert.equal(matchesFixedShortcut({ ...macSave, altKey: true }, 'save', true), false);
  assert.equal(matchesFixedShortcut(keyEvent({ code: 'KeyG', ctrlKey: true }), 'go-to-line', true), true);
});

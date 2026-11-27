import assert from 'node:assert/strict';
import test from 'node:test';
import { matchPaneShortcut } from '../src/services/keybindingService.ts';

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

test('editor focus preserves Alt+Shift+Up/Down for multi-cursor or line operations', () => {
  assert.equal(
    matchPaneShortcut(keyEvent({ key: 'ArrowUp', altKey: true, shiftKey: true, target: editorTarget }), true),
    undefined,
  );
  assert.deepEqual(
    matchPaneShortcut(keyEvent({ key: 'ArrowLeft', altKey: true, shiftKey: true, target: editorTarget }), true),
    { action: 'split', direction: 'left' },
  );
});

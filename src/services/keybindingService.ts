type KeybindingScope = {
  terminalIntercept?: boolean;
  editor?: boolean;
};

export function canHandleKey(event: KeyboardEvent, scope: KeybindingScope = {}) {
  if (event.defaultPrevented || event.isComposing) return false;
  const target = event.target;
  if (!(target instanceof Element)) return true;
  if (target.closest('.terminal-host')) return scope.terminalIntercept === true;
  return scope.editor !== false || !target.closest('.editor-source');
}

const shortcuts = {
  'quick-open': 'P',
  palette: 'Shift+P',
  search: 'Shift+F',
  'next-attention': 'Shift+J',
  'zoom-pane': 'Shift+Z',
  'toggle-explorer': 'B',
} as const;

export function matchesCommandShortcut(event: KeyboardEvent, id: keyof typeof shortcuts, mac: boolean) {
  const shortcut = shortcuts[id];
  return (mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) &&
    !event.altKey && event.shiftKey === shortcut.startsWith('Shift+') && event.code === 'Key' + shortcut.slice(-1);
}

export function platformShortcuts(mac: boolean) {
  return (Object.keys(shortcuts) as Array<keyof typeof shortcuts>).map(id => ({
    id,
    shortcut: (mac ? 'Cmd+' : 'Ctrl+') + shortcuts[id],
  }));
}

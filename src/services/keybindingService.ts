type KeybindingScope = {
  terminalIntercept?: boolean;
  editor?: boolean;
};

type TargetLike = { closest?: (selector: string) => unknown } | null;

type KeyEventLike = {
  defaultPrevented: boolean;
  isComposing: boolean;
  target: EventTarget | TargetLike;
};

export type PaneKeyEventLike = KeyEventLike & {
  key: string;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  ctrlKey: boolean;
};

export type PaneDirection = 'left' | 'right' | 'above' | 'below';

const splitKeys: Partial<Record<string, PaneDirection>> = {
  ArrowLeft: 'left',
  ArrowRight: 'right',
  ArrowUp: 'above',
  ArrowDown: 'below',
};

export type PaneShortcut =
  | { action: 'split'; direction: PaneDirection }
  | { action: 'previous-pane' }
  | { action: 'next-pane' };

export function canHandleKey(event: KeyEventLike, scope: KeybindingScope = {}) {
  if (event.defaultPrevented || event.isComposing) return false;
  const target = event.target as TargetLike;
  if (!target || typeof target.closest !== 'function') return true;
  if (target.closest('.terminal-host')) return scope.terminalIntercept === true;
  return scope.editor !== false || !target.closest('.editor-source');
}

// 端末フォーカス時は設定で許可されている場合のみペイン分割・移動をアプリ側で処理する
export function matchPaneShortcut(
  event: PaneKeyEventLike,
  mac: boolean,
  terminalPaneShortcuts = true,
): PaneShortcut | undefined {
  if (event.defaultPrevented || event.isComposing) return undefined;
  const command = mac ? event.metaKey : event.ctrlKey;
  if (command || !event.altKey) return undefined;
  if (event.shiftKey) {
    const direction = splitKeys[event.key];
    if (!direction) return undefined;
    // エディタ内では Alt+Shift+上下（行複製）および左右（macOS 単語選択）を優先する（N18）
    if (!canHandleKey(event, {
      terminalIntercept: terminalPaneShortcuts,
      editor: false,
    })) return undefined;
    return { action: 'split', direction };
  }
  if (event.key !== 'PageUp' && event.key !== 'PageDown') return undefined;
  if (!canHandleKey(event, { terminalIntercept: terminalPaneShortcuts })) return undefined;
  return { action: event.key === 'PageUp' ? 'previous-pane' : 'next-pane' };
}

const shortcuts = {
  'quick-open': 'P',
  palette: 'Shift+P',
  search: 'Shift+F',
  'next-attention': 'Shift+J',
  // Cmd/Ctrl+Shift+Z はエディタの Redo と衝突するため Shift+M を使う（N17）
  'zoom-pane': 'Shift+M',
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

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
  'close-tab': 'W',
  'save-all': 'Alt+S',
} as const;

export function matchesCommandShortcut(
  event: Pick<KeyboardEvent, 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'code'>,
  id: keyof typeof shortcuts,
  mac: boolean,
) {
  const shortcut = shortcuts[id];
  const needsShift = shortcut.includes('Shift+');
  const needsAlt = shortcut.includes('Alt+');
  return (mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) &&
    event.altKey === needsAlt &&
    event.shiftKey === needsShift &&
    event.code === 'Key' + shortcut.slice(-1);
}

export function matchTabSwitchShortcut(
  event: Pick<KeyboardEvent, 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'key' | 'defaultPrevented' | 'isComposing'>,
): 'previous' | 'next' | undefined {
  if (event.defaultPrevented || event.isComposing) return undefined;
  if (event.ctrlKey && !event.metaKey && !event.altKey && event.key === 'Tab') {
    return event.shiftKey ? 'previous' : 'next';
  }
  return undefined;
}

// R3-7: 同じグループ内の前後タブインデックスを循環計算する
export function adjacentTabIndex(count: number, currentIndex: number, previous: boolean): number {
  if (count <= 1 || currentIndex < 0) return currentIndex;
  return (currentIndex + (previous ? -1 : 1) + count) % count;
}

// エディタフォントの拡大・縮小・リセット（VW-05）
export function matchZoomShortcut(
  event: Pick<KeyboardEvent, 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'key' | 'code' | 'defaultPrevented' | 'isComposing'>,
  mac: boolean,
): 'in' | 'out' | 'reset' | undefined {
  if (event.defaultPrevented || event.isComposing || event.altKey) return undefined;
  const command = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!command) return undefined;
  if (event.code === 'Equal' || event.key === '+' || event.key === '=') return 'in';
  if (event.code === 'Minus' || event.key === '-') return 'out';
  if (!event.shiftKey && (event.code === 'Digit0' || event.key === '0')) return 'reset';
  return undefined;
}

// 移動履歴の戻る・進む（NV-03）。macOS は Option+矢印の単語移動と衝突しない Ctrl+- / Ctrl+Shift+- を使う
export function matchNavigationShortcut(
  event: Pick<KeyboardEvent, 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'key' | 'code' | 'defaultPrevented' | 'isComposing'>,
  mac: boolean,
): 'back' | 'forward' | undefined {
  if (event.defaultPrevented || event.isComposing) return undefined;
  if (mac) {
    if (event.ctrlKey && !event.metaKey && !event.altKey && (event.code === 'Minus' || event.key === '-' || event.key === '_')) {
      return event.shiftKey ? 'forward' : 'back';
    }
    return undefined;
  }
  if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey) {
    if (event.key === 'ArrowLeft') return 'back';
    if (event.key === 'ArrowRight') return 'forward';
  }
  return undefined;
}

export function platformShortcuts(mac: boolean) {
  return (Object.keys(shortcuts) as Array<keyof typeof shortcuts>).map(id => ({
    id,
    shortcut: (mac ? 'Cmd+' : 'Ctrl+') + shortcuts[id],
  }));
}

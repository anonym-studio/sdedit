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

const defaultShortcuts = {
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

export type CommandShortcutId = keyof typeof defaultShortcuts;
const SHORTCUTS_KEY = 'sdedit.shortcuts.v1';
const shortcutListeners = new Set<() => void>();

// エディタ・OS の標準操作と衝突する組み合わせ（ST-02）
const reservedCombos: Record<string, string> = {
  N: 'New File',
  S: 'Save',
  'Shift+S': 'Save As',
  C: 'Copy',
  V: 'Paste',
  X: 'Cut',
  Z: 'Undo',
  'Shift+Z': 'Redo',
  A: 'Select All',
  F: 'Find in File',
  Q: 'Quit App',
};

function readShortcutOverrides(): Partial<Record<CommandShortcutId, string>> {
  try {
    if (typeof localStorage === 'undefined') return {};
    const raw = localStorage.getItem(SHORTCUTS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {};
    const result: Partial<Record<CommandShortcutId, string>> = {};
    for (const id of Object.keys(defaultShortcuts) as CommandShortcutId[]) {
      const value = (parsed as Record<string, unknown>)[id];
      if (typeof value === 'string' && /^(?:Alt\+)?(?:Shift\+)?[A-Z]$/.test(value)) {
        result[id] = value;
      }
    }
    return result;
  } catch {
    return {};
  }
}

export function getCommandShortcuts(): Record<CommandShortcutId, string> {
  return { ...defaultShortcuts, ...readShortcutOverrides() };
}

export function subscribeShortcuts(listener: () => void) {
  shortcutListeners.add(listener);
  return () => { shortcutListeners.delete(listener); };
}

export function setCommandShortcut(id: CommandShortcutId, combo: string) {
  if (!/^(?:Alt\+)?(?:Shift\+)?[A-Z]$/.test(combo)) return;
  const overrides = readShortcutOverrides();
  if (combo === defaultShortcuts[id]) delete overrides[id];
  else overrides[id] = combo;
  try {
    if (typeof localStorage !== 'undefined') {
      if (Object.keys(overrides).length) localStorage.setItem(SHORTCUTS_KEY, JSON.stringify(overrides));
      else localStorage.removeItem(SHORTCUTS_KEY);
    }
  } catch {
    // ignore storage quota errors
  }
  for (const listener of shortcutListeners) listener();
}

export function resetCommandShortcut(id: CommandShortcutId) {
  setCommandShortcut(id, defaultShortcuts[id]);
}

export function captureCommandCombo(
  event: Pick<KeyboardEvent, 'altKey' | 'shiftKey' | 'code'>,
): string | undefined {
  if (!/^Key[A-Z]$/.test(event.code)) return undefined;
  const letter = event.code.slice(3);
  return `${event.altKey ? 'Alt+' : ''}${event.shiftKey ? 'Shift+' : ''}${letter}`;
}

export function detectShortcutConflicts(
  current: Record<CommandShortcutId, string> = getCommandShortcuts(),
): Partial<Record<CommandShortcutId, string[]>> {
  const conflicts: Partial<Record<CommandShortcutId, string[]>> = {};
  const ids = Object.keys(defaultShortcuts) as CommandShortcutId[];
  for (const id of ids) {
    const combo = current[id];
    const reasons: string[] = [];
    if (reservedCombos[combo]) {
      reasons.push(reservedCombos[combo]);
    }
    for (const other of ids) {
      if (other !== id && current[other] === combo) {
        reasons.push(other);
      }
    }
    if (reasons.length) conflicts[id] = reasons;
  }
  return conflicts;
}

export function matchesCommandShortcut(
  event: Pick<KeyboardEvent, 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'code'>,
  id: CommandShortcutId,
  mac: boolean,
) {
  const shortcut = getCommandShortcuts()[id];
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
  const current = getCommandShortcuts();
  return (Object.keys(defaultShortcuts) as CommandShortcutId[]).map(id => ({
    id,
    combo: current[id],
    isDefault: current[id] === defaultShortcuts[id],
    shortcut: (mac ? 'Cmd+' : 'Ctrl+') + current[id],
  }));
}

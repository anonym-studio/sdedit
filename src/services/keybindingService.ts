import type { DisplayLabelKey } from './displayLanguage';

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

// CodeMirror のアプリ独自操作。エディタ標準の keymap より先に登録する。
export const editorKeybindingDefaults = {
  save: 'Mod-s',
  'duplicate-line': 'Mod-Shift-d',
  'toggle-word-wrap': 'Alt-z',
  'rename-symbol': 'F2',
  'go-to-definition': 'F12',
  'find-references': 'Shift-F12',
  'format-document': 'Alt-Shift-f',
  'quick-fix': 'Mod-.',
} as const;

export type CommandCategory = 'file' | 'edit' | 'view' | 'navigate' | 'terminal' | 'help';
export type CommandAvailability = 'global' | 'workspace';
export type TerminalShortcutHandling = 'never' | 'mac' | 'always' | 'setting';

// The order is also the order shown by the command palette. The labels are
// localized by the same IDs in displayLanguage.ts.
export const paletteCommands = [
  { id: 'open-folder', category: 'file', availability: 'global' },
  { id: 'settings', category: 'file', availability: 'global' },
  { id: 'restore-closed-tab', category: 'file', availability: 'global' },
  { id: 'toggle-status-bar', category: 'view', availability: 'global' },
  { id: 'toggle-word-wrap', category: 'view', availability: 'global', mac: 'Alt+KeyZ', other: 'Alt+KeyZ' },
  { id: 'toggle-whitespace', category: 'view', availability: 'global' },
  { id: 'toggle-indent-guides', category: 'view', availability: 'global' },
  { id: 'zoom-in', category: 'view', availability: 'global', mac: 'Meta+Equal', other: 'Control+Equal' },
  { id: 'zoom-out', category: 'view', availability: 'global', mac: 'Meta+Minus', other: 'Control+Minus' },
  { id: 'zoom-reset', category: 'view', availability: 'global', mac: 'Meta+Digit0', other: 'Control+Digit0' },
  { id: 'install-agent-skill', category: 'help', availability: 'global' },
  { id: 'help-manual', category: 'help', availability: 'global' },
  { id: 'help-shortcuts', category: 'help', availability: 'global' },
  { id: 'help-limitations', category: 'help', availability: 'global' },
  { id: 'help-releases', category: 'help', availability: 'global' },
  { id: 'help-report-issue', category: 'help', availability: 'global' },
  { id: 'help-error-log', category: 'help', availability: 'global' },
  { id: 'about', category: 'help', availability: 'global' },
  { id: 'new-file', category: 'file', availability: 'workspace', mac: 'Meta+KeyN', other: 'Control+KeyN', terminal: 'never' },
  { id: 'quick-open', category: 'file', availability: 'workspace', mac: 'Meta+KeyP', other: 'Control+KeyP', terminal: 'mac' },
  { id: 'toggle-explorer', category: 'view', availability: 'workspace', mac: 'Meta+KeyB', other: 'Control+KeyB', terminal: 'mac' },
  { id: 'terminal', category: 'terminal', availability: 'workspace' },
  { id: 'split-terminal-right', category: 'terminal', availability: 'workspace' },
  { id: 'split-terminal-below', category: 'terminal', availability: 'workspace' },
  { id: 'terminal-status', category: 'terminal', availability: 'workspace' },
  { id: 'next-attention', category: 'terminal', availability: 'workspace', mac: 'Meta+Shift+KeyJ', other: 'Control+Shift+KeyJ', terminal: 'always' },
  { id: 'terminal-find', category: 'terminal', availability: 'workspace', mac: 'Meta+KeyF' },
  { id: 'rename-terminal', category: 'terminal', availability: 'workspace' },
  { id: 'clear-scrollback', category: 'terminal', availability: 'workspace' },
  { id: 'find', category: 'edit', availability: 'workspace' },
  { id: 'search', category: 'file', availability: 'workspace', mac: 'Meta+Shift+KeyF', other: 'Control+Shift+KeyF', terminal: 'mac' },
  { id: 'diff', category: 'view', availability: 'workspace' },
  { id: 'problems', category: 'view', availability: 'workspace' },
  { id: 'output', category: 'view', availability: 'workspace' },
  { id: 'save', category: 'file', availability: 'workspace', mac: 'Meta+KeyS', other: 'Control+KeyS', terminal: 'never' },
  { id: 'save-as', category: 'file', availability: 'workspace', mac: 'Meta+Shift+KeyS', other: 'Control+Shift+KeyS', terminal: 'never' },
  { id: 'save-all', category: 'file', availability: 'workspace', mac: 'Meta+Alt+KeyS', other: 'Control+Alt+KeyS', terminal: 'mac' },
  { id: 'reveal-active-file', category: 'file', availability: 'workspace' },
  { id: 'go-to-line', category: 'navigate', availability: 'workspace', mac: 'Control+KeyG', other: 'Control+KeyG', terminal: 'never' },
  { id: 'navigate-back', category: 'navigate', availability: 'workspace', mac: 'Control+Minus', other: 'Alt+ArrowLeft', terminal: 'never' },
  { id: 'navigate-forward', category: 'navigate', availability: 'workspace', mac: 'Control+Shift+Minus', other: 'Alt+ArrowRight', terminal: 'never' },
  { id: 'go-to-definition', category: 'navigate', availability: 'workspace' },
  { id: 'find-references', category: 'navigate', availability: 'workspace' },
  { id: 'rename-symbol', category: 'edit', availability: 'workspace' },
  { id: 'format-document', category: 'edit', availability: 'workspace' },
  { id: 'quick-fix', category: 'edit', availability: 'workspace' },
  { id: 'close-tab', category: 'file', availability: 'workspace', mac: 'Meta+KeyW', other: 'Control+KeyW', terminal: 'never' },
  { id: 'split-left', category: 'view', availability: 'workspace', mac: 'Alt+Shift+ArrowLeft', other: 'Alt+Shift+ArrowLeft', terminal: 'setting' },
  { id: 'split-right', category: 'view', availability: 'workspace', mac: 'Alt+Shift+ArrowRight', other: 'Alt+Shift+ArrowRight', terminal: 'setting' },
  { id: 'split-above', category: 'view', availability: 'workspace', mac: 'Alt+Shift+ArrowUp', other: 'Alt+Shift+ArrowUp', terminal: 'setting' },
  { id: 'split-below', category: 'view', availability: 'workspace', mac: 'Alt+Shift+ArrowDown', other: 'Alt+Shift+ArrowDown', terminal: 'setting' },
  { id: 'previous-pane', category: 'navigate', availability: 'workspace', mac: 'Alt+PageUp', other: 'Alt+PageUp', terminal: 'setting' },
  { id: 'next-pane', category: 'navigate', availability: 'workspace', mac: 'Alt+PageDown', other: 'Alt+PageDown', terminal: 'setting' },
  { id: 'previous-tab', category: 'navigate', availability: 'workspace', mac: 'Control+Shift+Tab', other: 'Control+Shift+Tab', terminal: 'always' },
  { id: 'next-tab', category: 'navigate', availability: 'workspace', mac: 'Control+Tab', other: 'Control+Tab', terminal: 'always' },
  { id: 'workset-new', category: 'view', availability: 'workspace' },
  { id: 'workset-rename', category: 'view', availability: 'workspace' },
  { id: 'workset-prev', category: 'navigate', availability: 'workspace', mac: 'Meta+Alt+ArrowLeft', other: 'Control+Alt+PageUp', terminal: 'always' },
  { id: 'workset-next', category: 'navigate', availability: 'workspace', mac: 'Meta+Alt+ArrowRight', other: 'Control+Alt+PageDown', terminal: 'always' },
  { id: 'workset-switch', category: 'navigate', availability: 'workspace', mac: 'Meta+Shift+KeyE', other: 'Control+Shift+KeyE', terminal: 'always' },
  { id: 'workset-close', category: 'view', availability: 'workspace' },
  { id: 'zoom-pane', category: 'view', availability: 'workspace', mac: 'Meta+Shift+KeyM', other: 'Control+Shift+KeyM', terminal: 'always' },
] as const satisfies readonly { id: DisplayLabelKey; category: CommandCategory; availability: CommandAvailability; mac?: string; other?: string; terminal?: TerminalShortcutHandling }[];

export type PaletteCommandId = (typeof paletteCommands)[number]['id'];

// These commands run inside an editor or terminal and are not shown in the
// workspace command palette yet. Their labels use the listed displayLanguage keys.
export const embeddedCommands = [
  { id: 'palette', labelKey: 'palette', category: 'navigate', scope: 'global', mac: 'Meta+Shift+KeyP', other: 'Control+Shift+KeyP' },
  { id: 'new-folder', labelKey: 'newFolder', category: 'file', scope: 'workspace' },
  { id: 'reload-file', labelKey: 'reloadFromDisk', category: 'file', scope: 'editor' },
  { id: 'image-zoom-in', labelKey: 'zoom-in', category: 'view', scope: 'image' },
  { id: 'image-zoom-out', labelKey: 'zoom-out', category: 'view', scope: 'image' },
  { id: 'duplicate-line', labelKey: 'duplicateLine', category: 'edit', scope: 'editor', codeMirror: editorKeybindingDefaults['duplicate-line'] },
  { id: 'workset-select-1', labelKey: 'workset-switch', category: 'navigate', scope: 'workspace', mac: 'Meta+Digit1', other: 'Control+Alt+Digit1' },
  { id: 'workset-select-2', labelKey: 'workset-switch', category: 'navigate', scope: 'workspace', mac: 'Meta+Digit2', other: 'Control+Alt+Digit2' },
  { id: 'workset-select-3', labelKey: 'workset-switch', category: 'navigate', scope: 'workspace', mac: 'Meta+Digit3', other: 'Control+Alt+Digit3' },
  { id: 'workset-select-4', labelKey: 'workset-switch', category: 'navigate', scope: 'workspace', mac: 'Meta+Digit4', other: 'Control+Alt+Digit4' },
  { id: 'workset-select-5', labelKey: 'workset-switch', category: 'navigate', scope: 'workspace', mac: 'Meta+Digit5', other: 'Control+Alt+Digit5' },
  { id: 'workset-select-6', labelKey: 'workset-switch', category: 'navigate', scope: 'workspace', mac: 'Meta+Digit6', other: 'Control+Alt+Digit6' },
  { id: 'workset-select-7', labelKey: 'workset-switch', category: 'navigate', scope: 'workspace', mac: 'Meta+Digit7', other: 'Control+Alt+Digit7' },
  { id: 'workset-select-8', labelKey: 'workset-switch', category: 'navigate', scope: 'workspace', mac: 'Meta+Digit8', other: 'Control+Alt+Digit8' },
  { id: 'workset-select-9', labelKey: 'workset-switch', category: 'navigate', scope: 'workspace', mac: 'Meta+Digit9', other: 'Control+Alt+Digit9' },
] as const satisfies readonly { id: string; labelKey: DisplayLabelKey; category: CommandCategory; scope: string; mac?: string; other?: string; codeMirror?: string }[];

export type EmbeddedCommandId = (typeof embeddedCommands)[number]['id'];
export type AppCommandId = PaletteCommandId | EmbeddedCommandId;

export type FixedShortcutId = 'new-file' | 'save-as' | 'save' | 'go-to-line' | 'terminal-find';

export function getDefaultShortcut(id: AppCommandId, mac: boolean): string | null {
  const command = [...paletteCommands, ...embeddedCommands].find(entry => entry.id === id);
  if (!command) return null;
  const key = mac ? 'mac' : 'other';
  return key in command ? command[key as keyof typeof command] as string : null;
}

export function matchesFixedShortcut(
  event: Pick<KeyboardEvent, 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'defaultPrevented' | 'isComposing'>,
  id: FixedShortcutId,
  mac: boolean,
): boolean {
  if (event.defaultPrevented || event.isComposing) return false;
  if (id === 'save' && event.code === 'KeyS' && !event.altKey && !event.shiftKey) {
    // EditorTab の従来のフォールバックは、どちらの OS でも Ctrl/Meta を受け付ける。
    return event.metaKey || event.ctrlKey;
  }
  const binding = getDefaultShortcut(id, mac);
  if (!binding) return false;
  const parts = binding.split('+');
  return event.code === parts.at(-1) &&
    event.metaKey === parts.includes('Meta') &&
    event.ctrlKey === parts.includes('Control') &&
    event.altKey === parts.includes('Alt') &&
    event.shiftKey === parts.includes('Shift');
}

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

const configurableShortcutIds = [
  'quick-open', 'palette', 'search', 'next-attention',
  'zoom-pane', 'toggle-explorer', 'close-tab', 'save-all',
] as const;

export type CommandShortcutId = (typeof configurableShortcutIds)[number];

function legacyDefaultCombo(id: CommandShortcutId): string {
  const binding = getDefaultShortcut(id, true);
  const match = /^Meta\+(Alt\+)?(Shift\+)?Key([A-Z])$/.exec(binding ?? '');
  if (!match) throw new Error(`Invalid default shortcut for ${id}`);
  return `${match[1] ?? ''}${match[2] ?? ''}${match[3]}`;
}

const defaultShortcuts: Record<CommandShortcutId, string> = Object.fromEntries(
  configurableShortcutIds.map(id => [id, legacyDefaultCombo(id)]),
) as Record<CommandShortcutId, string>;
const SHORTCUTS_KEY = 'sdedit.shortcuts.v1';
const shortcutListeners = new Set<() => void>();
let shortcutRevision = 0;

export function getShortcutRevision() { return shortcutRevision; }

export function getEffectiveShortcut(id: AppCommandId, mac: boolean): string | null {
  if (id in defaultShortcuts) {
    const combo = getCommandShortcuts()[id as CommandShortcutId];
    return `${mac ? 'Meta' : 'Control'}+${combo.replace(/([A-Z])$/, 'Key$1')}`;
  }
  return getDefaultShortcut(id, mac);
}

export function formatShortcut(binding: string | null, mac: boolean): string | null {
  if (!binding) return null;
  const parts = binding.split('+');
  const key = parts.pop()!.replace(/^Key(?=[A-Z]$)/, '').replace(/^Digit/, '');
  if (mac) {
    const symbols: Record<string, string> = { Control: '⌃', Alt: '⌥', Shift: '⇧', Meta: '⌘' };
    const named: Record<string, string> = { ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', PageUp: '⇞', PageDown: '⇟', Tab: '⇥', Equal: '+', Minus: '−' };
    return parts.map(part => symbols[part] ?? part).join('') + (named[key] ?? key);
  }
  const names: Record<string, string> = { Control: 'Ctrl', Meta: 'Win', Alt: 'Alt', Shift: 'Shift' };
  const named: Record<string, string> = { Equal: '+', Minus: '-', ArrowLeft: 'Left', ArrowRight: 'Right', ArrowUp: 'Up', ArrowDown: 'Down' };
  return [...parts.map(part => names[part] ?? part), named[key] ?? key].join('+');
}

export function shortcutTooltip(label: string, id: AppCommandId, mac: boolean): string {
  const key = formatShortcut(getEffectiveShortcut(id, mac), mac);
  return key ? `${label} (${key})` : label;
}

export function shortcutGroupTooltip(label: string, ids: readonly AppCommandId[], mac: boolean): string {
  const keys = ids.map(id => formatShortcut(getEffectiveShortcut(id, mac), mac)).filter((key): key is string => Boolean(key));
  return keys.length ? `${label} (${keys.join(' / ')})` : label;
}

export function ariaShortcut(id: AppCommandId, mac: boolean): string | undefined {
  return getEffectiveShortcut(id, mac)?.replace(/(?:Key(?=[A-Z]$)|Digit(?=[0-9]$))/, '');
}

export function ariaShortcuts(ids: readonly AppCommandId[], mac: boolean): string | undefined {
  return ids.map(id => ariaShortcut(id, mac)).filter(Boolean).join(' ') || undefined;
}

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
  shortcutRevision += 1;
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

export type AppShortcutId = CommandShortcutId | FixedShortcutId;

export function matchesAppShortcut(
  event: Pick<KeyboardEvent, 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'defaultPrevented' | 'isComposing'>,
  id: AppShortcutId,
  mac: boolean,
): boolean {
  if (event.defaultPrevented || event.isComposing) return false;
  if (id in defaultShortcuts) return matchesCommandShortcut(event, id as CommandShortcutId, mac);
  return matchesFixedShortcut(event, id as FixedShortcutId, mac);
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

export type WorksetShortcut =
  | { action: 'select'; index: number }
  | { action: 'previous' }
  | { action: 'next' }
  | { action: 'switch' };

const worksetSelectIds = [
  'workset-select-1',
  'workset-select-2',
  'workset-select-3',
  'workset-select-4',
  'workset-select-5',
  'workset-select-6',
  'workset-select-7',
  'workset-select-8',
  'workset-select-9',
] as const;

export function matchesBinding(
  event: Pick<KeyboardEvent, 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>,
  binding: string | null | undefined,
): boolean {
  if (!binding) return false;
  const parts = binding.split('+');
  return event.code === parts.at(-1) &&
    event.metaKey === parts.includes('Meta') &&
    event.ctrlKey === parts.includes('Control') &&
    event.altKey === parts.includes('Alt') &&
    event.shiftKey === parts.includes('Shift');
}

// タブグループのキーボードショートカット（TG2）。端末フォーカス時も動作し、AltGr 状態は除外する。
export function matchWorksetShortcut(
  event: Pick<KeyboardEvent, 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'defaultPrevented' | 'isComposing'> & {
    getModifierState?: (keyArg: string) => boolean;
  },
  mac: boolean,
): WorksetShortcut | undefined {
  if (event.defaultPrevented || event.isComposing) return undefined;
  if (!mac && event.getModifierState?.('AltGraph')) return undefined;
  for (let i = 0; i < worksetSelectIds.length; i += 1) {
    if (matchesBinding(event, getEffectiveShortcut(worksetSelectIds[i], mac))) {
      return { action: 'select', index: i };
    }
  }
  if (matchesBinding(event, getEffectiveShortcut('workset-prev', mac))) return { action: 'previous' };
  if (matchesBinding(event, getEffectiveShortcut('workset-next', mac))) return { action: 'next' };
  if (matchesBinding(event, getEffectiveShortcut('workset-switch', mac))) return { action: 'switch' };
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

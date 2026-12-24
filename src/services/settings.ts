export const settingsKey = 'sdedit.settings';

export const terminalSettingLimits = {
  fontSize: [8, 48],
  scrollback: [0, 100_000],
  editorFontSize: [8, 48],
} as const;

export const uiThemes = ['system', 'dark', 'light', 'midnight', 'nord', 'monokai', 'solarized-dark', 'catppuccin-frappe', 'one-dark', 'everforest-dark', 'gruvbox-material-dark', 'solarized-light', 'rose-pine-dawn'] as const;
export type UiTheme = (typeof uiThemes)[number];

export function resolveUiTheme(theme: UiTheme, prefersDark: boolean): Exclude<UiTheme, 'system'> {
  if (theme === 'system') return prefersDark ? 'dark' : 'light';
  return theme;
}

export const codeThemes = ['abyss', 'light', 'nord', 'monokai', 'solarized-dark', 'catppuccin-frappe', 'one-dark', 'everforest-dark', 'gruvbox-material-dark', 'solarized-light', 'rose-pine-dawn'] as const;
export type CodeTheme = (typeof codeThemes)[number];

export const terminalThemeNames = ['dark', 'light', 'nord', 'monokai', 'solarized-dark', 'catppuccin-frappe', 'one-dark', 'everforest-dark', 'gruvbox-material-dark', 'solarized-light', 'rose-pine-dawn'] as const;
export type TerminalThemeName = (typeof terminalThemeNames)[number];

export const autoSaveModes = ['off', 'onFocusChange', 'afterDelay'] as const;
export type AutoSaveMode = (typeof autoSaveModes)[number];

export type LanguageServerSetting = { enabled: boolean; path: string };
export type LanguageServerSettings = { rust: LanguageServerSetting; python: LanguageServerSetting };

export type Settings = {
  uiTheme: UiTheme;
  showStatusBar: boolean;
  editorShowToolbar: boolean;
  editorTheme: CodeTheme;
  editorFontSize: number;
  editorFontFamily: string;
  editorWordWrap: boolean;
  editorRenderWhitespace: boolean;
  editorIndentGuides: boolean;
  editorTrimTrailingWhitespace: boolean;
  editorInsertFinalNewline: boolean;
  editorFormatOnSave: boolean;
  editorAutoSave: AutoSaveMode;
  fontSize: number;
  terminalFontFamily: string;
  scrollback: number;
  theme: TerminalThemeName;
  shellPath: string;
  language: 'en' | 'ja';
  terminalPaneShortcuts: boolean;
  terminalControlEnabled: boolean;
  restoreWindows: boolean;
  languageServers: LanguageServerSettings;
};

const defaults: Settings = {
  uiTheme: 'dark',
  showStatusBar: true,
  editorShowToolbar: true,
  editorTheme: 'abyss',
  editorFontSize: 13,
  editorFontFamily: '',
  editorWordWrap: false,
  editorRenderWhitespace: false,
  editorIndentGuides: true,
  editorTrimTrailingWhitespace: false,
  editorInsertFinalNewline: false,
  editorFormatOnSave: false,
  editorAutoSave: 'off',
  fontSize: 14,
  terminalFontFamily: '',
  scrollback: 1000,
  theme: 'dark',
  shellPath: '',
  language: 'en',
  terminalPaneShortcuts: true,
  terminalControlEnabled: true,
  restoreWindows: true,
  languageServers: { rust: { enabled: true, path: '' }, python: { enabled: true, path: '' } },
};

function checkLanguageServer(value: unknown, label: string): LanguageServerSetting {
  const { enabled = true, path = '' } = (value ?? {}) as Record<string, unknown>;
  if (typeof enabled !== 'boolean') throw new Error(`${label}.enabled must be true or false.`);
  if (typeof path !== 'string' || (path && !/^(?:\/|[A-Za-z]:[/\\]|\\\\)/.test(path)) ||
      Array.from(path).some(char => char.charCodeAt(0) < 32)) {
    throw new Error(`${label}.path must be an absolute path, or blank to detect it.`);
  }
  return { enabled, path };
}


function checkFontFamily(value: unknown, label: string): string {
  if (typeof value !== 'string' || value.length > 200 || Array.from(value).some(char => char.charCodeAt(0) < 32)) {
    throw new Error(`${label} must be a single-line font family string.`);
  }
  return value.trim();
}

export function checkedSettings(value: unknown): Settings {
  if (!value || typeof value !== 'object' || !('fontSize' in value) || !('scrollback' in value)) {
    throw new Error('Provide fontSize and scrollback.');
  }
  const record = value as Record<string, unknown>;
  const { fontSize, scrollback } = record;
  if (typeof fontSize !== 'number' || !Number.isInteger(fontSize) ||
      fontSize < terminalSettingLimits.fontSize[0] || fontSize > terminalSettingLimits.fontSize[1]) {
    throw new Error('Font size must be an integer from 8 to 48.');
  }
  if (typeof scrollback !== 'number' || !Number.isInteger(scrollback) ||
      scrollback < terminalSettingLimits.scrollback[0] || scrollback > terminalSettingLimits.scrollback[1]) {
    throw new Error('Scrollback must be an integer from 0 to 100,000.');
  }
  const uiTheme = 'uiTheme' in record ? record.uiTheme : defaults.uiTheme;
  if (typeof uiTheme !== 'string' || !uiThemes.includes(uiTheme as UiTheme)) {
    throw new Error(`Choose one of ${uiThemes.join(', ')} for the UI theme.`);
  }
  const showStatusBar = 'showStatusBar' in record ? record.showStatusBar : defaults.showStatusBar;
  if (typeof showStatusBar !== 'boolean') {
    throw new Error('showStatusBar must be true or false.');
  }
  const editorShowToolbar = 'editorShowToolbar' in record ? record.editorShowToolbar : defaults.editorShowToolbar;
  if (typeof editorShowToolbar !== 'boolean') {
    throw new Error('editorShowToolbar must be true or false.');
  }
  const editorTheme = 'editorTheme' in record ? record.editorTheme : defaults.editorTheme;
  if (typeof editorTheme !== 'string' || !codeThemes.includes(editorTheme as CodeTheme)) {
    throw new Error(`Choose one of ${codeThemes.join(', ')} for the editor theme.`);
  }
  const editorFontSize = 'editorFontSize' in record ? record.editorFontSize : defaults.editorFontSize;
  if (typeof editorFontSize !== 'number' || !Number.isInteger(editorFontSize) ||
      editorFontSize < terminalSettingLimits.editorFontSize[0] || editorFontSize > terminalSettingLimits.editorFontSize[1]) {
    throw new Error('Editor font size must be an integer from 8 to 48.');
  }
  const editorFontFamily = 'editorFontFamily' in record
    ? checkFontFamily(record.editorFontFamily, 'Editor font family')
    : defaults.editorFontFamily;
  const editorWordWrap = 'editorWordWrap' in record ? record.editorWordWrap : defaults.editorWordWrap;
  if (typeof editorWordWrap !== 'boolean') {
    throw new Error('editorWordWrap must be true or false.');
  }
  const editorRenderWhitespace = 'editorRenderWhitespace' in record ? record.editorRenderWhitespace : defaults.editorRenderWhitespace;
  if (typeof editorRenderWhitespace !== 'boolean') {
    throw new Error('editorRenderWhitespace must be true or false.');
  }
  const editorIndentGuides = 'editorIndentGuides' in record ? record.editorIndentGuides : defaults.editorIndentGuides;
  if (typeof editorIndentGuides !== 'boolean') {
    throw new Error('editorIndentGuides must be true or false.');
  }
  const editorTrimTrailingWhitespace = 'editorTrimTrailingWhitespace' in record
    ? record.editorTrimTrailingWhitespace
    : defaults.editorTrimTrailingWhitespace;
  if (typeof editorTrimTrailingWhitespace !== 'boolean') {
    throw new Error('editorTrimTrailingWhitespace must be true or false.');
  }
  const editorInsertFinalNewline = 'editorInsertFinalNewline' in record
    ? record.editorInsertFinalNewline
    : defaults.editorInsertFinalNewline;
  if (typeof editorInsertFinalNewline !== 'boolean') {
    throw new Error('editorInsertFinalNewline must be true or false.');
  }
  const editorFormatOnSave = 'editorFormatOnSave' in record
    ? record.editorFormatOnSave
    : defaults.editorFormatOnSave;
  if (typeof editorFormatOnSave !== 'boolean') {
    throw new Error('editorFormatOnSave must be true or false.');
  }
  const editorAutoSave = 'editorAutoSave' in record ? record.editorAutoSave : defaults.editorAutoSave;
  if (typeof editorAutoSave !== 'string' || !autoSaveModes.includes(editorAutoSave as AutoSaveMode)) {
    throw new Error(`Choose one of ${autoSaveModes.join(', ')} for auto save.`);
  }
  const terminalFontFamily = 'terminalFontFamily' in record
    ? checkFontFamily(record.terminalFontFamily, 'Terminal font family')
    : defaults.terminalFontFamily;
  const theme = 'theme' in record ? record.theme : defaults.theme;
  if (typeof theme !== 'string' || !terminalThemeNames.includes(theme as TerminalThemeName)) {
    throw new Error(`Choose one of ${terminalThemeNames.join(', ')} for the terminal theme.`);
  }
  const shellPath = 'shellPath' in record ? record.shellPath : defaults.shellPath;
  if (typeof shellPath !== 'string' || (shellPath && !/^(?:\/|[A-Za-z]:[/\\]|\\\\)/.test(shellPath)) ||
      Array.from(shellPath).some(char => char.charCodeAt(0) < 32)) {
    throw new Error('Enter an absolute shell path or leave it blank for the system default.');
  }
  const language = 'language' in record ? record.language : defaults.language;
  if (language !== 'en' && language !== 'ja') throw new Error('Choose en or ja for the display language.');
  const terminalPaneShortcuts = 'terminalPaneShortcuts' in record ? record.terminalPaneShortcuts : defaults.terminalPaneShortcuts;
  if (typeof terminalPaneShortcuts !== 'boolean') {
    throw new Error('terminalPaneShortcuts must be true or false.');
  }
  const restoreWindows = 'restoreWindows' in record ? record.restoreWindows : defaults.restoreWindows;
  if (typeof restoreWindows !== 'boolean') {
    throw new Error('restoreWindows must be true or false.');
  }
  const terminalControlEnabled = 'terminalControlEnabled' in record ? record.terminalControlEnabled : defaults.terminalControlEnabled;
  if (typeof terminalControlEnabled !== 'boolean') {
    throw new Error('terminalControlEnabled must be true or false.');
  }
  const servers = (record.languageServers ?? {}) as Record<string, unknown>;
  return {
    uiTheme: uiTheme as UiTheme,
    showStatusBar,
    editorShowToolbar,
    editorTheme: editorTheme as CodeTheme,
    editorFontSize,
    editorFontFamily,
    editorWordWrap,
    editorRenderWhitespace,
    editorIndentGuides,
    editorTrimTrailingWhitespace,
    editorInsertFinalNewline,
    editorFormatOnSave,
    editorAutoSave: editorAutoSave as AutoSaveMode,
    fontSize,
    terminalFontFamily,
    scrollback,
    theme: theme as TerminalThemeName,
    shellPath,
    language,
    terminalPaneShortcuts,
    terminalControlEnabled,
    restoreWindows,
    languageServers: {
      rust: checkLanguageServer(servers.rust, 'languageServers.rust'),
      python: checkLanguageServer(servers.python, 'languageServers.python'),
    },
  };
}

function load(): Settings {
  if (typeof localStorage === 'undefined') return defaults;
  try {
    const saved = localStorage.getItem(settingsKey);
    return saved ? checkedSettings(JSON.parse(saved)) : defaults;
  } catch {
    return defaults;
  }
}

let settings = load();
const listeners = new Set<() => void>();

export const getSettings = () => settings;

export function subscribeSettings(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function saveSettings(value: unknown) {
  const next = checkedSettings(value);
  if (typeof localStorage !== 'undefined') {
    localStorage.setItem(settingsKey, JSON.stringify(next));
  }
  settings = next;
  for (const listener of listeners) listener();
}

/** ほかのウィンドウが保存した設定を取り込む。保存し直さない */
export function applyStoredSettings(raw: string | null) {
  try {
    settings = raw ? checkedSettings(JSON.parse(raw)) : defaults;
  } catch {
    return;
  }
  for (const listener of listeners) listener();
}

if (typeof window !== 'undefined') {
  window.addEventListener?.('storage', event => {
    if (event.key === settingsKey) applyStoredSettings(event.newValue);
  });
}

export function updateSettings(patch: Partial<Settings>) {
  saveSettings({ ...settings, ...patch });
}

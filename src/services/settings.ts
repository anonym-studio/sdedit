export const settingsKey = 'sdedit.settings';

export const terminalSettingLimits = {
  fontSize: [8, 48],
  scrollback: [0, 100_000],
} as const;

export type Settings = {
  fontSize: number;
  scrollback: number;
  theme: 'dark' | 'light';
  shellPath: string;
  language: 'en' | 'ja';
  terminalPaneShortcuts: boolean;
};

const defaults: Settings = { fontSize: 14, scrollback: 1000, theme: 'dark', shellPath: '', language: 'en', terminalPaneShortcuts: true };

function checkedSettings(value: unknown): Settings {
  if (!value || typeof value !== 'object' || !('fontSize' in value) || !('scrollback' in value)) {
    throw new Error('Provide fontSize and scrollback.');
  }
  const { fontSize, scrollback } = value;
  if (typeof fontSize !== 'number' || !Number.isInteger(fontSize) ||
      fontSize < terminalSettingLimits.fontSize[0] || fontSize > terminalSettingLimits.fontSize[1]) {
    throw new Error('Font size must be an integer from 8 to 48.');
  }
  if (typeof scrollback !== 'number' || !Number.isInteger(scrollback) ||
      scrollback < terminalSettingLimits.scrollback[0] || scrollback > terminalSettingLimits.scrollback[1]) {
    throw new Error('Scrollback must be an integer from 0 to 100,000.');
  }
  const theme = 'theme' in value ? value.theme : defaults.theme;
  const shellPath = 'shellPath' in value ? value.shellPath : defaults.shellPath;
  if (theme !== 'dark' && theme !== 'light') throw new Error('Choose dark or light for the terminal theme.');
  if (typeof shellPath !== 'string' || (shellPath && !/^(?:\/|[A-Za-z]:[/\\]|\\\\)/.test(shellPath)) ||
      Array.from(shellPath).some(char => char.charCodeAt(0) < 32)) {
    throw new Error('Enter an absolute shell path or leave it blank for the system default.');
  }
  const language = 'language' in value ? value.language : defaults.language;
  if (language !== 'en' && language !== 'ja') throw new Error('Choose en or ja for the display language.');
  const terminalPaneShortcuts = 'terminalPaneShortcuts' in value ? value.terminalPaneShortcuts : defaults.terminalPaneShortcuts;
  if (typeof terminalPaneShortcuts !== 'boolean') {
    throw new Error('terminalPaneShortcuts must be true or false.');
  }
  return { fontSize, scrollback, theme, shellPath, language, terminalPaneShortcuts };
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
  localStorage.setItem(settingsKey, JSON.stringify(next));
  settings = next;
  for (const listener of listeners) listener();
}

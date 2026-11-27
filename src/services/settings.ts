export const settingsKey = 'sdedit.settings';

export const terminalSettingLimits = {
  fontSize: [8, 48],
  scrollback: [0, 100_000],
} as const;

const defaults = { fontSize: 14, scrollback: 1000 };
export type Settings = typeof defaults;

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
  return { fontSize, scrollback };
}

function load(): Settings {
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

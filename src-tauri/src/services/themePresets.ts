import type { CodeTheme, Settings, TerminalThemeName, UiTheme } from './settings';

/** Names of the color schemes that are proper nouns and read the same in both languages. */
export const schemeNames = {
  'catppuccin-frappe': 'Catppuccin Frappé',
  'one-dark': 'One Dark',
  'everforest-dark': 'Everforest Dark',
  'gruvbox-material-dark': 'Gruvbox Material Dark',
  'solarized-light': 'Solarized Light',
  'rose-pine-dawn': 'Rosé Pine Dawn',
} as const;

export type ThemePreset = { id: Exclude<UiTheme, 'system'>; uiTheme: UiTheme; editorTheme: CodeTheme; theme: TerminalThemeName };

/** One choice that sets the UI, editor and terminal themes together. */
export const themePresets: readonly ThemePreset[] = [
  { id: 'dark', uiTheme: 'dark', editorTheme: 'abyss', theme: 'dark' },
  { id: 'light', uiTheme: 'light', editorTheme: 'light', theme: 'light' },
  { id: 'midnight', uiTheme: 'midnight', editorTheme: 'abyss', theme: 'dark' },
  { id: 'nord', uiTheme: 'nord', editorTheme: 'nord', theme: 'nord' },
  { id: 'monokai', uiTheme: 'monokai', editorTheme: 'monokai', theme: 'monokai' },
  { id: 'solarized-dark', uiTheme: 'solarized-dark', editorTheme: 'solarized-dark', theme: 'solarized-dark' },
  { id: 'catppuccin-frappe', uiTheme: 'catppuccin-frappe', editorTheme: 'catppuccin-frappe', theme: 'catppuccin-frappe' },
  { id: 'one-dark', uiTheme: 'one-dark', editorTheme: 'one-dark', theme: 'one-dark' },
  { id: 'everforest-dark', uiTheme: 'everforest-dark', editorTheme: 'everforest-dark', theme: 'everforest-dark' },
  { id: 'gruvbox-material-dark', uiTheme: 'gruvbox-material-dark', editorTheme: 'gruvbox-material-dark', theme: 'gruvbox-material-dark' },
  { id: 'solarized-light', uiTheme: 'solarized-light', editorTheme: 'solarized-light', theme: 'solarized-light' },
  { id: 'rose-pine-dawn', uiTheme: 'rose-pine-dawn', editorTheme: 'rose-pine-dawn', theme: 'rose-pine-dawn' },
];

export function matchThemePreset(value: Pick<Settings, 'uiTheme' | 'editorTheme' | 'theme'>): ThemePreset['id'] | 'custom' {
  return themePresets.find(preset => preset.uiTheme === value.uiTheme &&
    preset.editorTheme === value.editorTheme && preset.theme === value.theme)?.id ?? 'custom';
}

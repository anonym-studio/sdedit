import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { codeThemes, terminalThemeNames, uiThemes } from '../src/services/settings.ts';
import { editorPalettes, terminalThemes } from '../src/services/editorThemes.ts';
import { matchThemePreset, themePresets } from '../src/services/themePresets.ts';

const css = readFileSync(new URL('../src/style.css', import.meta.url), 'utf8');
const added = ['catppuccin-frappe', 'one-dark', 'everforest-dark', 'gruvbox-material-dark', 'solarized-light', 'rose-pine-dawn'];
const filled = ['nord', 'monokai', 'solarized-dark'];

function variables(theme) {
  const selector = theme === 'dark' ? ':root {' : `:root[data-theme="${theme}"] {`;
  const start = css.indexOf(selector);
  assert.ok(start >= 0, `style.css has no block for ${theme}`);
  const body = css.slice(start, css.indexOf('\n}', start));
  return Object.fromEntries([...body.matchAll(/(--[\w-]+):\s*(#[0-9a-f]{6});/g)].map(m => [m[1], m[2]]));
}

function contrast(a, b) {
  const luminance = hex => {
    const [r, g, bl] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255)
      .map(v => v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [high, low] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (high + 0.05) / (low + 0.05);
}

function atLeast(theme, foreground, background, ratio, label) {
  const actual = contrast(foreground, background);
  assert.ok(actual >= ratio, `${theme}: ${label} is ${actual.toFixed(2)}, needs ${ratio}`);
}

test('offers the added color schemes for the UI, the editor and the terminal (TH1)', () => {
  for (const id of [...added, ...filled]) {
    assert.ok(uiThemes.includes(id), `UI ${id}`);
    assert.ok(codeThemes.includes(id), `editor ${id}`);
    assert.ok(terminalThemeNames.includes(id), `terminal ${id}`);
  }
  assert.equal(uiThemes.filter(id => id !== 'system').length, 12);
});

test('keeps UI, editor and terminal text readable in every theme (TH1)', () => {
  for (const theme of uiThemes.filter(id => id !== 'system')) {
    const v = variables(theme);
    for (const surface of ['--canvas', '--chrome', '--sidebar']) atLeast(theme, v['--text'], v[surface], 4.5, `text on ${surface}`);
    for (const surface of ['--canvas', '--sidebar']) atLeast(theme, v['--muted'], v[surface], 3.5, `muted on ${surface}`);
    atLeast(theme, v['--accent'], v['--canvas'], 3, 'accent');
    atLeast(theme, v['--accent-fg'], v['--accent'], 4.5, 'text on accent');
    atLeast(theme, v['--selected-fg'], v['--accent-bg'], 4.5, 'selected text');
    atLeast(theme, v['--danger'], v['--canvas'], 3, 'danger');
  }
  for (const id of codeThemes) atLeast(id, editorPalettes[id].foreground, editorPalettes[id].background, 4.5, 'editor text');
  for (const id of terminalThemeNames) atLeast(id, terminalThemes[id].foreground, terminalThemes[id].background, 4.5, 'terminal text');
});

test('defines all 16 terminal colors for the added schemes (TH1)', () => {
  const names = ['black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white'];
  for (const id of added) {
    for (const name of [...names, ...names.map(n => `bright${n[0].toUpperCase()}${n.slice(1)}`)]) {
      assert.match(terminalThemes[id][name] ?? '', /^#[0-9a-f]{6}$/, `${id} ${name}`);
    }
  }
});

test('switches UI, editor and terminal together and recognizes custom mixes (TH1)', () => {
  for (const preset of themePresets) {
    assert.ok(uiThemes.includes(preset.uiTheme) && codeThemes.includes(preset.editorTheme) && terminalThemeNames.includes(preset.theme));
    assert.equal(matchThemePreset(preset), preset.id);
  }
  assert.equal(themePresets.length, 12);
  assert.equal(matchThemePreset({ uiTheme: 'nord', editorTheme: 'abyss', theme: 'nord' }), 'custom');
  assert.equal(matchThemePreset({ uiTheme: 'system', editorTheme: 'abyss', theme: 'dark' }), 'custom');
});

import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import type { Extension } from '@codemirror/state';
import { EditorView, highlightWhitespace } from '@codemirror/view';
import { tags } from '@lezer/highlight';
import type { CodeTheme, TerminalThemeName } from './settings';

type EditorPalette = {
  dark: boolean;
  background: string;
  foreground: string;
  gutterBg: string;
  gutterColor: string;
  gutterBorder: string;
  activeLine: string;
  selection: string;
  cursor: string;
  keyword: string;
  string: string;
  number: string;
  type: string;
  func: string;
  comment: string;
  heading: string;
  link: string;
  invalid: string;
  scrollbarThumb: string;
  scrollbarThumbHover: string;
  scrollbarThumbActive: string;
};

const editorPalettes: Record<CodeTheme, EditorPalette> = {
  abyss: {
    dark: true,
    background: '#18191e',
    foreground: '#e7e6ef',
    gutterBg: '#18191e',
    gutterColor: '#7f7d8f',
    gutterBorder: '#303139',
    activeLine: '#252631',
    selection: '#403952',
    cursor: '#c5b7ff',
    keyword: '#c5b7ff',
    string: '#afd7a8',
    number: '#f2bf95',
    type: '#f0d795',
    func: '#a9c9fa',
    comment: '#9794a7',
    heading: '#d4caff',
    link: '#a9c9fa',
    invalid: '#ffbcac',
    scrollbarThumb: '#9794a76b',
    scrollbarThumbHover: '#9794a7c2',
    scrollbarThumbActive: '#9794a7eb',
  },
  light: {
    dark: false,
    background: '#ffffff',
    foreground: '#232430',
    gutterBg: '#f6f7fb',
    gutterColor: '#84869a',
    gutterBorder: '#e2e4ec',
    activeLine: '#f0f2f9',
    selection: '#d5daf5',
    cursor: '#5243b8',
    keyword: '#6938c7',
    string: '#2a7a3e',
    number: '#b3541e',
    type: '#8a6200',
    func: '#1f5ec4',
    comment: '#7b7f92',
    heading: '#4a2fb3',
    link: '#1f5ec4',
    invalid: '#c43b3b',
    scrollbarThumb: '#65687b66',
    scrollbarThumbHover: '#65687bc2',
    scrollbarThumbActive: '#65687beb',
  },
  nord: {
    dark: true,
    background: '#242933',
    foreground: '#e5e9f0',
    gutterBg: '#242933',
    gutterColor: '#7b88a1',
    gutterBorder: '#353d4c',
    activeLine: '#2e3440',
    selection: '#434c5e',
    cursor: '#88c0d0',
    keyword: '#81a1c1',
    string: '#a3be8c',
    number: '#b48ead',
    type: '#8fbcbb',
    func: '#88c0d0',
    comment: '#7b88a1',
    heading: '#88c0d0',
    link: '#88c0d0',
    invalid: '#bf616a',
    scrollbarThumb: '#7b88a170',
    scrollbarThumbHover: '#9aa6bdcc',
    scrollbarThumbActive: '#b8c3d6eb',
  },
  monokai: {
    dark: true,
    background: '#1e1f1c',
    foreground: '#f8f8f2',
    gutterBg: '#1e1f1c',
    gutterColor: '#75715e',
    gutterBorder: '#34352f',
    activeLine: '#2c2d27',
    selection: '#49483e',
    cursor: '#f8f8f0',
    keyword: '#f92672',
    string: '#e6db74',
    number: '#ae81ff',
    type: '#66d9ef',
    func: '#a6e22e',
    comment: '#8b8878',
    heading: '#a6e22e',
    link: '#66d9ef',
    invalid: '#fd5ff1',
    scrollbarThumb: '#8b887870',
    scrollbarThumbHover: '#a8a493cc',
    scrollbarThumbActive: '#c5c1afeb',
  },
  'solarized-dark': {
    dark: true,
    background: '#002b36',
    foreground: '#93a1a1',
    gutterBg: '#002b36',
    gutterColor: '#586e75',
    gutterBorder: '#073642',
    activeLine: '#073642',
    selection: '#144957',
    cursor: '#2aa198',
    keyword: '#859900',
    string: '#2aa198',
    number: '#d33682',
    type: '#b58900',
    func: '#268bd2',
    comment: '#657b83',
    heading: '#268bd2',
    link: '#2aa198',
    invalid: '#dc322f',
    scrollbarThumb: '#657b8375',
    scrollbarThumbHover: '#839496cc',
    scrollbarThumbActive: '#93a1a1eb',
  },
};

export function createEditorAppearance(options: {
  theme: CodeTheme;
  fontSize: number;
  fontFamily: string;
  wordWrap: boolean;
  renderWhitespace?: boolean;
}): Extension {
  const palette = editorPalettes[options.theme] ?? editorPalettes.abyss;
  const fontFamily = options.fontFamily || 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';

  const baseTheme = EditorView.theme({
    '&': {
      height: '100%',
      fontSize: `${options.fontSize}px`,
      color: palette.foreground,
      backgroundColor: palette.background,
    },
    '.cm-content': {
      fontFamily,
      lineHeight: '1.55',
      paddingBlock: '6px',
    },
    '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: palette.activeLine },
    '.cm-cursor': { borderLeftColor: palette.cursor },
    '&.cm-focused .cm-selectionBackground, .cm-selectionBackground': { backgroundColor: palette.selection },
    '.cm-scroller': {
      overflow: 'auto',
      fontFamily,
      '--scrollbar-thumb': palette.scrollbarThumb,
      '--scrollbar-thumb-hover': palette.scrollbarThumbHover,
      '--scrollbar-thumb-active': palette.scrollbarThumbActive,
    },
    '.cm-gutters': {
      backgroundColor: palette.gutterBg,
      color: palette.gutterColor,
      borderRight: `1px solid ${palette.gutterBorder}`,
    },
  }, { dark: palette.dark });

  const highlight = HighlightStyle.define([
    { tag: [tags.keyword, tags.modifier, tags.operatorKeyword], color: palette.keyword },
    { tag: [tags.string, tags.regexp], color: palette.string },
    { tag: [tags.number, tags.bool, tags.null, tags.atom], color: palette.number },
    { tag: [tags.typeName, tags.className], color: palette.type },
    { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: palette.func },
    { tag: [tags.comment, tags.meta, tags.processingInstruction], color: palette.comment },
    { tag: tags.heading, color: palette.heading, fontWeight: 'bold' },
    { tag: tags.link, color: palette.link, textDecoration: 'underline' },
    { tag: tags.emphasis, fontStyle: 'italic' },
    { tag: tags.strong, fontWeight: 'bold' },
    { tag: tags.strikethrough, textDecoration: 'line-through' },
    { tag: tags.invalid, color: palette.invalid },
  ]);

  return [
    baseTheme,
    syntaxHighlighting(highlight),
    ...(options.wordWrap ? [EditorView.lineWrapping] : []),
    ...(options.renderWhitespace ? [highlightWhitespace()] : []),
  ];
}

export const terminalThemes: Record<TerminalThemeName, {
  background: string;
  foreground: string;
  cursor: string;
  selectionBackground: string;
  scrollbarSliderBackground: string;
  scrollbarSliderHoverBackground: string;
  scrollbarSliderActiveBackground: string;
  overviewRulerBorder: string;
}> = {
  dark: {
    background: '#18191e',
    foreground: '#dedee8',
    cursor: '#c5b7ff',
    selectionBackground: '#514665',
    scrollbarSliderBackground: '#a4a2b36b',
    scrollbarSliderHoverBackground: '#a4a2b3c2',
    scrollbarSliderActiveBackground: '#a4a2b3eb',
    overviewRulerBorder: 'transparent',
  },
  light: {
    background: '#f5f5fa',
    foreground: '#242434',
    cursor: '#494072',
    selectionBackground: '#d4c9f2',
    scrollbarSliderBackground: '#65687b66',
    scrollbarSliderHoverBackground: '#65687bc2',
    scrollbarSliderActiveBackground: '#65687beb',
    overviewRulerBorder: 'transparent',
  },
  nord: {
    background: '#242933',
    foreground: '#e5e9f0',
    cursor: '#88c0d0',
    selectionBackground: '#434c5e',
    scrollbarSliderBackground: '#7b88a170',
    scrollbarSliderHoverBackground: '#9aa6bdcc',
    scrollbarSliderActiveBackground: '#b8c3d6eb',
    overviewRulerBorder: 'transparent',
  },
  monokai: {
    background: '#1e1f1c',
    foreground: '#f8f8f2',
    cursor: '#a6e22e',
    selectionBackground: '#49483e',
    scrollbarSliderBackground: '#8b887870',
    scrollbarSliderHoverBackground: '#a8a493cc',
    scrollbarSliderActiveBackground: '#c5c1afeb',
    overviewRulerBorder: 'transparent',
  },
  'solarized-dark': {
    background: '#002b36',
    foreground: '#93a1a1',
    cursor: '#2aa198',
    selectionBackground: '#144957',
    scrollbarSliderBackground: '#657b8375',
    scrollbarSliderHoverBackground: '#839496cc',
    scrollbarSliderActiveBackground: '#93a1a1eb',
    overviewRulerBorder: 'transparent',
  },
};

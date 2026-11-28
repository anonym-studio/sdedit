import assert from 'node:assert/strict';
import test from 'node:test';
import {
  defaultIndentForFile,
  detectIndentation,
  isImageFile,
  isJsoncFile,
  languageDisplayName,
  nextIndentSetting,
  parseGoToLineInput,
  parseQuickOpenQuery,
} from '../src/services/editorMeta.ts';

test('languageDisplayName maps known extensions, filenames, and JSONC (B5, B6)', () => {
  assert.equal(languageDisplayName('src/main.tsx'), 'TypeScript JSX');
  assert.equal(languageDisplayName('src-tauri/src/main.rs'), 'Rust');
  assert.equal(languageDisplayName('README.md'), 'Markdown');
  assert.equal(languageDisplayName('tsconfig.json'), 'JSON with Comments');
  assert.equal(languageDisplayName('Dockerfile'), 'Dockerfile');
  assert.equal(languageDisplayName('Makefile'), 'Makefile');
  assert.equal(languageDisplayName('.env.local'), 'INI / Env');
  assert.equal(languageDisplayName('query.sql'), 'SQL');
  assert.equal(languageDisplayName('main.cpp'), 'C++');
  assert.equal(languageDisplayName('notes.txt'), 'Plain Text');
  assert.equal(isJsoncFile('tsconfig.app.json'), true);
  assert.equal(isJsoncFile('package.json'), false);
  assert.equal(isImageFile('logo.PNG'), true);
  assert.equal(isImageFile('photo.webp'), true);
  assert.equal(isImageFile('main.ts'), false);
  // LG-01: shebang 判定
  assert.equal(languageDisplayName('deploy', '#!/usr/bin/env python3\nprint(1)\n'), 'Python');
  assert.equal(languageDisplayName('run', '#!/bin/bash\necho hi\n'), 'Shell');
  assert.equal(languageDisplayName('cli', '#!/usr/bin/env node\nconsole.log(1)\n'), 'JavaScript');
});

test('detectIndentation detects tabs, 2 spaces, 4 spaces, and language defaults', () => {
  assert.deepEqual(detectIndentation('func main() {\n\tfmt.Println("hi")\n}\n', 'main.go'), { kind: 'tabs', size: 4 });
  assert.deepEqual(detectIndentation('def run():\n    x = 1\n    if x:\n        return x\n', 'app.py'), { kind: 'spaces', size: 4 });
  assert.deepEqual(detectIndentation('export function a() {\n  const b = 1;\n  if (b) {\n    return b;\n  }\n}\n', 'a.ts'), { kind: 'spaces', size: 2 });
  assert.deepEqual(detectIndentation('', 'lib.rs'), defaultIndentForFile('lib.rs'));
  assert.deepEqual(defaultIndentForFile('main.go'), { kind: 'tabs', size: 4 });
});

test('nextIndentSetting cycles through Spaces 2 -> Spaces 4 -> Tabs 4 -> Spaces 2', () => {
  const a = nextIndentSetting({ kind: 'spaces', size: 2 });
  assert.deepEqual(a, { kind: 'spaces', size: 4 });
  const b = nextIndentSetting(a);
  assert.deepEqual(b, { kind: 'tabs', size: 4 });
  assert.deepEqual(nextIndentSetting(b), { kind: 'spaces', size: 2 });
});

test('parseGoToLineInput parses line and line:column and clamps to maxLines', () => {
  assert.deepEqual(parseGoToLineInput('42', 100), { line: 42, column: 1 });
  assert.deepEqual(parseGoToLineInput('42:15', 100), { line: 42, column: 15 });
  assert.deepEqual(parseGoToLineInput('999,3', 50), { line: 50, column: 3 });
  assert.equal(parseGoToLineInput('0', 50), undefined);
  assert.equal(parseGoToLineInput('abc', 50), undefined);
});

test('parseQuickOpenQuery extracts file query and optional line/column (NV-02)', () => {
  assert.deepEqual(parseQuickOpenQuery('main.tsx'), { fileQuery: 'main.tsx' });
  assert.deepEqual(parseQuickOpenQuery('src/main.tsx:42'), { fileQuery: 'src/main.tsx', line: 42, column: 1 });
  assert.deepEqual(parseQuickOpenQuery('src/main.tsx:42:10'), { fileQuery: 'src/main.tsx', line: 42, column: 10 });
  assert.deepEqual(parseQuickOpenQuery('  README.md:1:5  '), { fileQuery: 'README.md', line: 1, column: 5 });
  assert.deepEqual(parseQuickOpenQuery('main.tsx:0'), { fileQuery: 'main.tsx:0' });
  assert.deepEqual(parseQuickOpenQuery(':12'), { fileQuery: '', line: 12, column: 1 });
});

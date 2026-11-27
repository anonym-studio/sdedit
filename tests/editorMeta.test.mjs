import assert from 'node:assert/strict';
import test from 'node:test';
import {
  defaultIndentForFile,
  detectIndentation,
  isJsoncFile,
  languageDisplayName,
  nextIndentSetting,
  parseGoToLineInput,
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

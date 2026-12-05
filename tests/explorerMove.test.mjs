import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { dropDirectory } from '../src/services/filePaths.ts';

test('BG4: dropping on a file moves into the folder that holds it', () => {
  assert.equal(dropDirectory({ path: '/work/src', isDirectory: true }), '/work/src');
  assert.equal(dropDirectory({ path: '/work/src/main.ts', isDirectory: false }), '/work/src');
  assert.equal(dropDirectory({ path: '/work/README.md', isDirectory: false }), '/work');
  assert.equal(dropDirectory({ path: 'C:\\work\\src\\main.ts', isDirectory: false }), 'C:\\work\\src');
});

test('BG3: hovering a primary button keeps its accent background', () => {
  const css = readFileSync(new URL('../src/style.css', import.meta.url), 'utf8');
  const rule = css.match(/^\.button-primary:enabled:hover\s*\{([^}]*)\}/m);
  assert.ok(rule, 'hover rule for .button-primary');
  assert.match(rule[1], /background:\s*var\(--accent\)/);
});

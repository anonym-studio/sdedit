import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

const read = path => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');

// FitAddon takes the height and width of the terminal's parent and does not subtract that parent's padding.
test('BG5: the element the terminal is opened in has no padding', () => {
  const rule = read('src/style.css').match(/^\.terminal-surface\s*\{([^}]*)\}/m);
  assert.ok(rule, 'rule for .terminal-surface');
  assert.doesNotMatch(rule[1], /padding/);
  assert.match(rule[1], /height:\s*100%/);
  assert.match(read('src/components/workspace/TerminalTab.tsx'), /terminal\.open\(surface\.current!?\)/);
});

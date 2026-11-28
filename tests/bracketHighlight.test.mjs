import assert from 'node:assert/strict';
import test from 'node:test';
import { collectBracketMarks } from '../src/services/bracketHighlight.ts';

test('collectBracketMarks assigns cyclic nesting levels and ignores strings and line comments (VW-03)', () => {
  const code = 'fn({ a: [1, "(ignored)"] }) // (comment)\n';
  const marks = collectBracketMarks(code);
  assert.deepEqual(
    marks.map(m => [code[m.pos], m.level]),
    [
      ['(', 0],
      ['{', 1],
      ['[', 2],
      [']', 2],
      ['}', 1],
      [')', 0],
    ],
  );
});

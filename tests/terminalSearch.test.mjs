import assert from 'node:assert/strict';
import test from 'node:test';
import { findTerminalMatches, stepMatchIndex } from '../src/services/terminalSearch.ts';

test('findTerminalMatches finds case-insensitive and case-sensitive matches across scrollback lines (TM-14)', () => {
  const lines = [
    'Build started',
    'error: missing semicolon (Error)',
    'Done with 1 error',
  ];
  const insensitive = findTerminalMatches(lines, 'error', false);
  assert.deepEqual(insensitive, [
    { row: 1, column: 0, length: 5 },
    { row: 1, column: 26, length: 5 },
    { row: 2, column: 12, length: 5 },
  ]);

  const sensitive = findTerminalMatches(lines, 'Error', true);
  assert.deepEqual(sensitive, [{ row: 1, column: 26, length: 5 }]);

  assert.deepEqual(findTerminalMatches(lines, '', false), []);
});

test('stepMatchIndex wraps forwards and backwards cleanly (TM-14)', () => {
  assert.equal(stepMatchIndex(0, -1, false), -1);
  assert.equal(stepMatchIndex(3, -1, false), 0);
  assert.equal(stepMatchIndex(3, -1, true), 2);
  assert.equal(stepMatchIndex(3, 2, false), 0);
  assert.equal(stepMatchIndex(3, 0, true), 2);
});

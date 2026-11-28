import assert from 'node:assert/strict';
import test from 'node:test';
import { computeGutterHunks, computeInlineDiff, parseSideBySideDiff } from '../src/services/diffModel.ts';

test('parseSideBySideDiff aligns removed/added pairs with inline diff and tracks hunks (E6)', () => {
  const patch = [
    'diff --git a/a.ts b/a.ts',
    '@@ -1,3 +1,4 @@',
    ' const a = 1;',
    '-const b = 2;',
    '+const b = 20;',
    '+const c = 3;',
    ' const d = 4;',
  ].join('\n');

  const { rows, hunkRows } = parseSideBySideDiff(patch);
  assert.equal(hunkRows.length, 1);
  const changedRow = rows.find(r => r.left.kind === 'removed' && r.right.kind === 'added');
  assert.ok(changedRow);
  assert.equal(changedRow.left.line, 2);
  assert.equal(changedRow.right.line, 2);
  assert.ok(changedRow.right.spans?.some(s => s.changed && s.text === '0'));

  const addedOnly = rows.find(r => r.left.kind === 'empty' && r.right.kind === 'added');
  assert.ok(addedOnly);
  assert.equal(addedOnly.right.line, 3);
});

test('computeInlineDiff isolates changed middle substring (E6)', () => {
  const { left, right } = computeInlineDiff('hello world!', 'hello sdedit!');
  assert.deepEqual(left.filter(s => s.changed).map(s => s.text), ['world']);
  assert.deepEqual(right.filter(s => s.changed).map(s => s.text), ['sdedit']);
});

test('computeGutterHunks detects added, modified, and deleted hunks with base lines for revert (E7)', () => {
  const base = 'a\nb\nc\nd\n';
  const current = 'a\nB\nc\ne\nf\n';
  const hunks = computeGutterHunks(base, current);
  assert.equal(hunks.length, 2);
  assert.equal(hunks[0].kind, 'modified');
  assert.equal(hunks[0].startLine, 2);
  assert.deepEqual(hunks[0].baseLines, ['b']);
  assert.equal(hunks[1].kind, 'modified');
  assert.equal(hunks[1].startLine, 4);
  assert.deepEqual(hunks[1].baseLines, ['d']);
});

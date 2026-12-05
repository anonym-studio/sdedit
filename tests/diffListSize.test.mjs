import test from 'node:test';
import assert from 'node:assert/strict';
import { clampListHeight, minimumListHeight, parseListHeight } from '../src/services/diffListSize.ts';

test('keeps a dragged file list between two rows and 70% of the panel', () => {
  assert.equal(clampListHeight(10, 600), minimumListHeight);
  assert.equal(clampListHeight(200.4, 600), 200);
  assert.equal(clampListHeight(900, 600), 420);
  assert.equal(clampListHeight(300, 40), minimumListHeight);
});

test('ignores a missing or broken saved height', () => {
  for (const raw of [null, '', 'tall', '-5', '3', 'Infinity']) assert.equal(parseListHeight(raw), undefined);
  assert.equal(parseListHeight('220'), 220);
});

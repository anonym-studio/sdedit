import assert from 'node:assert/strict';
import test from 'node:test';
import { computeIndentGuideOffsets } from '../src/services/indentGuides.ts';

test('computeIndentGuideOffsets marks space and tab indent boundaries accurately (E4)', () => {
  assert.deepEqual(computeIndentGuideOffsets('plain', 2), []);
  assert.deepEqual(computeIndentGuideOffsets('  two', 2), [0]);
  assert.deepEqual(computeIndentGuideOffsets('    four', 2), [0, 2]);
  assert.deepEqual(computeIndentGuideOffsets('      six', 2), [0, 2, 4]);
  assert.deepEqual(computeIndentGuideOffsets('\t\ttabs', 4), [0, 1]);
  assert.deepEqual(computeIndentGuideOffsets('    four', 4), [0]);
});

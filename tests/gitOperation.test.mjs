import assert from 'node:assert/strict';
import test from 'node:test';

const { getGitOperation, runGitOperation } = await import('../src/services/gitOperation.ts');

test('GB1: an operation keeps running without its dialog, and only one runs at a time', async () => {
  let finish;
  const first = runGitOperation('branch', () => new Promise(resolve => { finish = resolve; }), String);
  assert.equal(getGitOperation().busy, 'branch');
  assert.equal(await runGitOperation('fetch', () => assert.fail('must not run'), String), false);
  finish('done');
  assert.equal(await first, true);
  assert.deepEqual(getGitOperation(), { notice: 'done' });
  assert.equal(await runGitOperation('pull', () => Promise.reject(new Error('no')), error => `explained ${error.message}`), false);
  assert.deepEqual(getGitOperation(), { error: 'explained no' });
});

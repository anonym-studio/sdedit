import test from 'node:test';
import assert from 'node:assert/strict';
import { TerminalStatusStore, sortTerminalStatuses } from '../src/services/terminalStatus.ts';

test('TerminalStatusStore preserves state after viewing and sorts waiting terminals oldest-first (AG-01, AG-02)', () => {
  const store = new TerminalStatusStore();
  store.upsert({ panelId: 'p1', sessionId: 's1', title: 'build', state: 'running', reason: 'Terminal started', updatedAt: 100 });
  store.upsert({ panelId: 'p2', sessionId: 's2', title: 'claude', state: 'waiting', reason: 'wsctl notify: needs input', updatedAt: 300 });
  store.upsert({ panelId: 'p3', sessionId: 's3', title: 'codex', state: 'waiting', reason: 'Terminal bell', updatedAt: 200 });
  store.upsert({ panelId: 'p4', sessionId: 's4', title: 'test', state: 'error', reason: 'Exit code 1', updatedAt: 150 });
  store.upsert({ panelId: 'p5', sessionId: 's5', title: 'lint', state: 'completed', reason: 'Exit code 0', updatedAt: 50 });

  const sorted = store.listSorted();
  assert.deepEqual(sorted.map(item => item.panelId), ['p3', 'p2', 'p4', 'p1', 'p5']);
  assert.equal(store.nextWaiting()?.panelId, 'p3');
  assert.equal(store.nextWaiting('p3')?.panelId, 'p2');
  assert.equal(store.nextWaiting('p2')?.panelId, 'p4');
  assert.equal(store.nextWaiting('p4')?.panelId, 'p3');

  // タイトル更新しても状態と updatedAt は維持される
  store.updateTitle('p3', 'codex-worker');
  const updated = store.getSnapshot().get('p3');
  assert.equal(updated?.title, 'codex-worker');
  assert.equal(updated?.state, 'waiting');
  assert.equal(updated?.updatedAt, 200);
});

test('sortTerminalStatuses handles empty input safely', () => {
  assert.deepEqual(sortTerminalStatuses([]), []);
});

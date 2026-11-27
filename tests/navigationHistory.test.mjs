import assert from 'node:assert/strict';
import test from 'node:test';
import { NavigationHistory } from '../src/services/navigationHistory.ts';

test('NavigationHistory tracks back/forward navigation and recent files (NV-02, NV-03)', () => {
  const history = new NavigationHistory();
  assert.equal(history.canBack(), false);
  assert.equal(history.canForward(), false);

  history.push({ path: '/ws/a.ts', name: 'a.ts', relativePath: 'a.ts', line: 10, column: 1 });
  history.push({ path: '/ws/b.ts', name: 'b.ts', relativePath: 'b.ts', line: 20, column: 5 });
  history.push({ path: '/ws/a.ts', name: 'a.ts', relativePath: 'a.ts', line: 30, column: 2 });

  assert.equal(history.canBack(), true);
  assert.equal(history.canForward(), false);
  assert.deepEqual(history.getRecentFiles().map(item => item.path), ['/ws/a.ts', '/ws/b.ts']);

  assert.equal(history.back()?.path, '/ws/b.ts');
  assert.equal(history.back()?.line, 10);
  assert.equal(history.canBack(), false);
  assert.equal(history.canForward(), true);

  assert.equal(history.forward()?.path, '/ws/b.ts');
  // 途中から新規 push すると forward 履歴は切り捨てられる
  history.push({ path: '/ws/c.ts', name: 'c.ts', relativePath: 'c.ts' });
  assert.equal(history.canForward(), false);

  history.renamePath('/ws/c.ts', '/ws/renamed.ts');
  assert.equal(history.getRecentFiles()[0].path, '/ws/renamed.ts');
});

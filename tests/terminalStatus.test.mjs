import test from 'node:test';
import assert from 'node:assert/strict';
import { TerminalStatusStore, advanceActivity, ignoresBell, initialActivity, sortTerminalStatuses } from '../src/services/terminalStatus.ts';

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

// 計画 v0.1.4 5.4節、5.5節の場面。時刻はミリ秒
const shell = { shell: true, group: 100 };
const program = (group = 200) => ({ shell: false, group });
function run(start, ...events) {
  return events.reduce(advanceActivity, start);
}
const fg = (foreground, now) => ({ type: 'foreground', foreground, now });
const input = now => ({ type: 'input', now });
const tick = now => ({ type: 'tick', now });
const signal = (state, now) => ({ type: 'signal', state, reason: state, now });
const started = () => initialActivity('running', 'Terminal started');
const prompt = () => run(started(), fg(shell, 0), tick(1000));

test('a shell at its prompt becomes idle after one second (S1, S2, S3, S16)', () => {
  assert.equal(run(started(), fg(shell, 0), tick(999)).state, 'running');
  assert.equal(prompt().state, 'idle');
  const command = run(prompt(), input(2000), fg(program(), 2100), tick(9000));
  assert.equal(command.state, 'running');
  assert.equal(run(command, fg(shell, 12000), tick(13000)).state, 'idle');
  assert.equal(run(prompt(), input(2000), tick(2999)).state, 'running');
  assert.equal(run(prompt(), input(2000), tick(3000)).state, 'idle');
  // 短い合間がある繰り返し処理
  assert.equal(run(command, fg(shell, 9100), fg(program(201), 9600), tick(10200)).state, 'running');
});

test('a program started without Enter makes an idle terminal running', () => {
  assert.equal(run(prompt(), fg(program(), 2000)).state, 'running');
});

test('waiting ends when the program that asked for it exits later, not right after (S6, S7, S8, S9)', () => {
  const agent = run(prompt(), input(2000), fg(program(), 2100), signal('waiting', 10000));
  assert.equal(agent.state, 'waiting');
  assert.equal(run(agent, input(11000)).state, 'running');
  assert.equal(run(agent, fg(shell, 12000)).state, 'idle');
  // 通知の直後にコマンドが終了した場合は保つ
  assert.equal(run(agent, fg(shell, 11000), tick(60000)).state, 'waiting');
  // 合図と前面の切り替わりが逆の順で届いても同じ
  const late = run(prompt(), input(2000), signal('waiting', 2600), fg(program(), 2700), fg(shell, 3000), tick(60000));
  assert.equal(late.state, 'waiting');
  const after = run(prompt(), input(2000), fg(program(), 2100), fg(shell, 5000), signal('waiting', 5100), tick(60000));
  assert.equal(after.state, 'waiting');
});

test('completed and error survive the return to the prompt until the next Enter (S10, S11)', () => {
  for (const state of ['completed', 'error']) {
    const done = run(prompt(), input(2000), fg(program(), 2100), signal(state, 3000), fg(shell, 9000), tick(60000));
    assert.equal(done.state, state);
    assert.equal(run(done, input(61000)).state, 'running');
  }
});

test('a bell at the shell prompt is ignored, and one from a program is not (S4)', () => {
  assert.equal(ignoresBell(prompt()), true);
  assert.equal(ignoresBell(run(prompt(), input(2000), fg(program(), 2100))), false);
  assert.equal(ignoresBell(started()), false);
});

test('terminals that cannot be judged show no state until a signal', () => {
  const unknown = initialActivity(undefined, '');
  assert.equal(run(unknown, input(10), tick(5000)).state, undefined);
  const signalled = run(unknown, signal('waiting', 100));
  assert.equal(signalled.state, 'waiting');
  assert.equal(run(signalled, input(200), tick(5000)).state, 'running');
});

test('idle terminals sort last and are not offered as notifications', () => {
  const store = new TerminalStatusStore();
  store.upsert({ panelId: 'a', sessionId: 'a', title: 'a', state: 'idle', reason: '', updatedAt: 1 });
  store.upsert({ panelId: 'b', sessionId: 'b', title: 'b', state: 'completed', reason: '', updatedAt: 2 });
  assert.deepEqual(store.listSorted().map(item => item.panelId), ['b', 'a']);
  assert.equal(store.nextWaiting(), undefined);
});

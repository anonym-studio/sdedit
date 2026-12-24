import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import test from 'node:test';

registerHooks({
  resolve: (specifier, context, next) => next(specifier.startsWith('./') && !/\.[a-z]+$/i.test(specifier) ? `${specifier}.ts` : specifier, context),
});

const saved = new Map();
globalThis.localStorage = {
  getItem: key => saved.get(key) ?? null, setItem: (key, value) => saved.set(key, value), removeItem: key => saved.delete(key),
};
const message = await import('../src/services/agentMessage.ts');
const { CommentStore, commentMoved } = await import('../src/services/agentComments.ts');

test('AI1: text reaches only a running terminal, without a final newline', () => {
  const pasted = [];
  let bracketed = true;
  const input = panelId => ({ panelId, bracketedPaste: () => bracketed, paste: text => pasted.push([panelId, text]) });
  const close = message.registerTerminalInput('s1', input('p1'));
  message.registerTerminalInput('s2', input('p2'));
  assert.equal(message.sendToTerminal('s2', 'one\ntwo\n\n'), undefined);
  assert.deepEqual(pasted, [['p2', 'one\ntwo']]);
  // 最後に送った端末を既定にする
  assert.deepEqual(message.sendTargets().map(target => target.sessionId), ['s2', 's1']);
  // 改行が Enter として扱われる端末には、複数行を送らない
  bracketed = false;
  assert.equal(message.sendToTerminal('s1', 'one\ntwo'), 'multiline');
  assert.equal(message.sendToTerminal('s1', 'one\n'), undefined);
  assert.equal(pasted.at(-1)[1], 'one');
  bracketed = true;
  close();
  assert.equal(message.sendToTerminal('s1', 'x'), 'ended');
  assert.equal(message.sendToTerminal('another-window', 'x'), 'ended');
  for (const text of ['a\x1b[201~\rrm', 'a\x03', 'a\x00', 'a\x9b']) assert.equal(message.sendToTerminal('s2', text), 'control');
  assert.equal(message.sendToTerminal('s2', ' \n'), 'empty');
  assert.equal(pasted.length, 2);
});

test('AI2: comments keep the file, the quoted line, and multi-line text in Japanese', () => {
  assert.equal(message.formatComments([
    { relativePath: 'src/a.rs', line: 3, text: '    let 名前 = "`x`";', body: '名前を直す\n"引用" も残す\n' },
    { relativePath: 'b.py', line: 1, text: '', body: 'x' },
  ]), 'src/a.rs:3\n> let 名前 = "`x`";\n\n名前を直す\n"引用" も残す\n\nb.py:1\n\nx\n');
});

test('AI3: selections and output keep their code fences closed', () => {
  assert.equal(message.formatSelection('a.md', 2, 4, '```js\nx\n```\n'), 'a.md:2-4\n\n````\n```js\nx\n```\n````\n');
  assert.equal(message.formatSelection('a.rs', 2, 2, 'x'), 'a.rs:2\n\n```\nx\n```\n');
  assert.equal(message.formatTerminalOutput('zsh', 'a  \nb   '), 'zsh\n\n```\na\nb\n```\n');
  assert.equal(message.formatProblems([{ relativePath: 'a.rs', line: 1, column: 2, severity: 'error', message: 'x\ny' }]), 'a.rs:1:2 error: x\n  y\n');
});

test('AI2: a comment on a line of a CRLF diff still matches the line', () => {
  const store = new CommentStore('/work/crlf');
  store.add({ relativePath: 'a.rs', line: 1, text: 'foo\r', body: 'x' });
  const [comment] = store.getSnapshot();
  assert.equal(commentMoved(comment, 'foo\nbar'), false);
  assert.equal(commentMoved(comment, 'bar'), true);
  store.remove(comment.id);
});

test('AI2: comments are stored per folder and survive a restart', () => {
  const store = new CommentStore('/work/a');
  store.add({ relativePath: 'b.rs', line: 9, text: 'x', body: 'later' });
  store.add({ relativePath: 'a.rs', line: 2, text: 'y', body: 'first' });
  const [first] = store.getSnapshot();
  assert.equal(first.body, 'first');
  store.markSent([first.id]);
  const reopened = new CommentStore('/work/a');
  assert.deepEqual(reopened.getSnapshot().map(comment => comment.sent), [true, false]);
  assert.deepEqual(new CommentStore('/work/b').getSnapshot(), []);
  // 書き直したコメントは、まだ送っていないものとして扱う
  reopened.edit(first.id, 'again');
  assert.equal(reopened.getSnapshot()[0].sent, false);
  for (const { id } of reopened.getSnapshot()) reopened.remove(id);
  assert.equal(saved.size, 0);
  saved.set('sdedit.comments.v1:/work/c', '{broken');
  assert.deepEqual(new CommentStore('/work/c').getSnapshot(), []);
});

test('AI2: a comment whose line changed is reported without moving it', () => {
  const comment = { line: 2, text: 'b' };
  assert.equal(commentMoved(comment, 'a\nb\nc'), false);
  assert.equal(commentMoved(comment, 'new\na\nb'), true);
  assert.equal(commentMoved(comment, 'a'), true);
  assert.equal(commentMoved(comment, undefined), true);
});

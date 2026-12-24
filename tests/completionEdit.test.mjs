import assert from 'node:assert/strict';
import test from 'node:test';
import { EditorState } from '@codemirror/state';

const { applyCompletion } = await import('../src/services/completionEdit.ts');

/** 画面の代わり。`type` で利用者の入力を表す */
function editor(doc, cursor) {
  const listeners = new Set();
  const view = {
    state: EditorState.create({ doc, selection: { anchor: cursor } }),
    dispatches: 0,
    dispatch(spec) {
      const transaction = view.state.update(spec);
      view.state = transaction.state;
      view.dispatches += 1;
      for (const listener of listeners) listener(transaction.changes);
    },
  };
  const document = { subscribeView: listener => { listeners.add(listener); return () => listeners.delete(listener); } };
  return {
    view, document, listeners, text: () => view.state.doc.toString(), cursor: () => view.state.selection.main.head,
    type: insert => { const at = view.state.selection.main.head; view.dispatch({ changes: { from: at, insert }, selection: { anchor: at + insert.length } }); },
  };
}
const later = () => { let resolve; const promise = new Promise(done => { resolve = done; }); return { promise, resolve }; };
const settle = () => new Promise(resolve => setImmediate(resolve));

test('LS3: a server completion is inserted at once, and typing on keeps it', async () => {
  const it = editor('// top\npri', 10);
  const details = later();
  applyCompletion(it.view, it.document, { start: 7, end: 10, insert: 'println', wait: false }, () => details.promise);
  assert.equal(it.text(), '// top\nprintln');
  it.type('(');
  details.resolve([{ from: 0, to: 0, insert: 'use a;\n' }]);
  await settle();
  assert.equal(it.text(), 'use a;\n// top\nprintln(');
  assert.equal(it.cursor(), it.text().length);
  assert.equal(it.listeners.size, 0);
});

test('LS3: details are requested before the text changes', () => {
  const it = editor('pri', 3);
  let seen;
  applyCompletion(it.view, it.document, { start: 0, end: 3, insert: 'println', wait: false }, () => { seen = it.text(); return new Promise(() => {}); });
  assert.equal(seen, 'pri');
});

test('E5: an auto import waits for its edits and is one undo step', async () => {
  const it = editor('Ma', 2);
  const details = later();
  applyCompletion(it.view, it.document, { start: 0, end: 2, insert: 'Map', wait: true }, () => details.promise);
  assert.equal(it.text(), 'Ma');
  details.resolve([{ from: 0, to: 0, insert: 'import;\n' }]);
  await settle();
  assert.deepEqual([it.text(), it.cursor(), it.view.dispatches], ['import;\nMap', 11, 1]);
});

test('E5: typing while waiting for an auto import keeps both the completion and the typed text', async () => {
  const it = editor('a.', 2);
  const details = later();
  applyCompletion(it.view, it.document, { start: 2, end: 2, insert: 'map', wait: true }, () => details.promise);
  it.type('(');
  details.resolve([{ from: 0, to: 0, insert: 'import;\n' }]);
  await settle();
  assert.deepEqual([it.text(), it.cursor()], ['import;\na.map(', 14]);
});

test('LS3: the completion remains when the details fail', async () => {
  const it = editor('pri', 3);
  applyCompletion(it.view, it.document, { start: 0, end: 3, insert: 'println', wait: true }, () => Promise.reject(new Error('late')));
  await settle();
  assert.equal(it.text(), 'println');
});

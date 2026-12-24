import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { registerHooks } from 'node:module';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith('.') && !/\.[a-z]+$/i.test(specifier) && existsSync(fileURLToPath(new URL(`${specifier}.ts`, context.parentURL)))) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const { LanguageServerHub, TextPositions, hoverText, serverLanguage } = await import('../src/services/languageServer.ts');
const { checkedSettings } = await import('../src/services/settings.ts');

const root = '/work/app';
const ready = features => ({ state: 'ready', program: '/bin/server', message: null, features, triggers: [] });

/** 開いているファイルの代わり。`edit` で未保存の変更、`save` で保存を表す */
function openFile(path, content, options = {}) {
  let snapshot = { content, dirty: false, loaded: true, readOnly: false, ...options };
  const listeners = new Set();
  const update = patch => { snapshot = { ...snapshot, ...patch }; for (const listener of [...listeners]) listener(); };
  return {
    path, external: options.external ?? false, isUntitled: false, listeners,
    getSnapshot: () => snapshot,
    subscribe: listener => { listeners.add(listener); return () => listeners.delete(listener); },
    edit: next => update({ content: next, dirty: true }),
    save: () => update({ dirty: false }),
  };
}

/** バックエンドの代わり。`answers` は要求の種類ごとの応答 */
function backend(answers = {}) {
  const calls = [];
  globalThis.window = { __TAURI__: { core: { invoke: async (command, args) => {
    calls.push([command, args]);
    if (command === 'lsp_request') return answers[args.query];
    if (command === 'fs_read_file') return { content: answers.disk, readOnly: Boolean(answers.truncated), truncated: Boolean(answers.truncated) };
    return undefined;
  } } } };
  return calls;
}

test('LS2: positions count UTF-16 units, so Japanese and emoji stay aligned', () => {
  const text = 'ab\nlet 日本 = "😀"; x\n';
  const positions = new TextPositions(text);
  for (const at of [0, 2, 3, text.indexOf('本'), text.indexOf('; x'), text.length]) {
    assert.equal(positions.offset(positions.position(at)), at);
  }
  assert.deepEqual(positions.position(text.indexOf(';')), { line: 1, character: 13 });
  // 行の終わりと、ファイルの終わりを越えない
  assert.equal(positions.offset({ line: 0, character: 99 }), 2);
  assert.equal(positions.offset({ line: 99, character: 0 }), text.length);
});

test('LS2: only opened Rust and Python files inside the folder reach the server', () => {
  const calls = backend();
  const hub = new LanguageServerHub(root);
  const file = openFile(`${root}/a.rs`, 'x');
  hub.setDocuments([file, openFile(`${root}/a.ts`, 'x'), openFile('/other/b.rs', 'x', { external: true }),
    openFile(`${root}/big.rs`, 'x', { readOnly: true })]);
  hub.setDocuments([file]);
  assert.deepEqual(calls, [['lsp_sync', { path: `${root}/a.rs`, content: 'x' }]]);
  hub.setDocuments([]);
  assert.deepEqual(calls.at(-1), ['lsp_close', { path: `${root}/a.rs` }]);
  assert.equal(file.listeners.size, 0);
  assert.equal(serverLanguage('a.pyi'), 'python');
  assert.equal(serverLanguage('a.rst'), undefined);
});

test('LS2: unsaved edits are sent before a request and before a save', async () => {
  const calls = backend({ hover: null });
  const hub = new LanguageServerHub(root);
  const file = openFile(`${root}/a.py`, 'a');
  hub.setDocuments([file]);
  const service = hub.forFile(file.path);
  service.setStatus(ready(['hover']));
  file.edit('ab');
  assert.equal(await service.request(file, 'ab', 'hover', 1), null);
  assert.deepEqual(calls.slice(1).map(([command]) => command), ['lsp_sync', 'lsp_request']);
  assert.deepEqual(calls[2][1], { path: file.path, query: 'hover', params: { position: { line: 0, character: 1 } } });
  file.edit('abc');
  file.save();
  assert.deepEqual(calls.slice(3).map(([command]) => command), ['lsp_sync', 'lsp_save']);
  file.edit('abcd');
  await new Promise(resolve => setTimeout(resolve, 200));
  assert.deepEqual(calls.at(-1), ['lsp_sync', { path: file.path, content: 'abcd' }]);
});

test('LS3: diagnostics follow the server and disappear when it stops', () => {
  backend();
  const hub = new LanguageServerHub(root);
  const service = hub.forFile('a.rs');
  assert.equal(service.supports('hover'), false);
  service.setStatus(ready(['hover']));
  assert.equal(service.supports('hover'), true);
  assert.equal(service.supports('format'), false);
  let notified = 0;
  hub.subscribe(() => { notified += 1; });
  const range = { start: { line: 1, character: 0 }, end: { line: 1, character: 2 } };
  service.setDiagnostics(`${root}/src/a.rs`, [{ range, severity: 1, message: 'bad' }, { range, severity: 2, message: 'hint' }]);
  assert.equal(notified, 1);
  assert.deepEqual(service.diagnosticsFor(`${root}/src/a.rs`, 'x\nyy')[0], { from: 2, to: 4, severity: 'error', message: 'bad' });
  assert.deepEqual(hub.problems()[1], { relativePath: 'src/a.rs', line: 2, column: 1, severity: 'warning', message: 'hint', language: 'Rust' });
  service.setStatus({ ...ready([]), state: 'failed' });
  assert.deepEqual(hub.problems(), []);
});

test('LS3: hints are not shown as warnings, and information stays out of Problems', () => {
  backend();
  const hub = new LanguageServerHub(root);
  const service = hub.forFile('a.rs');
  service.setStatus(ready([]));
  const range = { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } };
  service.setDiagnostics(`${root}/a.rs`, [undefined, 1, 2, 3, 4].map(severity => ({ range, severity, message: `s${severity}` })));
  assert.deepEqual(service.diagnosticsFor(`${root}/a.rs`, 'x').map(({ severity }) => severity), ['error', 'error', 'warning', 'info']);
  assert.deepEqual(hub.problems().map(({ message }) => message), ['sundefined', 's1', 's2']);
});

test('LS3: hover text separates code from prose', () => {
  assert.deepEqual(hoverText({ kind: 'markdown', value: '```rust\nfn a()\n```\n\n---\n\nDoes a.' }), { text: 'fn a()', documentation: 'Does a.' });
  assert.deepEqual(hoverText('plain'), { text: 'plain', documentation: '' });
  assert.deepEqual(hoverText([{ language: 'python', value: 'x: int' }, 'About x']), { text: 'x: int', documentation: 'About x' });
});

test('LS3: completion keeps server edits and resolves imports; definitions outside the folder are marked', async () => {
  const start = { line: 0, character: 0 };
  backend({
    completion: { items: [
      { label: 'b', sortText: '2' },
      { label: 'Map', kind: 7, sortText: '1', labelDetails: { detail: '(use std::Map)' }, textEdit: { range: { start, end: { line: 0, character: 2 } }, newText: 'Map' } },
    ] },
    resolve: { additionalTextEdits: [{ range: { start, end: start }, newText: 'use std::Map;\n' }] },
    definition: [{ path: `${root}/src/b.rs`, start: { line: 4, character: 2 } }, { path: '/rust/core.rs', start }],
  });
  const hub = new LanguageServerHub(root);
  const file = openFile(`${root}/a.rs`, 'Ma');
  hub.setDocuments([file]);
  const service = hub.forFile(file.path);
  service.setStatus(ready(['completion', 'definition']));
  const entries = await service.request(file, 'Ma', 'completion', 2);
  assert.deepEqual(entries.map(entry => entry.name), ['Map', 'b']);
  assert.deepEqual([entries[0].from, entries[0].insert, entries[0].kind], [0, 'Map', 'class']);
  const details = await service.request(file, 'Ma', 'completionDetails', { position: 2, name: 'Map', source: entries[0].source });
  assert.deepEqual(details.edits, [{ from: 0, to: 0, insert: 'use std::Map;\n' }]);
  assert.deepEqual(await service.request(file, 'Ma', 'definition', 0), [
    { relativePath: 'src/b.rs', line: 5, column: 3, external: false },
    { relativePath: '/rust/core.rs', line: 1, column: 1, external: true },
  ]);
  assert.equal(service.absolutePath('/rust/core.rs'), '/rust/core.rs');
  assert.equal(service.completesAfter('a::'), true);
  await assert.rejects(service.request(file, 'Ma', 'format', undefined), /does not support/);
});

test('LS3: a completion in the middle of a word replaces the whole word the server names', async () => {
  const at = character => ({ line: 0, character });
  backend({ completion: [
    { label: 'foo_baz', textEdit: { range: { start: at(0), end: at(6) }, newText: 'foo_baz' } },
    { label: 'foo_qux', textEdit: { insert: { start: at(0), end: at(3) }, replace: { start: at(0), end: at(6) }, newText: 'foo_qux' } },
  ] });
  const hub = new LanguageServerHub(root);
  const file = openFile(`${root}/a.rs`, 'foobar');
  hub.setDocuments([file]);
  const service = hub.forFile(file.path);
  service.setStatus(ready(['completion']));
  const entries = await service.request(file, 'foobar', 'completion', 3);
  assert.deepEqual(entries.map(({ from, to }) => [from, to]), [[0, 6], [0, 6]]);
});

test('LS5: a rename is refused when a target changes while the server is working', async () => {
  const range = { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } };
  const answers = {};
  const calls = backend(answers);
  const hub = new LanguageServerHub(root);
  const [file, other] = [openFile(`${root}/a.rs`, 'x'), openFile(`${root}/b.rs`, 'x')];
  hub.setDocuments([file, other]);
  const service = hub.forFile(file.path);
  service.setStatus(ready(['rename']));
  const files = [{ path: other.path, edits: [{ range, newText: 'Z' }] }];
  // まだ送っていない編集は、要求の前に送る
  other.edit('xy');
  answers.rename = files;
  const plan = await service.request(file, 'x', 'rename', { position: 0, name: 'Z' });
  assert.equal(plan.files[0].expected, 'xy');
  const order = calls.map(([command, args]) => command + (args.content ?? ''));
  assert.ok(order.indexOf('lsp_syncxy') < order.indexOf('lsp_request'));

  Object.defineProperty(answers, 'rename', { get() { other.edit('new line\nxy'); return files; } });
  await assert.rejects(service.request(file, 'x', 'rename', { position: 0, name: 'Z' }), /changed/);
});

test('LS5: a rename is refused when a target is too large to edit', async () => {
  const range = { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } };
  backend({ disk: 'x', truncated: true, rename: [{ path: `${root}/bindings.rs`, edits: [{ range, newText: 'Z' }] }] });
  const hub = new LanguageServerHub(root);
  const file = openFile(`${root}/a.rs`, 'x');
  hub.setDocuments([file]);
  const service = hub.forFile(file.path);
  service.setStatus(ready(['rename']));
  await assert.rejects(service.request(file, 'x', 'rename', { position: 0, name: 'Z' }), /bindings\.rs.*1 MiB/);
});

test('LS5: changes on disk to files of the language invalidate a rename plan', () => {
  const hub = new LanguageServerHub(root);
  const { rust, python } = hub.services;
  const before = [rust.getRevision(), python.getRevision()];
  hub.filesChanged([`${root}/b.rs`, `${root}/notes.txt`]);
  assert.deepEqual([rust.getRevision(), python.getRevision()], [before[0] + 1, before[1]]);
  // ビルドの生成物では無効にしない
  hub.filesChanged([`${root}/target/debug`, `${root}/target/out/gen.rs`]);
  assert.equal(rust.getRevision(), before[0] + 1);
  // フォルダーの移動と、まとめて通知された場合
  hub.filesChanged([`${root}/src/net`]);
  assert.deepEqual([rust.getRevision(), python.getRevision()], [before[0] + 2, before[1] + 1]);
});

test('LS5: a rename plan uses unsaved content and refuses files outside the folder', async () => {
  const range = { start: { line: 1, character: 0 }, end: { line: 1, character: 1 } };
  const answers = { disk: '\uFEFFa\r\nb\r\n', rename: [
    { path: `${root}/a.rs`, edits: [{ range, newText: 'Z' }] }, { path: `${root}/b.rs`, edits: [{ range, newText: 'Z' }] },
  ] };
  backend(answers);
  const hub = new LanguageServerHub(root);
  const file = openFile(`${root}/a.rs`, '日\nx');
  hub.setDocuments([file]);
  const service = hub.forFile(file.path);
  service.setStatus(ready(['rename']));
  const plan = await service.request(file, '日\nx', 'rename', { position: 2, name: 'Z' });
  assert.deepEqual(plan.files, [
    { relativePath: 'a.rs', expected: '日\nx', edits: [{ from: 2, to: 3, insert: 'Z' }] },
    { relativePath: 'b.rs', expected: 'a\nb\n', edits: [{ from: 2, to: 3, insert: 'Z' }] },
  ]);
  answers.rename = [{ path: '/rust/core.rs', edits: [] }];
  await assert.rejects(service.request(file, '日\nx', 'rename', { position: 2, name: 'Z' }), /outside/);
});

test('LS2: language server settings are optional and need an absolute path', () => {
  const base = { fontSize: 14, scrollback: 1000 };
  assert.deepEqual(checkedSettings(base).languageServers, { rust: { enabled: true, path: '' }, python: { enabled: true, path: '' } });
  const custom = { rust: { enabled: false, path: '/opt/rust-analyzer' } };
  assert.deepEqual(checkedSettings({ ...base, languageServers: custom }).languageServers.rust, custom.rust);
  for (const rust of [{ path: 'rust-analyzer' }, { enabled: 'yes' }]) {
    assert.throws(() => checkedSettings({ ...base, languageServers: { rust } }), /languageServers\.rust/);
  }
});

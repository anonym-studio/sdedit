import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { registerHooks } from 'node:module';
import test from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { ChangeSet, Text } from '@codemirror/state';

// src/ 配下の拡張子なし相対 TypeScript インポートを Node テスト環境で解決する
registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith('./') || specifier.startsWith('../')) && !/\.[a-z]+$/i.test(specifier) && context.parentURL) {
      const candidate = new URL(`${specifier}.ts`, context.parentURL);
      if (existsSync(fileURLToPath(candidate))) {
        return nextResolve(pathToFileURL(fileURLToPath(candidate)).href, context);
      }
    }
    return nextResolve(specifier, context);
  },
});

const { computeTextChanges } = await import('../src/services/textDiff.ts');
const { EditorDocument, formatContentOnSave } = await import('../src/services/editorDocument.ts');

function withMockInvoke(handler) {
  const previous = globalThis.window;
  globalThis.window = {
    __TAURI__: {
      core: {
        invoke: handler,
      },
    },
  };
  return () => {
    globalThis.window = previous;
  };
}

test('computeTextChanges preserves cursor in untouched middle line across disjoint edits (N6)', () => {
  const before = 'first\nkeep middle line\nlast\n';
  const after = 'FIRST UPDATED\nkeep middle line\nLAST UPDATED\n';
  const specs = computeTextChanges(before, after);
  assert.ok(specs.length >= 2, `expected multiple hunks, got ${specs.length}`);

  const doc = Text.of(before.split('\n'));
  const changes = ChangeSet.of(specs, before.length);
  assert.equal(changes.apply(doc).toString(), after);

  // 'keep middle line' の途中（'middle' の先頭付近）のカーソル位置が維持されること
  const cursorBefore = before.indexOf('middle');
  const cursorAfter = changes.mapPos(cursorBefore);
  assert.equal(cursorAfter, after.indexOf('middle'));
});

test('EditorDocument external reload keeps middle cursor position when first and last lines change (N6)', async () => {
  const before = 'alpha\nunchanged\nomega\n';
  const after = 'ALPHA!\nunchanged\nOMEGA!\n';
  let disk = { content: before, revision: 'rev-1' };
  const restore = withMockInvoke(async command => {
    if (command === 'fs_read_file') return disk;
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const document = new EditorDocument('/workspace/sample.txt');
    await document.ready;
    const emitted = [];
    document.subscribeView(changes => emitted.push(changes));

    disk = { content: after, revision: 'rev-2' };
    await document.refresh();

    assert.equal(document.getSnapshot().content, after);
    assert.equal(emitted.length, 1);
    const cursorBefore = before.indexOf('unchanged') + 3;
    assert.equal(emitted[0].mapPos(cursorBefore), after.indexOf('unchanged') + 3);
  } finally {
    restore();
  }
});

test('EditorDocument clears conflict error after replace and formats save-copy conflict (N5)', async () => {
  let disk = { content: 'initial\n', revision: 'rev-1' };
  let copyResult = 'conflict';
  const restore = withMockInvoke(async (command, args) => {
    if (command === 'fs_read_file') return disk;
    if (command === 'pick_document_copy') return '/workspace/existing.txt';
    if (command === 'confirm_document_replace') return true;
    if (command === 'fs_write_file') {
      if (args.path === '/workspace/existing.txt' && copyResult === 'conflict') {
        throw { code: 'conflict' };
      }
      if (args.path === '/workspace/existing.txt') {
        return { revision: 'copy-rev' };
      }
      disk = { content: args.content, revision: 'rev-3' };
      return { revision: 'rev-3' };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const document = new EditorDocument('/workspace/sample.txt');
    await document.ready;
    document.edit(ChangeSet.of({ from: 0, to: 7, insert: 'edited' }, 8), 'edited\n', undefined);

    // 外部変更による競合を発生させる
    disk = { content: 'external\n', revision: 'rev-2' };
    await document.refresh();
    assert.equal(document.getSnapshot().diskChanged, true);
    assert.ok(document.getSnapshot().error);

    // 別名保存で既存ファイルと衝突したときは専用メッセージになる
    const copyFailed = await document.resolveConflict(true);
    assert.equal(copyFailed, false);
    assert.equal(document.getSnapshot().error, 'That destination file already exists. Choose a new file name.');

    // 上書き解決が成功したらエラーと競合フラグが消える
    const replaced = await document.resolveConflict(false);
    assert.equal(replaced, true);
    assert.equal(document.getSnapshot().error, undefined);
    assert.equal(document.getSnapshot().diskChanged, false);
    assert.equal(document.getSnapshot().dirty, false);
  } finally {
    restore();
  }
});

test('EditorDocument marks diskMissing when an untouched file is deleted externally (N5)', async () => {
  let exists = true;
  const restore = withMockInvoke(async command => {
    if (command === 'fs_read_file') {
      if (!exists) throw { code: 'not_found' };
      return { content: 'hello\n', revision: 'rev-1' };
    }
    if (command === 'confirm_document_replace') return true;
    if (command === 'fs_write_file') {
      exists = true;
      return { revision: 'rev-2' };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const document = new EditorDocument('/workspace/sample.txt');
    await document.ready;
    exists = false;
    await document.refresh();

    assert.equal(document.getSnapshot().dirty, false);
    assert.equal(document.getSnapshot().diskChanged, true);
    assert.equal(document.getSnapshot().diskMissing, true);

    // 未編集状態でも再作成できること
    const recreated = await document.resolveConflict(false);
    assert.equal(recreated, true);
    assert.equal(document.getSnapshot().diskChanged, false);
    assert.equal(document.getSnapshot().diskMissing, false);
    assert.equal(document.getSnapshot().error, undefined);
  } finally {
    restore();
  }
});

test('EditorDocument.rename follows the new path while preserving unsaved edits (N14)', async () => {
  const savedPaths = [];
  const restore = withMockInvoke(async (command, args) => {
    if (command === 'fs_read_file') return { content: 'hello\n', revision: 'rev-1' };
    if (command === 'fs_write_file') {
      savedPaths.push(args.path);
      return { revision: 'rev-2' };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const document = new EditorDocument('/workspace/old.ts');
    await document.ready;
    document.edit(ChangeSet.of({ from: 0, to: 5, insert: 'updated' }, 6), 'updated\n', undefined);
    document.rename('/workspace/new.ts');
    assert.equal(document.path, '/workspace/new.ts');
    assert.equal(document.getSnapshot().dirty, true);

    const saved = await document.save();
    assert.equal(saved, true);
    assert.deepEqual(savedPaths, ['/workspace/new.ts']);
  } finally {
    restore();
  }
});

test('formatContentOnSave trims trailing whitespace and appends a final newline when enabled (ED-05)', () => {
  assert.equal(
    formatContentOnSave('line1   \nline2\t ', { trimTrailingWhitespace: true, insertFinalNewline: true }),
    'line1\nline2\n',
  );
  assert.equal(
    formatContentOnSave('', { trimTrailingWhitespace: true, insertFinalNewline: true }),
    '',
  );
  assert.equal(
    formatContentOnSave('keep   ', { trimTrailingWhitespace: false, insertFinalNewline: false }),
    'keep   ',
  );
});

test('EditorDocument keeps .editorconfig endOfLine after external reload (R3-9)', async () => {
  let disk = { content: 'a\nb\n', revision: 'rev-1' };
  let written = '';
  const restore = withMockInvoke(async (command, args) => {
    if (command === 'fs_read_file') return disk;
    if (command === 'fs_write_file') {
      written = args.content;
      disk = { content: args.content, revision: 'rev-3' };
      return { revision: 'rev-3' };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const document = new EditorDocument('/workspace/sample.txt');
    await document.ready;
    document.setEditorConfig({ endOfLine: 'crlf' });
    assert.equal(document.lineEnding, 'CRLF');

    // 外部変更が LF で届いても .editorconfig の CRLF 指定を維持する
    disk = { content: 'a\nb\nc\n', revision: 'rev-2' };
    await document.refresh();
    assert.equal(document.lineEnding, 'CRLF');

    document.edit(ChangeSet.of({ from: 0, to: 1, insert: 'A' }, 6), 'A\nb\nc\n', undefined);
    await document.save();
    assert.equal(written, 'A\r\nb\r\nc\r\n');
  } finally {
    restore();
  }
});

test('EditorDocument supports untitled buffers promoted to disk files on save (ED-13)', async () => {
  let savedArgs;
  const restore = withMockInvoke(async (command, args) => {
    if (command === 'pick_document_copy') return '/workspace/notes.txt';
    if (command === 'fs_write_file') {
      savedArgs = args;
      return { revision: 'rev-new' };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const document = new EditorDocument('/workspace/Untitled-1.txt', true);
    await document.ready;
    assert.equal(document.isUntitled, true);
    assert.equal(document.getSnapshot().loaded, true);
    assert.equal(document.getSnapshot().dirty, true);

    document.edit(ChangeSet.of({ from: 0, to: 0, insert: 'hello' }, 0), 'hello', undefined);
    const saved = await document.save();
    assert.equal(saved, true);
    assert.equal(document.isUntitled, false);
    assert.equal(document.path, '/workspace/notes.txt');
    assert.equal(document.getSnapshot().dirty, false);
    assert.equal(savedArgs.path, '/workspace/notes.txt');
    assert.equal(savedArgs.content, 'hello');
    assert.equal(savedArgs.expectedRevision, null);
  } finally {
    restore();
  }
});

test('EditorDocument manual lineEnding change overrides .editorconfig and saves with chosen ending (E2)', async () => {
  let written = '';
  const restore = withMockInvoke(async (command, args) => {
    if (command === 'fs_read_file') return { content: 'line1\nline2\n', revision: 'rev-1' };
    if (command === 'fs_write_file') {
      written = args.content;
      return { revision: 'rev-2' };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const document = new EditorDocument('/workspace/sample.txt');
    await document.ready;
    document.setEditorConfig({ endOfLine: 'lf' });
    assert.equal(document.lineEnding, 'LF');

    document.setLineEnding('CRLF');
    assert.equal(document.lineEnding, 'CRLF');
    assert.equal(document.getSnapshot().dirty, true);

    // .editorconfig が再適用されてもユーザー手動変更が優先される
    document.setEditorConfig({ endOfLine: 'lf' });
    assert.equal(document.lineEnding, 'CRLF');

    await document.save();
    assert.equal(written, 'line1\r\nline2\r\n');
  } finally {
    restore();
  }
});

test('a file named on the command line that does not exist is created only by saving it (CL5)', async () => {
  const writes = [];
  let disk;
  const restore = withMockInvoke(async (command, args) => {
    if (command === 'fs_read_file') {
      if (!disk) throw { code: 'not_found' };
      return disk;
    }
    if (command === 'fs_write_file') {
      writes.push(args.expectedRevision);
      disk = { content: args.content, revision: `rev-${writes.length}` };
      return { revision: disk.revision };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const document = new EditorDocument('/workspace/new.txt', false, { create: true });
    await document.ready;
    assert.equal(document.getSnapshot().loaded, true);
    assert.equal(document.getSnapshot().dirty, false);
    assert.equal(await document.confirmClose(), true);
    await document.refresh();
    assert.equal(document.getSnapshot().diskMissing, undefined);
    assert.deepEqual(writes, []);

    assert.equal(await document.save(), true);
    assert.equal(document.isNew, false);
    document.edit(ChangeSet.of({ from: 0, insert: 'x' }, document.getSnapshot().content.length), 'x' + document.getSnapshot().content, undefined);
    assert.equal(await document.save(), true);
    assert.deepEqual(writes, [null, 'rev-1']);
  } finally {
    restore();
  }
});

/** 読み込みの応答を、テストが指示するまで返さないディスク。内容は要求した時点のもの。 */
function slowDisk(initial) {
  const disk = { content: initial, revision: 'rev-0' };
  const waiting = [];
  let writes = 0;
  const restore = withMockInvoke(async command => {
    if (command !== 'fs_read_file') throw new Error(`unexpected command: ${command}`);
    const file = { ...disk };
    await new Promise(resolve => waiting.push(resolve));
    return file;
  });
  return {
    restore,
    write(content) {
      disk.content = content;
      disk.revision = `rev-${++writes}`;
    },
    async answer() {
      waiting.shift()?.();
      await new Promise(resolve => setImmediate(resolve));
    },
    get pending() { return waiting.length; },
  };
}

test('a change that arrives while the file is still loading is not lost (FR1)', async () => {
  const disk = slowDisk('before\n');
  try {
    const document = new EditorDocument('/workspace/loading.txt');
    disk.write('after\n');
    const refreshed = document.refresh();
    while (disk.pending) await disk.answer();
    await refreshed;
    assert.equal(document.getSnapshot().content, 'after\n');
  } finally {
    disk.restore();
  }
});

test('changes that keep arriving faster than reads still reach the editor (FR1)', async () => {
  const disk = slowDisk('line 0\n');
  try {
    const document = new EditorDocument('/workspace/busy.txt');
    await disk.answer();
    await document.ready;
    const seen = [];
    // 読み込みが終わる前に、次の書き込みと通知が届き続ける。
    for (let step = 1; step <= 5; step += 1) {
      disk.write(`line ${step}\n`);
      void document.refresh();
      disk.write(`line ${step}.5\n`);
      void document.refresh();
      await disk.answer();
      seen.push(document.getSnapshot().content);
    }
    assert.ok(seen.some(content => content !== 'line 0\n'), `never updated while writing: ${JSON.stringify(seen)}`);
    while (disk.pending) await disk.answer();
    assert.equal(document.getSnapshot().content, 'line 5.5\n');
  } finally {
    disk.restore();
  }
});

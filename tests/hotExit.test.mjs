import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import test from 'node:test';
import { ChangeSet } from '@codemirror/state';

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith('./') && !/\.[a-z]+$/i.test(specifier)) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const storage = new Map();
globalThis.localStorage = {
  getItem: key => (storage.has(key) ? storage.get(key) : null),
  setItem: (key, value) => { storage.set(key, String(value)); },
  removeItem: key => { storage.delete(key); },
  clear: () => { storage.clear(); },
};

const { clearHotExitDraft, readHotExitDraft, saveHotExitDraft } = await import('../src/services/hotExit.ts');
const { EditorDocument } = await import('../src/services/editorDocument.ts');

function withMockInvoke(handler) {
  const previous = globalThis.window;
  globalThis.window = { __TAURI__: { core: { invoke: handler } } };
  return () => {
    if (previous === undefined) delete globalThis.window;
    else globalThis.window = previous;
  };
}

test('EditorDocument persists and restores unsaved drafts across reopen and flags disk conflicts (ED-06)', async () => {
  storage.clear();
  let disk = { content: 'original\n', revision: 'rev-1' };
  const restore = withMockInvoke(async (command, args) => {
    if (command === 'fs_read_file') return disk;
    if (command === 'fs_write_file') {
      disk = { content: args.content, revision: 'rev-2' };
      return { revision: 'rev-2' };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const first = new EditorDocument('/ws/draft.ts');
    await first.ready;
    first.edit(ChangeSet.of({ from: 0, to: 8, insert: 'unsaved' }, 9), 'unsaved\n', undefined);
    assert.equal(readHotExitDraft('/ws/draft.ts')?.content, 'unsaved\n');

    // 同じリビジョンのまま開き直すと未保存内容が復元される
    const restored = new EditorDocument('/ws/draft.ts');
    await restored.ready;
    assert.equal(restored.getSnapshot().content, 'unsaved\n');
    assert.equal(restored.getSnapshot().dirty, true);
    assert.equal(restored.getSnapshot().diskChanged, false);

    // ディスクが外部で変わっていれば復元しつつ競合として示す
    disk = { content: 'external\n', revision: 'rev-99' };
    const conflicted = new EditorDocument('/ws/draft.ts');
    await conflicted.ready;
    assert.equal(conflicted.getSnapshot().content, 'unsaved\n');
    assert.equal(conflicted.getSnapshot().dirty, true);
    assert.equal(conflicted.getSnapshot().diskChanged, true);

    // 保存すると退避データは削除される
    disk = { content: 'original\n', revision: 'rev-1' };
    await restored.save();
    assert.equal(readHotExitDraft('/ws/draft.ts'), undefined);
  } finally {
    restore();
    storage.clear();
  }
});

test('hotExit skips oversized drafts and clears on explicit discard (ED-06)', () => {
  storage.clear();
  saveHotExitDraft('/ws/huge.txt', 'a'.repeat(600 * 1024), 'rev-1');
  assert.equal(readHotExitDraft('/ws/huge.txt'), undefined);

  saveHotExitDraft('/ws/small.txt', 'hello', 'rev-1');
  assert.equal(readHotExitDraft('/ws/small.txt')?.content, 'hello');
  clearHotExitDraft('/ws/small.txt');
  assert.equal(readHotExitDraft('/ws/small.txt'), undefined);
});

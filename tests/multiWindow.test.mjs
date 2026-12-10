import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import test from 'node:test';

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
  key: index => [...storage.keys()][index] ?? null,
  get length() { return storage.size; },
};

const hotExit = await import('../src/services/hotExit.ts');
const settings = await import('../src/services/settings.ts');

test('MW2: each draft has its own key, so windows do not overwrite each other', () => {
  storage.clear();
  hotExit.saveHotExitDraft('/a/one.txt', 'one', 'r');
  hotExit.saveHotExitDraft('/b/two.txt', 'two', 'r');
  assert.deepEqual([...storage.keys()].sort(), ['sdedit.hotExit.v2:/a/one.txt', 'sdedit.hotExit.v2:/b/two.txt']);
});

test('MW2: drafts saved by v0.1.4 are carried over', () => {
  storage.clear();
  storage.set('sdedit.hotExit.v1', JSON.stringify({ '/a/old.txt': { content: 'kept', baseRevision: 'r', updatedAt: 1 } }));
  assert.equal(hotExit.readHotExitDraft('/a/old.txt')?.content, 'kept');
  assert.equal(storage.has('sdedit.hotExit.v1'), false);
  hotExit.renameHotExitDraft('/a/old.txt', '/a/new.txt');
  assert.equal(hotExit.readHotExitDraft('/a/new.txt')?.content, 'kept');
  assert.equal(hotExit.readHotExitDraft('/a/old.txt'), undefined);
});

test('MW2: the oldest draft is removed beyond the limit, never the one just saved', () => {
  storage.clear();
  for (let index = 0; index < hotExit.MAX_HOT_EXIT_DRAFTS; index += 1) {
    storage.set(`sdedit.hotExit.v2:/a/${index}`, JSON.stringify({ content: 'x', baseRevision: 'r', updatedAt: index + 1 }));
  }
  assert.equal(hotExit.saveHotExitDraft('/a/latest', 'y', 'r'), 'evicted');
  assert.equal(hotExit.readHotExitDraft('/a/0'), undefined);
  assert.equal(hotExit.readHotExitDraft('/a/latest')?.content, 'y');
  assert.equal(storage.size, hotExit.MAX_HOT_EXIT_DRAFTS);
});

test('MW2: settings saved in another window are applied without writing them back', () => {
  storage.clear();
  let notified = 0;
  const stop = settings.subscribeSettings(() => { notified += 1; });
  const next = { ...settings.getSettings(), fontSize: 19 };
  settings.applyStoredSettings(JSON.stringify(next));
  assert.equal(settings.getSettings().fontSize, 19);
  assert.equal(notified, 1);
  assert.equal(storage.size, 0);
  settings.applyStoredSettings('not json');
  assert.equal(settings.getSettings().fontSize, 19);
  stop();
});

test('SE1: reopening the previous windows is on unless the setting turns it off', () => {
  const base = { fontSize: 14, scrollback: 1000 };
  assert.equal(settings.checkedSettings(base).restoreWindows, true);
  assert.equal(settings.checkedSettings({ ...base, restoreWindows: false }).restoreWindows, false);
  assert.throws(() => settings.checkedSettings({ ...base, restoreWindows: 1 }), /restoreWindows/);
});

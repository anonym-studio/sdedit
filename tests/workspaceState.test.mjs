import assert from 'node:assert/strict';
import test from 'node:test';
import { readWorkspaceState, writeWorkspaceState } from '../src/services/workspaceState.ts';

const storage = new Map();
globalThis.localStorage = {
  getItem: key => (storage.has(key) ? storage.get(key) : null),
  setItem: (key, value) => { storage.set(key, String(value)); },
  removeItem: key => { storage.delete(key); },
  clear: () => { storage.clear(); },
};

test('writeWorkspaceState records isUntitled for untitled editor tabs and keeps legacy tabs compatible (B1)', () => {
  storage.clear();
  const fakeApi = {
    panels: [
      {
        id: '1',
        title: '● Untitled-1.txt',
        view: { contentComponent: 'editor' },
        params: { path: '/ws/Untitled-1.txt', name: 'Untitled-1.txt', file: { isUntitled: true } },
        api: { getParameters: () => ({ pinned: false }) },
      },
      {
        id: '2',
        title: 'main.ts',
        view: { contentComponent: 'editor' },
        params: { path: '/ws/main.ts', name: 'main.ts', file: { isUntitled: false } },
        api: { getParameters: () => ({ pinned: true }) },
      },
    ],
    toJSON() {
      return {
        grid: {},
        panels: {
          '1': { id: '1', contentComponent: 'editor' },
          '2': { id: '2', contentComponent: 'editor' },
        },
      };
    },
  };

  writeWorkspaceState(fakeApi, '/ws', true, 240);
  const saved = readWorkspaceState('/ws');
  assert.ok(saved);
  assert.equal(saved.tabs.length, 2);
  assert.equal(saved.tabs[0].isUntitled, true);
  assert.equal(saved.tabs[1].isUntitled, undefined);
});

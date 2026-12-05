import assert from 'node:assert/strict';
import test from 'node:test';
import {
  readWorkspaceState,
  readWorkspaceWorksets,
  writeWorkspaceState,
  writeWorkspaceWorksets,
  withoutPanels,
} from '../src/services/workspaceState.ts';
import {
  adjacentWorksetId,
  nextActiveWorksetAfterRemove,
  nextWorksetName,
  normalizeWorksetName,
  reorderWorksets,
} from '../src/services/worksetModel.ts';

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

test('readWorkspaceWorksets migrates v1 layout into a single workset without deleting v1 (TG1)', () => {
  storage.clear();
  const fakeApi = {
    panels: [
      {
        id: '1',
        title: 'main.ts',
        view: { contentComponent: 'editor' },
        params: { path: '/ws/main.ts', name: 'main.ts', file: { isUntitled: false } },
        api: { getParameters: () => ({ pinned: false }) },
      },
    ],
    toJSON() {
      return {
        grid: {},
        panels: { '1': { id: '1', contentComponent: 'editor' } },
      };
    },
  };

  writeWorkspaceState(fakeApi, '/ws', false, 260);
  const migrated = readWorkspaceWorksets('/ws', 'グループ');
  assert.ok(migrated);
  assert.equal(migrated.version, 2);
  assert.equal(migrated.sidebarVisible, false);
  assert.equal(migrated.sidebarWidth, 260);
  assert.equal(migrated.worksets.length, 1);
  assert.equal(migrated.worksets[0].name, 'グループ 1');
  assert.equal(migrated.worksets[0].tabs.length, 1);
  // v1 データは残る
  assert.ok(readWorkspaceState('/ws'));
});

test('writeWorkspaceWorksets persists multiple worksets and isolates corrupted groups on read (TG1)', () => {
  storage.clear();
  const apiA = {
    panels: [
      {
        id: '1',
        title: 'a.ts',
        view: { contentComponent: 'editor' },
        params: { path: '/ws/a.ts', name: 'a.ts', file: { isUntitled: false } },
        api: { getParameters: () => ({ pinned: true }) },
      },
    ],
    toJSON() {
      return { grid: {}, panels: { '1': { id: '1', contentComponent: 'editor' } } };
    },
  };
  const apiB = {
    panels: [
      {
        id: '2',
        title: 'Terminal',
        view: { contentComponent: 'terminal' },
        params: { cwd: '/ws', customTitle: 'Agent' },
        api: { getParameters: () => ({ pinned: false, cwd: '/ws', customTitle: 'Agent', terminalColor: 'blue' }) },
      },
    ],
    toJSON() {
      return { grid: {}, panels: { '2': { id: '2', contentComponent: 'terminal' } } };
    },
  };

  writeWorkspaceWorksets({
    root: '/ws',
    sidebarVisible: true,
    sidebarWidth: 240,
    activeWorksetId: 'ws-2',
    worksets: [
      { id: 'ws-1', name: 'Implement', api: apiA },
      { id: 'ws-2', name: 'Review', api: apiB },
    ],
  });

  const restored = readWorkspaceWorksets('/ws');
  assert.ok(restored);
  assert.equal(restored.activeWorksetId, 'ws-2');
  assert.deepEqual(restored.worksets.map(w => w.name), ['Implement', 'Review']);
  assert.equal(restored.worksets[1].tabs[0].customTitle, 'Agent');

  // 1 グループだけレイアウトが壊れていても、他のグループは復元される
  const raw = JSON.parse(localStorage.getItem('sdedit.workspace.v2:/ws'));
  raw.worksets[0].dockviewLayout = null;
  localStorage.setItem('sdedit.workspace.v2:/ws', JSON.stringify(raw));

  const recovered = readWorkspaceWorksets('/ws');
  assert.ok(recovered);
  assert.equal(recovered.worksets.length, 2);
  assert.equal(recovered.worksets[0].dockviewLayout, null);
  assert.deepEqual(recovered.worksets[0].tabs, []);
  assert.ok(recovered.worksets[1].dockviewLayout);
  assert.equal(recovered.worksets[1].tabs.length, 1);
});

test('worksetModel helpers normalize names, generate numbers, reorder, and compute next active (TG1)', () => {
  assert.equal(normalizeWorksetName('   ', 'Group 1'), 'Group 1');
  assert.equal(normalizeWorksetName('  Review  ', 'Group 1'), 'Review');
  assert.equal(normalizeWorksetName('a'.repeat(50), 'Group 1').length, 40);

  assert.equal(nextWorksetName(['Group 1'], 'Group'), 'Group 2');
  assert.equal(nextWorksetName(['Group 1', 'Group 2'], 'Group'), 'Group 3');

  const list = [
    { id: 'w1', name: 'One' },
    { id: 'w2', name: 'Two' },
    { id: 'w3', name: 'Three' },
  ];
  assert.deepEqual(reorderWorksets(list, 'w2', 'left').map(w => w.id), ['w2', 'w1', 'w3']);
  assert.deepEqual(reorderWorksets(list, 'w2', 'right').map(w => w.id), ['w1', 'w3', 'w2']);
  assert.deepEqual(reorderWorksets(list, 'w1', 'left').map(w => w.id), ['w1', 'w2', 'w3']);

  assert.equal(nextActiveWorksetAfterRemove(list, 'w2', 'w2'), 'w3');
  assert.equal(nextActiveWorksetAfterRemove(list, 'w3', 'w3'), 'w2');
  assert.equal(nextActiveWorksetAfterRemove(list, 'w1', 'w3'), 'w3');
  assert.equal(nextActiveWorksetAfterRemove([list[0]], 'w1', 'w1'), 'w1');

  assert.equal(adjacentWorksetId(list, 'w1', true), 'w3');
  assert.equal(adjacentWorksetId(list, 'w3', false), 'w1');
});

test('skipped tabs are removed from a saved layout together with empty panes', () => {
  const leaf = (id, views, activeView) => ({ type: 'leaf', size: 1, data: { id, views, activeView } });
  const layout = {
    grid: { root: { type: 'branch', data: [leaf('g1', ['1', '2'], '2'), { type: 'branch', data: [leaf('g2', ['3'], '3')] }] } },
    // Dockview の配置には、タブのパラメーター（関数を含む）が入る
    panels: { 1: { params: { openSource: () => {} } }, 2: {}, 3: {} },
    activeGroup: 'g2',
  };
  const result = withoutPanels(layout, new Set(['2', '3']));
  assert.deepEqual(result.grid.root.data, [leaf('g1', ['1'], '1')]);
  assert.deepEqual(Object.keys(result.panels), ['1']);
  assert.equal(result.activeGroup, undefined);
  assert.deepEqual(Object.keys(layout.panels), ['1', '2', '3']);
  assert.deepEqual(withoutPanels(layout, new Set(['1', '2', '3'])).grid.root.data, []);
});

import type { DockviewApi } from 'dockview-react';

type Layout = ReturnType<DockviewApi['toJSON']>;
export type TerminalColor = 'default' | 'blue' | 'green' | 'amber' | 'rose' | 'purple';

export type SavedTab = {
  id: string;
  kind: string;
  title: string;
  isPinned: boolean;
  filePath?: string;
  isUntitled?: boolean;
  initialCwd?: string;
  customTitle?: string;
  terminalColor?: TerminalColor;
};

type SavedWorkspace = {
  version: 1;
  rootPath: string;
  sidebarVisible: boolean;
  sidebarWidth: number;
  dockviewLayout: Layout;
  tabs: SavedTab[];
};

export type SavedWorkset = {
  id: string;
  name: string;
  dockviewLayout: Layout | null;
  tabs: SavedTab[];
};

export type SavedWorkspaceV2 = {
  version: 2;
  rootPath: string;
  sidebarVisible: boolean;
  sidebarWidth: number;
  activeWorksetId: string;
  worksets: SavedWorkset[];
};

function storageKey(root: string) { return 'sdedit.workspace.v1:' + root; }
function storageKeyV2(root: string) { return 'sdedit.workspace.v2:' + root; }

export function workspacePathContains(root: string, path: string) {
  const windows = /^(?:[A-Za-z]:|\\\\)/.test(root);
  const normalize = (value: string) => windows ? value.replaceAll('\\', '/').toLowerCase() : value;
  const base = normalize(root).replace(/\/$/, '');
  const candidate = normalize(path);
  return (candidate === base || candidate.startsWith(base + '/')) && !candidate.split('/').includes('..');
}

export type OpenFileTarget = { path: string; line: number | null; column: number | null; create?: boolean };
export type OpenRequest = { folder: string | null; files: OpenFileTarget[]; missing: string[] };

type GridNode = { type: string; data: unknown; size?: number };
type GridGroup = { id: string; views: string[]; activeView?: string };

/** 保存しないタブを、保存する配置から取り除く。空になったペインも除く */
export function withoutPanels(layout: Layout, ids: ReadonlySet<string>): Layout {
  if (!ids.size) return layout;
  // タブのパラメーターは関数を含むため structuredClone を使わず、変える箇所だけを作り直す
  const source = layout as unknown as { grid: { root: GridNode }; panels: Record<string, unknown>; activeGroup?: string };
  const groups = new Set<string>();
  const prune = (node: GridNode): GridNode | undefined => {
    if (node.type === 'branch') {
      const children = (node.data as GridNode[]).map(prune).filter((child): child is GridNode => Boolean(child));
      return children.length ? { ...node, data: children } : undefined;
    }
    const group = node.data as GridGroup;
    const views = group.views.filter(id => !ids.has(id));
    if (!views.length) return undefined;
    groups.add(group.id);
    const activeView = group.activeView && views.includes(group.activeView) ? group.activeView : views[0];
    return { ...node, data: { ...group, views, activeView } };
  };
  const next = {
    ...source,
    grid: { ...source.grid, root: prune(source.grid.root) ?? { ...source.grid.root, data: [] } },
    panels: Object.fromEntries(Object.entries(source.panels).filter(([id]) => !ids.has(id))),
  };
  if (next.activeGroup && !groups.has(next.activeGroup)) delete next.activeGroup;
  return next as unknown as Layout;
}

function serializeDockview(api: DockviewApi, root: string): { layout: Layout; tabs: SavedTab[] } {
  // フォルダー外のファイル（CL3）と、まだ保存していない新しいファイル（CL5）は復元しない
  const skipped = new Set(api.panels
    .filter(panel => panel.params?.external === true || panel.params?.file?.isNew === true)
    .map(panel => panel.id));
  const layout = withoutPanels(api.toJSON(), skipped);
  const tabs = api.panels.filter(panel => !skipped.has(panel.id)).map(panel => {
    const kind = panel.view.contentComponent;
    const state = layout.panels[panel.id];
    const tab: SavedTab = {
      id: panel.id, kind, title: panel.title ?? kind, isPinned: (panel.api.getParameters()?.pinned ?? panel.params?.pinned) === true,
    };
    if (kind === 'editor' && typeof panel.params?.path === 'string') {
      tab.filePath = panel.params.path;
      tab.title = panel.params.name ?? panel.title ?? 'Editor';
      if (panel.params?.file?.isUntitled === true) {
        tab.isUntitled = true;
      }
    }
    if (kind === 'terminal') {
      const params = panel.api.getParameters() ?? panel.params;
      const cwd = params?.restoreCwd ?? params?.cwd;
      tab.initialCwd = typeof cwd === 'string' && workspacePathContains(root, cwd) ? cwd : root;
      if (typeof params?.customTitle === 'string' && params.customTitle.trim()) {
        tab.customTitle = params.customTitle.trim();
      }
      if (typeof params?.terminalColor === 'string' && params.terminalColor !== 'default') {
        tab.terminalColor = params.terminalColor as TerminalColor;
      }
      tab.title = tab.customTitle || 'Terminal';
    }
    layout.panels[panel.id] = { ...state, title: tab.title, params: undefined };
    return tab;
  });
  return { layout, tabs };
}

export function readWorkspaceState(root: string): SavedWorkspace | undefined {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey(root)) ?? 'null') as SavedWorkspace | null;
    if (saved?.version !== 1 || saved.rootPath !== root || !saved.dockviewLayout?.panels || !Array.isArray(saved.tabs)) return;
    return saved;
  } catch {
    return undefined;
  }
}

export function writeWorkspaceState(api: DockviewApi, root: string, sidebarVisible: boolean, sidebarWidth: number) {
  const { layout, tabs } = serializeDockview(api, root);
  const value: SavedWorkspace = { version: 1, rootPath: root, sidebarVisible, sidebarWidth, dockviewLayout: layout, tabs };
  try {
    localStorage.setItem(storageKey(root), JSON.stringify(value));
  } catch {
    // The current layout remains usable when storage is unavailable.
  }
}

function sanitizeWorksetEntry(entry: unknown, index: number, defaultPrefix: string): SavedWorkset | undefined {
  if (!entry || typeof entry !== 'object') return undefined;
  const candidate = entry as Partial<SavedWorkset>;
  const id = typeof candidate.id === 'string' && candidate.id.trim() ? candidate.id.trim() : `ws-${index + 1}`;
  const fallbackName = `${defaultPrefix} ${index + 1}`;
  const trimmedName = typeof candidate.name === 'string' ? candidate.name.trim() : '';
  const name = trimmedName ? Array.from(trimmedName).slice(0, 40).join('') : fallbackName;
  const validLayout = Boolean(candidate.dockviewLayout && typeof candidate.dockviewLayout === 'object' && candidate.dockviewLayout.panels);
  const validTabs = Array.isArray(candidate.tabs);
  return {
    id,
    name,
    dockviewLayout: validLayout && validTabs ? candidate.dockviewLayout! : null,
    tabs: validLayout && validTabs ? candidate.tabs! : [],
  };
}

// 版 2 を優先して読み込み、なければ版 1 を 1 グループとして移行する（版 1 は残す）。
export function readWorkspaceWorksets(root: string, defaultPrefix = 'Group'): SavedWorkspaceV2 | undefined {
  try {
    const raw = localStorage.getItem(storageKeyV2(root));
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<SavedWorkspaceV2> | null;
      if (parsed?.version === 2 && parsed.rootPath === root && Array.isArray(parsed.worksets)) {
        const seen = new Set<string>();
        const worksets: SavedWorkset[] = [];
        for (let i = 0; i < parsed.worksets.length; i += 1) {
          const item = sanitizeWorksetEntry(parsed.worksets[i], i, defaultPrefix);
          if (!item) continue;
          let uniqueId = item.id;
          while (seen.has(uniqueId)) uniqueId = `${item.id}-${seen.size + 1}`;
          seen.add(uniqueId);
          worksets.push({ ...item, id: uniqueId });
        }
        if (worksets.length > 0) {
          const activeWorksetId = typeof parsed.activeWorksetId === 'string' && worksets.some(w => w.id === parsed.activeWorksetId)
            ? parsed.activeWorksetId
            : worksets[0].id;
          return {
            version: 2,
            rootPath: root,
            sidebarVisible: parsed.sidebarVisible !== false,
            sidebarWidth: typeof parsed.sidebarWidth === 'number' ? parsed.sidebarWidth : 240,
            activeWorksetId,
            worksets,
          };
        }
      }
    }
  } catch {
    // Fall back to v1 when v2 JSON is corrupted.
  }

  const v1 = readWorkspaceState(root);
  if (!v1) return undefined;
  return {
    version: 2,
    rootPath: root,
    sidebarVisible: v1.sidebarVisible,
    sidebarWidth: v1.sidebarWidth,
    activeWorksetId: 'ws-1',
    worksets: [
      {
        id: 'ws-1',
        name: `${defaultPrefix} 1`,
        dockviewLayout: v1.dockviewLayout,
        tabs: v1.tabs,
      },
    ],
  };
}

export function writeWorkspaceWorksets(options: {
  root: string;
  sidebarVisible: boolean;
  sidebarWidth: number;
  activeWorksetId: string;
  worksets: ReadonlyArray<{ id: string; name: string; api?: DockviewApi; fallback?: SavedWorkset }>;
}) {
  const worksets: SavedWorkset[] = options.worksets.map(entry => {
    if (entry.api) {
      const { layout, tabs } = serializeDockview(entry.api, options.root);
      return { id: entry.id, name: entry.name, dockviewLayout: layout, tabs };
    }
    return {
      id: entry.id,
      name: entry.name,
      dockviewLayout: entry.fallback?.dockviewLayout ?? null,
      tabs: entry.fallback?.tabs ?? [],
    };
  });
  const value: SavedWorkspaceV2 = {
    version: 2,
    rootPath: options.root,
    sidebarVisible: options.sidebarVisible,
    sidebarWidth: options.sidebarWidth,
    activeWorksetId: options.activeWorksetId,
    worksets,
  };
  try {
    localStorage.setItem(storageKeyV2(options.root), JSON.stringify(value));
  } catch {
    // The current layout remains usable when storage is unavailable.
  }
}

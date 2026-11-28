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

function storageKey(root: string) { return 'sdedit.workspace.v1:' + root; }

export function workspacePathContains(root: string, path: string) {
  const windows = /^(?:[A-Za-z]:|\\\\)/.test(root);
  const normalize = (value: string) => windows ? value.replaceAll('\\', '/').toLowerCase() : value;
  const base = normalize(root).replace(/\/$/, '');
  const candidate = normalize(path);
  return (candidate === base || candidate.startsWith(base + '/')) && !candidate.split('/').includes('..');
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
  const layout = api.toJSON();
  const tabs = api.panels.map(panel => {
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
  const value: SavedWorkspace = { version: 1, rootPath: root, sidebarVisible, sidebarWidth, dockviewLayout: layout, tabs };
  try {
    localStorage.setItem(storageKey(root), JSON.stringify(value));
  } catch {
    // The current layout remains usable when storage is unavailable.
  }
}

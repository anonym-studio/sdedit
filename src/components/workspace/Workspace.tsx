import { adjacentTabIndex, ariaShortcut, ariaShortcuts, canHandleKey, getShortcutRevision, matchesAppShortcut, matchNavigationShortcut, matchPaneShortcut, matchTabSwitchShortcut, shortcutGroupTooltip, shortcutTooltip, subscribeShortcuts } from '../../services/keybindingService';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { clearEditorConfigCache } from '../../services/editorConfig';
import { NavigationHistory } from '../../services/navigationHistory';
import { getSettings } from '../../services/settings';
import { invoke, listen } from '../../services/tauriBridge';
import { ChangeSet } from '@codemirror/state';
import { BellRing, ListTree, CircleAlert, ChevronDown, FileDiff, FileText, FolderOpen, Maximize2, Minimize2, PanelsTopLeft, Search, Settings2, SquareTerminal } from 'lucide-react';
import { lazy, Suspense, useEffect, useImperativeHandle, useMemo, useRef, useState, useSyncExternalStore, type ComponentType, type MouseEvent, type Ref } from 'react';
import {
  DockviewDefaultTab, DockviewReact, themeAbyss, type DockviewApi, type DockviewReadyEvent,
  type IDockviewPanelHeaderProps,
} from 'dockview-react';
import 'dockview-react/dist/styles/dockview.css';
import { ContextMenu, menuAt, type ContextMenuState } from './ContextMenu';
import { TerminalAttention } from '../../services/terminalAttention';
import { TerminalStatusStore } from '../../services/terminalStatus';
import { WorkspaceOutput } from '../../services/workspaceOutput';
import type { SearchMatch } from './SearchTab';
import type { TerminalLaunch } from './TerminalTab';
import type { EditorParams } from './EditorTab';
import { parentPath } from '../../services/filePaths';
import type { RenamePlan } from '../../services/languageProtocol';
import { readWorkspaceState, workspacePathContains, writeWorkspaceState } from '../../services/workspaceState';
import { WorkspaceLanguageService } from '../../services/languageService';
import { clearActiveEditorStatus } from '../../services/statusBarStore';
import { affectsLanguageProject } from '../../services/workspaceChanges';
import { EditorDocument } from '../../services/editorDocument';
import { readHotExitDraft } from '../../services/hotExit';
import { isImageFile } from '../../services/editorMeta';

const tabComponents = { workspace: FileTab };

type File = { name: string; path: string };
type Placement = { reference: DockviewApi['panels'][number]; direction: 'within' | 'right' };
type Direction = 'left' | 'right' | 'above' | 'below';

export type WorkspaceHandle = {
  openFile(file: File, preview?: boolean, location?: { line: number; column: number }): void;
  confirmClose(): Promise<boolean>;
  refreshFiles(paths: Set<string>): void;
  renamePath(oldPath: string, newPath: string): void;
  dirtyFilesUnder(targetPath: string): string[];
  recentFiles(): Array<{ name: string; path: string; relativePath: string }>;
  persistLayout(): void;
  runMenuAction(action: string): void;
};

function usePinned({ api, containerApi }: IDockviewPanelHeaderProps) {
  return useSyncExternalStore(listener => {
    const subscription = api.onDidParametersChange(listener);
    return () => subscription.dispose();
  }, () => (api.getParameters()?.pinned ?? containerApi.getPanel(api.id)?.params?.pinned) === true);
}

function FileTab(props: IDockviewPanelHeaderProps<EditorParams & { attention?: TerminalAttention; pinned?: boolean }>) {
  const pinned = usePinned(props);
  if (props.params.attention) return <AttentionTab {...props} store={props.params.attention} />;
  return props.params.file
    ? <OpenFileTab {...props} file={props.params.file} />
    : <DockviewDefaultTab {...props} data-panel-id={props.api.id} data-pinned={pinned} closeActionOverride={() => void closePanel(props.api, props.containerApi)} />;
}

function useTerminalColor({ api, containerApi }: IDockviewPanelHeaderProps) {
  return useSyncExternalStore(listener => {
    const subscription = api.onDidParametersChange(listener);
    return () => subscription.dispose();
  }, () => (api.getParameters()?.terminalColor ?? containerApi.getPanel(api.id)?.params?.terminalColor) as string | undefined);
}

function AttentionTab({ store, ...props }: IDockviewPanelHeaderProps & { store: TerminalAttention }) {
  const attention = useSyncExternalStore(store.subscribe, store.getSnapshot).get(props.api.id);
  const color = useTerminalColor(props);
  return <DockviewDefaultTab {...props} data-panel-id={props.api.id} data-pinned={usePinned(props)} data-terminal-color={color} closeActionOverride={() => void closePanel(props.api, props.containerApi)}
    data-attention={attention?.kind} title={attention?.message}
    aria-label={attention ? `${props.api.title ?? 'Terminal'} · ${attention.message}` : undefined} />;
}

type ClosedTab = { kind: string; file?: File; cwd?: string; pinned: boolean };
const recentlyClosed = new Map<string, ClosedTab[]>();

const closingPanels = new WeakSet<IDockviewPanelHeaderProps['api']>();

async function closePanel(api: IDockviewPanelHeaderProps['api'], container: DockviewApi, file?: EditorDocument) {
  if (closingPanels.has(api)) return false;
  closingPanels.add(api);
  try {
    const views = file ? container.panels.filter(panel => panel.params?.file === file) : [];
    if (file && views.length <= 1 && !await file.confirmClose()) return false;
    const sessionId = api.getParameters()?.sessionId;
    if (sessionId && !await invoke<boolean>('confirm_terminal_close', { sessionId })) return false;
    const panel = container.getPanel(api.id);
    if (!panel) return false;
    const params = panel.params;
    const history = recentlyClosed.get(container.id) ?? [];
    history.push({
      kind: panel.view.contentComponent,
      file: file ? { path: file.path, name: params?.name ?? panel.title ?? 'Editor' } : undefined,
      cwd: params?.restoreCwd ?? params?.cwd,
      pinned: (api.getParameters()?.pinned ?? params?.pinned) === true,
    });
    if (history.length > 20) history.shift();
    recentlyClosed.set(container.id, history);
    api.close();
    return true;
  } catch (error) {
    console.error('Could not close the tab:', error);
    return false;
  } finally {
    closingPanels.delete(api);
  }
}

function OpenFileTab(props: IDockviewPanelHeaderProps<EditorParams> & { file: EditorDocument }) {
  const { file, api, containerApi, ...rest } = props;
  const { dirty } = useSyncExternalStore(file.subscribe, file.getSnapshot);
  const currentName = file.path.split(/[/\\]/).at(-1) ?? rest.params.name ?? 'Editor';
  useEffect(() => {
    if (rest.params.path !== file.path || rest.params.name !== currentName) {
      api.updateParameters({ path: file.path, name: currentName });
    }
    api.setTitle(dirty ? `● ${currentName}` : currentName);
    if (dirty && rest.params.preview) api.updateParameters({ preview: false });
  }, [api, dirty, currentName, file.path, rest.params.path, rest.params.name, rest.params.preview]);
  return <DockviewDefaultTab {...rest} data-panel-id={api.id} data-pinned={usePinned(props)} data-preview={rest.params.preview && !dirty}
    onDoubleClick={() => api.updateParameters({ preview: false })}
    api={api} containerApi={containerApi} closeActionOverride={() => void closePanel(api, containerApi, file)} />;
}

function deferredPanel<Props extends object>(load: () => Promise<ComponentType<Props>>) {
  const Panel = lazy(async () => ({ default: await load() }));
  return (props: Props) => {
    const labels = useDisplayLanguage();
    return (
      <Suspense fallback={<p className="notice" role="status">{labels.loading}</p>}>
        <Panel {...props} />
      </Suspense>
    );
  };
}

const components = {
  editor: deferredPanel(async () => (await import('./EditorTab')).EditorTab),
  terminal: deferredPanel(async () => (await import('./TerminalTab')).TerminalTab),
  search: deferredPanel(async () => (await import('./SearchTab')).SearchTab),
  diff: deferredPanel(async () => (await import('./DiffTab')).DiffTab),
  problems: deferredPanel(async () => (await import('./ProblemsTab')).ProblemsTab),
  output: deferredPanel(async () => (await import('./OutputTab')).OutputTab),
  terminals: deferredPanel(async () => (await import('./TerminalStatusTab')).TerminalStatusTab),
  settings: deferredPanel(async () => (await import('./SettingsTab')).SettingsTab),
};

const titles = { terminal: 'Terminal', terminals: 'Terminal Status', settings: 'Settings', search: 'Search', diff: 'Git Changes', problems: 'Problems', output: 'Output' };
const splitShortcutIds = ['split-left', 'split-right', 'split-above', 'split-below'] as const;

export function Workspace({ ref, root, toggleSidebar, openQuickly, chooseFolder, openRecentFolder, recentFolders, choosing, sidebarVisible, sidebarWidth }: {
  ref: Ref<WorkspaceHandle>;
  root?: string;
  openQuickly: () => void;
  chooseFolder: () => void;
  openRecentFolder?: (path: string) => void;
  recentFolders?: string[];
  choosing: boolean;
  sidebarVisible: boolean;
  sidebarWidth: number;
  toggleSidebar?: () => void;
}) {
  const labels = useDisplayLanguage();
  const mac = /Mac/.test(navigator.platform);
  useSyncExternalStore(subscribeShortcuts, getShortcutRevision);
  const [api, setApi] = useState<DockviewApi>();
  const [hasPanel, setHasPanel] = useState(false);
  const [maximized, setMaximized] = useState(false);
  const [tabContext, setTabContext] = useState<ContextMenuState>();
  const nextId = useRef(0);
  const controlEditorGroups = useRef(new Map<string, string>());
  const restored = useRef(false);
  const sidebarState = useRef({ sidebarVisible, sidebarWidth });
  useEffect(() => { sidebarState.current = { sidebarVisible, sidebarWidth }; }, [sidebarVisible, sidebarWidth]);

  const attention = useMemo(() => new TerminalAttention(), []);
  const terminalStatuses = useMemo(() => new TerminalStatusStore(), [root]);
  const unread = useSyncExternalStore(attention.subscribe, attention.getSnapshot);
  const output = useMemo(() => new WorkspaceOutput(), []);
  const history = useMemo(() => new NavigationHistory(), [root]);
  useEffect(() => {
    if (root) output.append('system', 'System', `Opened workspace: ${root}\n`);
    return () => output.dispose();
  }, [output, root]);

  const editorDocuments = useRef<() => Iterable<EditorDocument>>(() => []);
  const languageService = useMemo(() =>
    root ? new WorkspaceLanguageService(root, () => editorDocuments.current()) : undefined, [root]);
  useEffect(() => { editorDocuments.current = openDocuments; }, [api]);
  useEffect(() => () => languageService?.dispose(), [languageService]);

  useEffect(() => {
    if (!api) return;
    return () => { recentlyClosed.delete(api.id); };
  }, [api]);

  function onReady(event: DockviewReadyEvent) {
    setApi(event.api);
  }

  useEffect(() => {
    if (!api) return;
    const active = api.onDidActivePanelChange(panel => {
      setHasPanel(Boolean(panel));
      if (!api.activePanel || api.activePanel.view.contentComponent !== 'editor') clearActiveEditorStatus();
    });
    const zoom = api.onDidMaximizedGroupChange(() => setMaximized(api.hasMaximizedGroup()));
    return () => {
      active.dispose();
      zoom.dispose();
    };
  }, [api]);

  function focusTerminal(panelId: string) {
    if (!api) return;
    const target = api.getPanel(panelId);
    if (!target) return;
    if (api.hasMaximizedGroup() && target.group !== api.activeGroup) api.exitMaximizedGroup();
    target.api.setActive();
    api.focus();
  }

  function panelParams(kind: string, cwd = root) {
    switch (kind) {
      case 'terminal': return { cwd, output, attention, statuses: terminalStatuses, fallbackToRoot: cwd !== root, persistLayout, openSource: openMatch };
      case 'terminals': return { statuses: terminalStatuses, focusTerminal };
      case 'search': return { openMatch, applyReplacements: (files: RenamePlan['files']) => applyWorkspaceEdits(files, languageService?.getRevision()) };
      case 'diff': return { root, openSource: openMatch };
      case 'problems': return { service: languageService, openSource: openMatch };
      case 'output': return { output };
    }
  }

  function editorParams(file: File, document: EditorDocument, preview = false, location?: { line: number; column: number }) {
    return { path: file.path, name: file.name, root, file: document, preview, location, languageService, openSource: openMatch, applyRename: (plan: RenamePlan, revision: number) => applyWorkspaceEdits(plan.files, revision) };
  }

  function persistLayout() {
    if (!api || !root || !restored.current) return;
    const sidebar = sidebarState.current;
    writeWorkspaceState(api, root, sidebar.sidebarVisible, sidebar.sidebarWidth);
  }

  useEffect(() => {
    if (!api || !root) return;
    const saved = readWorkspaceState(root);
    if (saved && !api.panels.length) {
      try {
        const documents = new Map<string, EditorDocument>();
        const layout = saved.dockviewLayout;
        if (Object.keys(layout.panels).length !== saved.tabs.length || new Set(saved.tabs.map(tab => tab.id)).size !== saved.tabs.length) {
          throw new Error('Invalid workspace layout.');
        }
        for (const tab of saved.tabs) {
          const state = layout.panels[tab.id];
          if (!Object.hasOwn(layout.panels, tab.id) || state.contentComponent !== tab.kind || (tab.kind !== 'editor' && !Object.hasOwn(titles, tab.kind))) throw new Error('Invalid workspace layout.');
          if (tab.kind === 'editor') {
            const path = tab.filePath;
            if (!path || !workspacePathContains(root, path)) throw new Error('Invalid editor path.');
            if (isImageFile(path)) {
              state.params = { path, name: tab.title, root };
            } else {
              const untitled = tab.isUntitled === true || readHotExitDraft(path)?.untitled === true;
              const document = documents.get(path) ?? new EditorDocument(path, untitled);
              documents.set(path, document);
              state.params = editorParams({ path, name: tab.title }, document);
            }
          } else {
            const cwd = tab.initialCwd && workspacePathContains(root, tab.initialCwd) ? tab.initialCwd : root;
            state.params = {
              ...panelParams(tab.kind, cwd),
              ...(tab.kind === 'terminal' ? { customTitle: tab.customTitle, terminalColor: tab.terminalColor } : {}),
            };
          }
          state.params = { ...state.params, pinned: tab.isPinned === true };
          state.tabComponent = 'workspace';
          const id = Number(tab.id);
          if (Number.isSafeInteger(id) && id < Number.MAX_SAFE_INTEGER) nextId.current = Math.max(nextId.current, id);
        }
        api.fromJSON(layout);
      } catch {
        api.clear();
      }
    }
    restored.current = true;
    setHasPanel(Boolean(api.activePanel));
    let timer: number | undefined;
    const queueSave = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(persistLayout, 180);
    };
    const layout = api.onDidLayoutChange(queueSave);
    const active = api.onDidActivePanelChange(queueSave);
    window.addEventListener('pagehide', persistLayout);
    return () => {
      layout.dispose();
      active.dispose();
      window.clearTimeout(timer);
      window.removeEventListener('pagehide', persistLayout);
    };
  }, [api, root]);

  useEffect(() => { persistLayout(); }, [sidebarVisible, sidebarWidth]);

  function addTab(kind: keyof typeof titles) {
    if (kind === 'problems' && !languageService) return;
    if (kind !== 'terminal') {
      const existing = api?.panels.find(panel => panel.view.contentComponent === kind);
      if (existing) {
        existing.api.setActive();
        api?.focus();
        return;
      }
    }
    api?.addPanel({
      tabComponent: 'workspace', id: String(++nextId.current), component: kind, title: titles[kind],
      params: panelParams(kind),
      renderer: kind === 'settings' ? undefined : 'always',
    });
    if (kind !== 'settings') api?.focus();
  }

  function openDocuments() {
    const files = new Set<EditorDocument>();
    for (const panel of api?.panels ?? []) {
      if (panel.params?.file) files.add(panel.params.file);
    }
    return files;
  }

  useEffect(() => {
    if (!root || !api || !window.__TAURI__) return;
    let disposed = false;
    type ControlAction = { root: string } & (
      { action: 'open'; pane?: string | null; path: string; line: number; column: number }
      | { action: 'split'; pane: string; newPane?: string; direction: Direction; cwd: string; launch: TerminalLaunch | null }
    );
    type ControlAudit = { action: string; sender: string; target: string; enter: boolean; outcome: string };
    const auditSubscription = listen<ControlAudit>('control:audit-log', ({ payload }) => {
      if (disposed) return;
      const time = new Date().toLocaleTimeString();
      const enterFlag = payload.enter ? ' --enter' : '';
      output.append(
        'control',
        'Terminal Control',
        `[${time}] ${payload.action}${enterFlag} from=${payload.sender} to=${payload.target} -> ${payload.outcome}\n`,
      );
    });
    void auditSubscription.catch(() => undefined);
    const subscription = listen<ControlAction>(
      'control:action', ({ payload }) => {
        if (disposed || payload.root !== root) return;
        if (payload.action === 'open') {
          if (!payload.pane) {
            openMatch({ ...payload, relativePath: payload.path });
            return;
          }
          const terminal = api.panels.find(panel => panel.view.contentComponent === 'terminal'
            && panel.params?.sessionId === payload.pane);
          if (!terminal) return;
          if (api.hasMaximizedGroup()) api.exitMaximizedGroup();
          const groupId = controlEditorGroups.current.get(terminal.group.id);
          const group = groupId ? api.getGroup(groupId) : undefined;
          const reference = group?.panels.find(panel => panel.view.contentComponent === 'editor');
          const terminalBounds = terminal.group.element.getBoundingClientRect();
          const editorBounds = reference?.group.element.getBoundingClientRect();
          const adjacent = editorBounds && Math.abs(terminalBounds.right - editorBounds.left) <= 2
            && terminalBounds.top < editorBounds.bottom && editorBounds.top < terminalBounds.bottom;
          const file = { path: payload.path, name: payload.path.split(/[/\\]/).at(-1) ?? payload.path };
          const editor = openFile(file, false, { line: payload.line, column: payload.column }, undefined,
            reference && adjacent ? { reference, direction: 'within' } : { reference: terminal, direction: 'right' });
          if (editor) controlEditorGroups.current.set(terminal.group.id, editor.group.id);
        } else {
          const parent = api.panels.find(panel => panel.view.contentComponent === 'terminal' && panel.params?.sessionId === payload.pane);
          if (!parent) return;
          if (api.hasMaximizedGroup()) api.exitMaximizedGroup();
          api.addPanel({
            tabComponent: 'workspace', id: String(++nextId.current), component: 'terminal', title: titles.terminal, renderer: 'always',
            position: { referencePanel: parent.id, direction: payload.direction },
            params: {
              ...panelParams('terminal', payload.cwd),
              initialSessionId: payload.newPane,
              launch: payload.launch ?? undefined,
              fallbackToRoot: false,
            },
          });
        }
      },
    );
    void subscription.catch(() => undefined);
    return () => {
      disposed = true;
      void subscription.then(unlisten => unlisten()).catch(() => undefined);
      void auditSubscription.then(unlisten => unlisten()).catch(() => undefined);
    };
  }, [api, root]);

  function openMatch({ path, relativePath, line, column }: Pick<SearchMatch, 'path' | 'relativePath' | 'line' | 'column'>) {
    openFile({ path, name: relativePath.split(/[/\\]/).at(-1) ?? relativePath }, false, { line, column });
  }

  function relativeToRoot(filePath: string) {
    if (!root) return filePath;
    const prefix = root.replace(/[/\\]+$/, '');
    if (filePath.startsWith(prefix + '/') || filePath.startsWith(prefix + '\\')) {
      return filePath.slice(prefix.length + 1);
    }
    return filePath;
  }

  function openFile(file: File, preview = false, location?: { line: number; column: number }, prepared?: EditorDocument, placement?: Placement, recordHistory = true) {
    if (!api) return;
    if (recordHistory) {
      history.push({
        path: file.path,
        name: file.name,
        relativePath: relativeToRoot(file.path),
        line: location?.line,
        column: location?.column,
      });
    }
    const active = placement?.reference ?? api.activePanel;
    const group = placement?.direction === 'right' ? undefined : placement?.reference.group ?? api.activeGroup;
    const existing = api.panels.find(panel => panel.group === group && panel.params?.path === file.path);
    if (existing) {
      if (!preview) existing.api.updateParameters({ preview: false });
      if (location) existing.api.updateParameters({ location });
      existing.api.setActive();
      return existing;
    }
    const previousPreview = preview ? group?.panels.find(panel =>
      panel.params?.preview && !panel.params.file?.getSnapshot().dirty) : undefined;
    const params = isImageFile(file.name)
      ? { path: file.path, name: file.name, root, preview }
      : editorParams(
        file,
        api.panels.find(panel => panel.params?.path === file.path)?.params?.file ?? prepared ?? new EditorDocument(file.path),
        preview,
        location,
      );
    const newPanel = api.addPanel({
      tabComponent: 'workspace', id: String(++nextId.current), component: 'editor', title: file.name,
      params, renderer: 'always',
      position: active ? { referencePanel: active.id, direction: placement?.direction ?? 'within' } : undefined,
    });
    previousPreview?.api.close();
    return newPanel;
  }

  async function applyWorkspaceEdits(files: RenamePlan['files'], revision?: number) {
    if (!api || !languageService || languageService.getRevision() !== revision) {
      throw new Error('The project changed. Preview the edits again.');
    }
    const byPath = new Map([...openDocuments()].map(document => [document.path, document]));
    const edits = await Promise.all(files.map(async file => {
      const path = languageService.absolutePath(file.relativePath);
      if (!root || !workspacePathContains(root, path)) throw new Error('An edit targets a file outside the workspace.');
      const document = byPath.get(path) ?? new EditorDocument(path);
      await document.ready;
      if (!document.canApply(file.expected) || !await document.matchesDisk()) {
        throw new Error(`The contents of ${file.relativePath} changed. Preview the edits again.`);
      }
      return { file, document, changes: ChangeSet.of(file.edits, file.expected.length) };
    }));

    const current = new Map([...openDocuments()].map(document => [document.path, document]));
    if (languageService.getRevision() !== revision || edits.some(({ file, document }) =>
      current.get(document.path) !== byPath.get(document.path) || !document.canApply(file.expected))) {
      throw new Error('The project changed. Preview the edits again.');
    }

    for (const { document, changes } of edits) document.applyChanges(changes);
    languageService.changed();
    const origin = api.activePanel;
    for (const { file, document } of edits) {
      const panel = api.panels.find(panel => panel.params?.file === document);
      if (panel) panel.api.updateParameters({ preview: false });
      else openFile({ path: document.path, name: file.relativePath.split('/').at(-1)! }, false, undefined, document);
    }
    origin?.api.setActive();
  }

  useImperativeHandle(ref, () => ({
    async confirmClose() {
      const discardedUntitled = new Set<EditorDocument>();
      for (const file of openDocuments()) {
        if (!await file.confirmClose()) return false;
        // B1: 通常の終了で「破棄」された無題タブは、直後のレイアウト保存に残さない
        if (file.isUntitled && !readHotExitDraft(file.path)) {
          discardedUntitled.add(file);
        }
      }
      if (api && discardedUntitled.size) {
        for (const panel of [...api.panels]) {
          if (panel.params?.file && discardedUntitled.has(panel.params.file)) {
            panel.api.close();
          }
        }
      }
      return true;
    },
    refreshFiles(paths) {
      if ([...paths].some(path => path.endsWith('/.editorconfig') || path.endsWith('\\.editorconfig') || path === root)) {
        clearEditorConfigCache();
      }
      if (root && affectsLanguageProject(root, paths)) languageService?.invalidate();
      for (const file of openDocuments()) {
        const parent = parentPath(file.path);
        if (paths.has(file.path) || paths.has(parent) || [...paths].some(path =>
          file.path.startsWith(path + '/') || file.path.startsWith(path + '\\'))) {
          void file.refresh();
        }
      }
    },
    renamePath(oldPath, newPath) {
      if (!api || oldPath === newPath) return;
      history.renamePath(oldPath, newPath);
      const renamedDocuments = new Set<EditorDocument>();
      for (const panel of api.panels) {
        const file: EditorDocument | undefined = panel.params?.file;
        if (!file) continue;
        let nextPath: string | undefined;
        if (file.path === oldPath) {
          nextPath = newPath;
        } else if (file.path.startsWith(oldPath + '/') || file.path.startsWith(oldPath + '\\')) {
          nextPath = newPath + file.path.slice(oldPath.length);
        }
        if (!nextPath) continue;
        if (!renamedDocuments.has(file)) {
          file.rename(nextPath);
          renamedDocuments.add(file);
        }
        const nextName = nextPath.split(/[/\\]/).at(-1) ?? nextPath;
        panel.api.updateParameters({ path: nextPath, name: nextName });
        panel.api.setTitle(file.getSnapshot().dirty ? `● ${nextName}` : nextName);
      }
      if (renamedDocuments.size) persistLayout();
    },
    dirtyFilesUnder(targetPath) {
      const names: string[] = [];
      for (const file of openDocuments()) {
        if (!file.getSnapshot().dirty) continue;
        if (file.path === targetPath || file.path.startsWith(targetPath + '/') || file.path.startsWith(targetPath + '\\')) {
          names.push(file.path.split(/[/\\]/).at(-1) ?? file.path);
        }
      }
      return names;
    },
    recentFiles() {
      return history.getRecentFiles().map(item => ({
        name: item.name,
        path: item.path,
        relativePath: item.relativePath ?? relativeToRoot(item.path),
      }));
    },
    openFile,
    persistLayout,
    runMenuAction,
  }), [api]);

  function split(direction: Direction, panel = api?.activePanel) {
    if (!api || !panel) return;
    const cwd = panel.params?.restoreCwd ?? panel.params?.cwd;
    if (api.hasMaximizedGroup()) api.exitMaximizedGroup();
    api.addPanel({
      tabComponent: 'workspace', id: String(++nextId.current), component: panel.view.contentComponent,
      title: panel.view.contentComponent === 'terminal' ? titles.terminal : panel.title,
      params: panel.view.contentComponent === 'terminal'
        ? panelParams('terminal', root && cwd && workspacePathContains(root, cwd) ? cwd : root)
        : panel.params?.file ? { ...panel.params, preview: false } : panel.params,
      renderer: panel.view.contentComponent === 'settings' ? undefined : 'always',
      position: { referencePanel: panel.id, direction },
    });
    api.focus();
  }

  function restoreClosedTab() {
    if (!api) return;
    const entry = recentlyClosed.get(api.id)?.pop();
    if (!entry) return;
    if (entry.file) {
      openFile(entry.file)?.api.updateParameters({ pinned: entry.pinned });
    } else if (Object.hasOwn(titles, entry.kind)) {
      const cwd = root && entry.cwd && workspacePathContains(root, entry.cwd) ? entry.cwd : root;
      const kind = entry.kind as keyof typeof titles;
      api.addPanel({
        tabComponent: 'workspace', id: String(++nextId.current), component: kind, title: titles[kind],
        params: { ...panelParams(kind, cwd), pinned: entry.pinned }, renderer: kind === 'settings' ? undefined : 'always',
        position: api.activePanel ? { referencePanel: api.activePanel.id, direction: 'within' } : undefined,
      });
    }
  }

  async function closeTabs(container: DockviewApi, tabs: DockviewApi['panels']) {
    for (const tab of tabs) {
      if (!(tab.api.getParameters()?.pinned ?? tab.params?.pinned) && container.getPanel(tab.id) &&
          !await closePanel(tab.api, container, tab.params?.file)) return;
    }
  }

  function toggleMaximize(panel = api?.activePanel) {
    if (!api || !panel) return;
    if (api.hasMaximizedGroup()) api.exitMaximizedGroup();
    else api.maximizeGroup(panel);
  }

  function showTabMenu(event: MouseEvent<HTMLDivElement>) {
    if (!api) return;
    const target = event.target;
    if (!(target instanceof HTMLElement)) return;
    const tabElement = target.closest<HTMLElement>('.dv-tab');
    if (!tabElement) return;
    const panelId = tabElement.querySelector<HTMLElement>('[data-panel-id]')?.dataset.panelId;
    if (!panelId) return;
    const panel = api.getPanel(panelId);
    if (!panel) return;
    const panels = panel.group.panels;
    const index = panels.indexOf(panel);
    const pinned = (panel.api.getParameters()?.pinned ?? panel.params?.pinned) === true;
    const groupMaximized = api.hasMaximizedGroup();
    const hasClosed = (recentlyClosed.get(api.id)?.length ?? 0) > 0;
    setTabContext(menuAt(event, [
      { id: 'split-right', label: labels['split-right'], run: () => split('right', panel) },
      { id: 'split-below', label: labels['split-below'], run: () => split('below', panel) },
      { id: 'toggle-maximize', label: groupMaximized ? labels.restorePane : labels.maximizePane, run: () => toggleMaximize(panel) },
      { type: 'separator', id: 'sep-tab-close' },
      { id: 'toggle-pin', label: pinned ? labels.unpinTab : labels.pinTab, run: () => {
        panel.api.updateParameters({ pinned: !pinned, preview: false });
        persistLayout();
      } },
      { id: 'close-tab', label: labels['close-tab'], run: () => void closePanel(panel.api, api, panel.params?.file) },
      { id: 'close-other-tabs', label: labels.closeOtherTabs, disabled: panels.length <= 1, run: () => void closeTabs(api, panels.filter(tab => tab !== panel)) },
      { id: 'close-tabs-left', label: labels.closeTabsLeft, disabled: index <= 0, run: () => void closeTabs(api, panels.slice(0, index)) },
      { id: 'close-tabs-right', label: labels.closeTabsRight, disabled: index >= panels.length - 1, run: () => void closeTabs(api, panels.slice(index + 1)) },
      { id: 'restore-closed-tab', label: labels['restore-closed-tab'], disabled: !hasClosed, run: restoreClosedTab },
    ], tabElement));
  }

  function focusAdjacentPane(previous: boolean) {
    if (!api?.activePanel) return;
    if (api.hasMaximizedGroup()) api.exitMaximizedGroup();
    if (previous) api.activatePrevious();
    else api.activateNext();
  }

  // R3-7: 同じペイン（グループ）内のタブを切り替える（最大化状態も維持する）
  function focusAdjacentTab(previous: boolean) {
    const active = api?.activePanel;
    if (!active) return;
    const panels = active.group.panels;
    const nextIndex = adjacentTabIndex(panels.length, panels.indexOf(active), previous);
    panels[nextIndex]?.api.setActive();
  }

  function splitTerminal(direction: 'right' | 'below') {
    if (!api || !root) return;
    const reference = api.activePanel;
    if (!reference) {
      addTab('terminal');
      return;
    }
    const cwd = reference.params?.restoreCwd ?? reference.params?.cwd ?? root;
    if (api.hasMaximizedGroup()) api.exitMaximizedGroup();
    api.addPanel({
      tabComponent: 'workspace',
      id: String(++nextId.current),
      component: 'terminal',
      title: titles.terminal,
      renderer: 'always',
      position: { referencePanel: reference.id, direction },
      params: panelParams('terminal', cwd),
    });
  }

  function runMenuAction(action: string) {
    if (!api) return;
    const panel = api.activePanel;
    switch (action) {
      case 'restore-closed-tab': restoreClosedTab(); break;
      case 'new-file': {
        if (!root) break;
        const sep = root.includes('\\') && !root.includes('/') ? '\\' : '/';
        const name = `Untitled-${++nextId.current}.txt`;
        const path = root.endsWith(sep) ? `${root}${name}` : `${root}${sep}${name}`;
        const document = new EditorDocument(path, true);
        openFile({ path, name }, false, undefined, document);
        break;
      }
      case 'save': void panel?.params?.file?.save(); break;
      case 'save-as': {
        const doc: EditorDocument | undefined = panel?.params?.file;
        if (doc) {
          void doc.saveAs().then(savedPath => {
            if (savedPath && (!root || workspacePathContains(root, savedPath))) {
              const name = savedPath.split(/[/\\]/).at(-1) ?? savedPath;
              openFile({ path: savedPath, name });
            }
          });
        }
        break;
      }
      case 'save-all':
        for (const document of openDocuments()) {
          if (document.getSnapshot().dirty) void document.save();
        }
        break;
      case 'reveal-active-file': {
        const activePath: string | undefined = panel?.params?.file?.path ?? panel?.params?.path;
        if (activePath) void invoke('fs_reveal_in_os', { path: activePath }).catch(() => undefined);
        break;
      }
      case 'close-tab': if (panel) void closePanel(panel.api, api, panel.params?.file); break;
      case 'navigate-back': {
        const target = history.back();
        if (target) openFile({ path: target.path, name: target.name }, false, target.line ? { line: target.line, column: target.column ?? 1 } : undefined, undefined, undefined, false);
        break;
      }
      case 'navigate-forward': {
        const target = history.forward();
        if (target) openFile({ path: target.path, name: target.name }, false, target.line ? { line: target.line, column: target.column ?? 1 } : undefined, undefined, undefined, false);
        break;
      }
      case 'split-left': split('left'); break;
      case 'split-right': split('right'); break;
      case 'split-above': split('above'); break;
      case 'split-below': split('below'); break;
      case 'split-terminal-right': splitTerminal('right'); break;
      case 'split-terminal-below': splitTerminal('below'); break;
      case 'previous-pane': focusAdjacentPane(true); break;
      case 'next-pane': focusAdjacentPane(false); break;
      case 'previous-tab': focusAdjacentTab(true); break;
      case 'next-tab': focusAdjacentTab(false); break;
      case 'zoom-pane': toggleMaximize(); break;
      case 'next-attention': nextAttention(); break;
      case 'terminal-status': if (root) addTab('terminals'); break;
      case 'settings': addTab('settings'); break;
      case 'find':
      case 'rename-symbol':
      case 'format-document':
      case 'quick-fix':
      case 'go-to-definition':
      case 'find-references':
      case 'terminal-find':
      case 'rename-terminal':
      case 'clear-scrollback':
        if (panel) {
          window.dispatchEvent(new CustomEvent('sdedit:panel-action', { detail: { panelId: panel.id, action } }));
        }
        break;
      case 'terminal': case 'search': case 'diff': case 'problems': case 'output':
        if (root) addTab(action);
        break;
    }
  }

  function nextAttention() {
    if (!api) return;
    const panels = api.panels;
    const active = panels.findIndex(panel => panel === api.activePanel);
    const ordered = [...panels.slice(active + 1), ...panels.slice(0, active + 1)];
    const target = ordered.find(panel => attention.getSnapshot().has(panel.id));
    if (target) {
      if (api.hasMaximizedGroup() && target.group !== api.activeGroup) api.exitMaximizedGroup();
      target.api.setActive();
      api.focus();
      attention.set(target.id);
      return;
    }
    // AG-02: 未読通知がなければ待ち時間順の入力待ち／異常端末へ移動する
    const nextWaiting = terminalStatuses.nextWaiting(api.activePanel?.id);
    if (nextWaiting) focusTerminal(nextWaiting.panelId);
  }

  useEffect(() => {
    function keydown(event: KeyboardEvent) {
      if (event.defaultPrevented || event.isComposing) return;
      const mac = /Mac/.test(navigator.platform);
      const paneShortcut = api?.activePanel
        ? matchPaneShortcut(event, mac, getSettings().terminalPaneShortcuts)
        : undefined;
      if (root && matchesAppShortcut(event, 'search', mac) && canHandleKey(event, { terminalIntercept: mac })) {
        event.preventDefault();
        event.stopPropagation();
        addTab('search');
      } else if (matchesAppShortcut(event, 'next-attention', mac) && unread.size && canHandleKey(event, { terminalIntercept: true })) {
        event.preventDefault();
        event.stopPropagation();
        nextAttention();
      } else if (paneShortcut) {
        event.preventDefault();
        event.stopPropagation();
        if (paneShortcut.action === 'split') split(paneShortcut.direction);
        else focusAdjacentPane(paneShortcut.action === 'previous-pane');
      } else if (matchesAppShortcut(event, 'zoom-pane', mac) && api?.activePanel && canHandleKey(event, { terminalIntercept: true })) {
        event.preventDefault();
        event.stopPropagation();
        toggleMaximize();
      } else if (matchesAppShortcut(event, 'toggle-explorer', mac) && toggleSidebar &&
        canHandleKey(event, { terminalIntercept: mac })) {
        event.preventDefault();
        event.stopPropagation();
        toggleSidebar();
      } else if (matchesAppShortcut(event, 'close-tab', mac) && api?.activePanel &&
        canHandleKey(event, { terminalIntercept: false })) {
        event.preventDefault();
        event.stopPropagation();
        void closePanel(api.activePanel.api, api, api.activePanel.params?.file);
      } else if (matchesAppShortcut(event, 'save-all', mac) && root &&
        canHandleKey(event, { terminalIntercept: mac })) {
        event.preventDefault();
        event.stopPropagation();
        runMenuAction('save-all');
      } else if (matchesAppShortcut(event, 'new-file', mac) && root &&
        canHandleKey(event, { terminalIntercept: false })) {
        event.preventDefault();
        event.stopPropagation();
        runMenuAction('new-file');
      } else if (matchesAppShortcut(event, 'save-as', mac) && api?.activePanel?.params?.file &&
        canHandleKey(event, { terminalIntercept: false })) {
        event.preventDefault();
        event.stopPropagation();
        runMenuAction('save-as');
      } else {
        const nav = matchNavigationShortcut(event, mac);
        if (nav && root && canHandleKey(event, { terminalIntercept: false })) {
          event.preventDefault();
          event.stopPropagation();
          runMenuAction(nav === 'back' ? 'navigate-back' : 'navigate-forward');
          return;
        }
        const tabSwitch = matchTabSwitchShortcut(event);
        if (tabSwitch && api?.activePanel && canHandleKey(event, { terminalIntercept: true })) {
          event.preventDefault();
          event.stopPropagation();
          focusAdjacentTab(tabSwitch === 'previous');
        }
      }
    }
    window.addEventListener('keydown', keydown, true);
    return () => window.removeEventListener('keydown', keydown, true);
  });

  return (
    <main>
      <div className="workspace-actions" role="group" aria-label="Workspace actions">
        {root && <>
          <button className="terminal-button" title={shortcutTooltip(labels.terminal, 'terminal', mac)} aria-label={labels.terminal} aria-keyshortcuts={ariaShortcut('terminal', mac)} disabled={!api} onClick={() => addTab('terminal')}><SquareTerminal aria-hidden="true" /><span>{labels.terminal}</span></button>
          <button className="icon-button" title={shortcutTooltip(labels.search, 'search', mac)} aria-label={labels.search} aria-keyshortcuts={ariaShortcut('search', mac)} disabled={!api}
            onClick={() => addTab('search')}><Search aria-hidden="true" /></button>
          <button className="icon-button" title={shortcutTooltip(labels.diff, 'diff', mac)} aria-label={labels.diff} aria-keyshortcuts={ariaShortcut('diff', mac)} disabled={!api}
            onClick={() => addTab('diff')}><FileDiff aria-hidden="true" /></button>
          <button className="icon-button" title={shortcutTooltip(labels.problems, 'problems', mac)} aria-label={labels.problems} aria-keyshortcuts={ariaShortcut('problems', mac)} disabled={!api}
            onClick={() => addTab('problems')}><CircleAlert aria-hidden="true" /></button>
          <button className="icon-button" title={shortcutTooltip(labels.output, 'output', mac)} aria-label={labels.output} aria-keyshortcuts={ariaShortcut('output', mac)} disabled={!api}
            onClick={() => addTab('output')}><ListTree aria-hidden="true" /></button>
          <button className="icon-button attention-button" title={shortcutTooltip(labels['next-attention'], 'next-attention', mac)} aria-label={labels['next-attention']} aria-keyshortcuts={ariaShortcut('next-attention', mac)}
            data-unread={unread.size > 0} disabled={!unread.size} onClick={nextAttention}>
            <BellRing aria-hidden="true" />
          </button>
          <span className="toolbar-divider" aria-hidden="true" />
          <label className="split-control">
            <PanelsTopLeft aria-hidden="true" />
            <select aria-label={labels.splitPane} aria-keyshortcuts={ariaShortcuts(splitShortcutIds, mac)} title={shortcutGroupTooltip(labels.splitPane, splitShortcutIds, mac)} disabled={!hasPanel} value="" onChange={event => split(event.target.value as Direction)}>
              <option value="" disabled>{labels.splitPane}</option>
              <option value="left">{labels.splitLeft}</option>
              <option value="right">{labels.splitRight}</option>
              <option value="above">{labels.splitUp}</option>
              <option value="below">{labels.splitDown}</option>
            </select>
            <ChevronDown aria-hidden="true" />
          </label>
          <button className="icon-button" disabled={!hasPanel} onClick={() => toggleMaximize()}
            title={shortcutTooltip(maximized ? labels.restorePane : labels.maximizePane, 'zoom-pane', mac)} aria-label={maximized ? labels.restorePane : labels.maximizePane} aria-keyshortcuts={ariaShortcut('zoom-pane', mac)}>
            {maximized ? <Minimize2 aria-hidden="true" /> : <Maximize2 aria-hidden="true" />}
          </button>
        </>}
        <button className="settings-button icon-button" title={shortcutTooltip(labels.settings, 'settings', mac)} aria-label={labels.settings} aria-keyshortcuts={ariaShortcut('settings', mac)} disabled={!api} onClick={() => addTab('settings')}>
          <Settings2 aria-hidden="true" />
        </button>
      </div>
      <div className="dock-area" onContextMenu={showTabMenu}>
        <DockviewReact components={components} onReady={onReady} theme={themeAbyss} dndStrategy="pointer" tabComponents={tabComponents} defaultTabComponent={FileTab} />
        {!hasPanel && (
          <section className="empty">
            <div className="empty-icon">{root ? <FileText aria-hidden="true" /> : <FolderOpen aria-hidden="true" />}</div>
            <h1>{root ? labels.openAFileTitle : labels.openAWorkspaceTitle}</h1>
            <p>{root ? labels.openAFileDesc : labels.openAWorkspaceDesc}</p>
            {root ? <button className="button-primary" onClick={openQuickly}><Search aria-hidden="true" /> {labels.quickOpenShort}</button>
              : <button className="button-primary" onClick={chooseFolder} disabled={choosing || !window.__TAURI__}>
                <FolderOpen aria-hidden="true" /> {choosing ? labels.openingFolder : labels['open-folder']}
              </button>}
            {!root && recentFolders && recentFolders.length > 0 && openRecentFolder && window.__TAURI__ && (
              <div className="recent-folders">
                <h2>{labels.recentFolders}</h2>
                <ul>
                  {recentFolders.map(folder => {
                    const name = folder.split(/[/\\]/).filter(Boolean).at(-1) ?? folder;
                    return (
                      <li key={folder}>
                        <button type="button" disabled={choosing} onClick={() => openRecentFolder(folder)} title={folder}>
                          <strong>{name}</strong>
                          <span>{folder}</span>
                        </button>
                      </li>
                    );
                  })}
                </ul>
              </div>
            )}
            {!window.__TAURI__ && <p className="empty-hint">Open the desktop app to access local files.</p>}
          </section>
        )}
      </div>
      {tabContext && <ContextMenu menu={tabContext} dismiss={() => setTabContext(undefined)} />}
    </main>
  );
}

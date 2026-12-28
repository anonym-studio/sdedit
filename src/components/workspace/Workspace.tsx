import { toolTabTitle } from '../../services/toolTabs';
import { adjacentTabIndex, ariaShortcut, ariaShortcuts, canHandleKey, formatShortcut, getEffectiveShortcut, getShortcutRevision, matchesAppShortcut, matchNavigationShortcut, matchPaneShortcut, matchTabSwitchShortcut, matchWorksetShortcut, shortcutGroupTooltip, shortcutTooltip, subscribeShortcuts, type AppCommandId } from '../../services/keybindingService';
import { getDisplayLanguage, useDisplayLanguage } from '../../services/displayLanguage';
import { clearEditorConfigCache } from '../../services/editorConfig';
import { NavigationHistory } from '../../services/navigationHistory';
import { getSettings, subscribeSettings } from '../../services/settings';
import { CommentStore } from '../../services/agentComments';
import { sendRequestEvent, type SendRequest } from '../../services/agentMessage';
import { CommentDialog, SendDialog, commentRequestEvent, type CommentDraft } from './AgentDialogs';
import { BranchDialog } from './BranchDialog';
import type { ProblemSource } from './ProblemsTab';
import type { MarkdownTarget } from '../../services/markdownLinks';
import { invoke, listen } from '../../services/tauriBridge';
import { ChangeSet } from '@codemirror/state';
import { BellRing, ListTree, MessageSquareText, CircleAlert, ChevronDown, FileDiff, FileText, FolderOpen, Maximize2, Minimize2, PanelsTopLeft, Plus, Search, Settings2, SquareTerminal } from 'lucide-react';
import { lazy, Suspense, useEffect, useImperativeHandle, useMemo, useRef, useState, useSyncExternalStore, type ComponentType, type MouseEvent, type Ref } from 'react';
import {
  DockviewDefaultTab, DockviewReact, themeAbyss, type DockviewApi, type DockviewReadyEvent,
  type IDockviewPanel, type IDockviewPanelHeaderProps,
} from 'dockview-react';
import 'dockview-react/dist/styles/dockview.css';
import { ContextMenu, copyText, menuAt, type ContextMenuState } from './ContextMenu';
import { TerminalAttention } from '../../services/terminalAttention';
import { TerminalStatusStore } from '../../services/terminalStatus';
import { WorkspaceOutput } from '../../services/workspaceOutput';
import type { SearchMatch } from './SearchTab';
import type { TerminalLaunch } from './TerminalTab';
import type { EditorParams } from './EditorTab';
import { parentPath } from '../../services/filePaths';
import type { RenamePlan } from '../../services/languageProtocol';
import { readWorkspaceWorksets, workspacePathContains, writeWorkspaceWorksets, type OpenFileTarget, type SavedWorkset } from '../../services/workspaceState';
import {
  adjacentWorksetId,
  nextActiveWorksetAfterRemove,
  nextWorksetName,
  normalizeWorksetName,
  reorderWorksets,
  WorksetVisibility,
} from '../../services/worksetModel';
import { WorkspaceLanguageService, type EditorLanguageService } from '../../services/languageService';
import { clearActiveEditorStatus } from '../../services/statusBarStore';
import { updateWorkspaceMenuContext } from '../../services/menuStateStore';
import { LanguageServerHub, serverLanguage, serverLanguageNames } from '../../services/languageServer';
import { isTypeScriptOrJavaScript } from '../../services/languageProtocol';
import { affectsLanguageProject } from '../../services/workspaceChanges';
import { EditorDocument } from '../../services/editorDocument';
import { readHotExitDraft } from '../../services/hotExit';
import { isImageFile } from '../../services/editorMeta';

const tabComponents = { workspace: FileTab };

type File = { name: string; path: string; external?: boolean; create?: boolean };
type Placement = { reference: DockviewApi['panels'][number]; direction: 'within' | 'right' };
type Direction = 'left' | 'right' | 'above' | 'below';

export type WorkspaceHandle = {
  openFile(file: File, preview?: boolean, location?: { line: number; column: number }): void;
  openFileToSide(file: File): void;
  openTerminalIn(cwd: string): void;
  searchInFolder(includePattern: string): void;
  confirmClose(): Promise<boolean>;
  refreshFiles(paths: Set<string>): void;
  /** 開いているすべてのファイルをディスクと照合する */
  refreshOpenFiles(): void;
  renamePath(oldPath: string, newPath: string): void;
  dirtyFilesUnder(targetPath: string): string[];
  recentFiles(): Array<{ name: string; path: string; relativePath: string }>;
  persistLayout(): void;
  runMenuAction(action: string): void;
  showFileHistory(path: string): void;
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
const registeredDockApis = new Set<DockviewApi>();

async function closePanel(
  api: IDockviewPanelHeaderProps['api'],
  container: DockviewApi,
  file?: EditorDocument,
  allContainers?: Iterable<DockviewApi>,
) {
  if (closingPanels.has(api)) return false;
  closingPanels.add(api);
  try {
    let viewCount = 0;
    if (file) {
      const containers = allContainers
        ? [...allContainers]
        : registeredDockApis.size > 0
          ? [...registeredDockApis]
          : [container];
      for (const dock of containers) {
        viewCount += dock.panels.filter(panel => panel.params?.file === file).length;
      }
    }
    if (file && viewCount <= 1 && !await file.confirmClose()) return false;
    const sessionId = api.getParameters()?.sessionId;
    if (sessionId && !await invoke<boolean>('confirm_terminal_close', { sessionId })) return false;
    const panel = container.getPanel(api.id);
    if (!panel) return false;
    const params = panel.params;
    const history = recentlyClosed.get(container.id) ?? [];
    if (!params?.external && !file?.isNew) history.push({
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
  comments: deferredPanel(async () => (await import('./CommentsTab')).CommentsTab),
  usage: deferredPanel(async () => (await import('./UsageTab')).UsageTab),
  terminals: deferredPanel(async () => (await import('./TerminalStatusTab')).TerminalStatusTab),
  settings: deferredPanel(async () => (await import('./SettingsTab')).SettingsTab),
};

const titles = { terminal: 'Terminal', terminals: 'Terminal Status', settings: 'Settings', search: 'Search', diff: 'Git Changes', problems: 'Problems', output: 'Output', comments: 'Comments', usage: 'Agent Usage' };

/** ツールのタブは表示言語の名前、ほかは既定の名前 */
const tabTitle = (kind: keyof typeof titles) => toolTabTitle(kind, getDisplayLanguage()) ?? titles[kind];

function retitleTool(panel: IDockviewPanel) {
  const title = toolTabTitle(panel.view.contentComponent, getDisplayLanguage());
  if (title && panel.title !== title) panel.api.setTitle(title);
}
const splitShortcutIds = ['split-left', 'split-right', 'split-above', 'split-below'] as const;

type WorksetRuntime = {
  id: string;
  name: string;
  visibility: WorksetVisibility;
  initialSaved?: SavedWorkset;
  startupOrder: number;
};

export function Workspace({ ref, root, filesToOpen, onFilesOpened, toggleSidebar, onRevealInExplorer, openQuickly, chooseFolder, openRecentFolder, removeRecentFolder, recentFolders, choosing, sidebarVisible, sidebarWidth }: {
  ref: Ref<WorkspaceHandle>;
  root?: string;
  openQuickly: () => void;
  chooseFolder: () => void;
  filesToOpen?: OpenFileTarget[];
  onFilesOpened?: (files: OpenFileTarget[]) => void;
  openRecentFolder?: (path: string) => void;
  removeRecentFolder?: (path: string) => void;
  recentFolders?: string[];
  choosing: boolean;
  sidebarVisible: boolean;
  sidebarWidth: number;
  toggleSidebar?: () => void;
  onRevealInExplorer?: (path: string) => void;
}) {
  const labels = useDisplayLanguage();
  const mac = /Mac/.test(navigator.platform);
  useSyncExternalStore(subscribeShortcuts, getShortcutRevision);
  useEffect(() => {
    for (const dock of allApis()) dock.panels.forEach(retitleTool);
  }, [labels]);

  const initialState = useMemo(() => {
    const saved = root ? readWorkspaceWorksets(root, labels.tabGroupPrefix) : undefined;
    if (saved && saved.worksets.length > 0) {
      let bgOrder = 0;
      const list: WorksetRuntime[] = saved.worksets.map(entry => {
        const active = entry.id === saved.activeWorksetId;
        return {
          id: entry.id,
          name: entry.name,
          visibility: new WorksetVisibility(active),
          initialSaved: entry,
          startupOrder: active ? 0 : ++bgOrder,
        };
      });
      return { worksets: list, activeId: saved.activeWorksetId };
    }
    const id = 'ws-1';
    return {
      worksets: [{ id, name: `${labels.tabGroupPrefix} 1`, visibility: new WorksetVisibility(true), startupOrder: 0 }],
      activeId: id,
    };
  }, [root]);

  const [worksets, setWorksets] = useState<WorksetRuntime[]>(() => initialState.worksets);
  const [activeWorksetId, setActiveWorksetId] = useState<string>(() => initialState.activeId);
  const [renamingWorksetId, setRenamingWorksetId] = useState<string>();
  const [renameDraft, setRenameDraft] = useState('');
  const [switcherOpen, setSwitcherOpen] = useState(false);
  const [switcherQuery, setSwitcherQuery] = useState('');
  const [switcherActive, setSwitcherActive] = useState(0);
  const switcherDialogRef = useRef<HTMLDialogElement>(null);
  const renameInputRef = useRef<HTMLInputElement>(null);
  const [apiReadyVersion, setApiReadyVersion] = useState(0);
  const [badgeTick, setBadgeTick] = useState(0);
  const [hasPanel, setHasPanel] = useState(false);
  const [maximized, setMaximized] = useState(false);
  const [tabContext, setTabContext] = useState<ContextMenuState>();

  const worksetsRef = useRef(worksets);
  worksetsRef.current = worksets;
  const activeWorksetIdRef = useRef(activeWorksetId);
  activeWorksetIdRef.current = activeWorksetId;
  const apisRef = useRef(new Map<string, DockviewApi>());
  const disposersRef = useRef(new Map<string, () => void>());
  const restoredWorksetsRef = useRef(new Set<string>());
  const sharedDocumentsRef = useRef(new Map<string, EditorDocument>());
  const worksetSeqRef = useRef(initialState.worksets.length);
  const saveTimerRef = useRef<number | undefined>(undefined);
  const nextId = useRef(0);
  const controlEditorGroups = useRef(new Map<string, string>());
  const sidebarState = useRef({ sidebarVisible, sidebarWidth });
  useEffect(() => { sidebarState.current = { sidebarVisible, sidebarWidth }; }, [sidebarVisible, sidebarWidth]);

  const api = apisRef.current.get(activeWorksetId);
  const activeWorkset = worksets.find(item => item.id === activeWorksetId) ?? worksets[0];

  const attention = useMemo(() => new TerminalAttention(), []);
  const terminalStatuses = useMemo(() => new TerminalStatusStore(), [root]);
  const unread = useSyncExternalStore(attention.subscribe, attention.getSnapshot);
  const statusList = useSyncExternalStore(terminalStatuses.subscribe, terminalStatuses.getSnapshot);
  const output = useMemo(() => new WorkspaceOutput(), []);
  const history = useMemo(() => new NavigationHistory(), [root]);
  const comments = useMemo(() => root ? new CommentStore(root) : undefined, [root]);
  const [sendRequest, setSendRequest] = useState<SendRequest>();
  const [branchesOpen, setBranchesOpen] = useState(false);
  const [commentDraft, setCommentDraft] = useState<CommentDraft>();
  useEffect(() => {
    const onSend = (event: Event) => setSendRequest((event as CustomEvent<SendRequest>).detail);
    const onComment = (event: Event) => setCommentDraft((event as CustomEvent<CommentDraft>).detail);
    window.addEventListener(sendRequestEvent, onSend);
    window.addEventListener(commentRequestEvent, onComment);
    return () => {
      window.removeEventListener(sendRequestEvent, onSend);
      window.removeEventListener(commentRequestEvent, onComment);
    };
  }, []);
  useEffect(() => {
    if (root) output.append('system', 'System', `Opened workspace: ${root}\n`);
    return () => output.dispose();
  }, [output, root]);

  function allApis(): DockviewApi[] {
    const list: DockviewApi[] = [];
    for (const item of worksetsRef.current) {
      const dock = apisRef.current.get(item.id);
      if (dock) list.push(dock);
    }
    return list;
  }

  function activeApi(): DockviewApi | undefined {
    return apisRef.current.get(activeWorksetIdRef.current);
  }

  function findPanelOwner(predicate: (panel: DockviewApi['panels'][number]) => boolean) {
    for (const item of worksetsRef.current) {
      const dock = apisRef.current.get(item.id);
      if (!dock) continue;
      const panel = dock.panels.find(predicate);
      if (panel) return { workset: item, api: dock, panel };
    }
    return undefined;
  }

  function openDocuments() {
    const files = new Set<EditorDocument>();
    for (const dock of allApis()) {
      for (const panel of dock.panels) {
        if (panel.params?.file) files.add(panel.params.file);
      }
    }
    return files;
  }

  const editorDocuments = useRef<() => Iterable<EditorDocument>>(() => []);
  const languageService = useMemo(() =>
    root ? new WorkspaceLanguageService(root, () => editorDocuments.current()) : undefined, [root]);
  useEffect(() => { editorDocuments.current = () => [...openDocuments()].filter(document => !document.external); }, [apiReadyVersion, worksets]);
  useEffect(() => () => languageService?.dispose(), [languageService]);

  // LS2: 言語サーバー。設定と、開いているファイルをバックエンドに伝える
  const languageServers = useMemo(() => root ? new LanguageServerHub(root) : undefined, [root]);
  useEffect(() => {
    if (!root || !languageServers || !window.__TAURI__) return;
    let sent = '';
    const configure = () => {
      const settings = getSettings().languageServers;
      if (JSON.stringify(settings) === sent) return;
      sent = JSON.stringify(settings);
      void invoke('lsp_configure', { settings }).catch(() => undefined);
    };
    configure();
    const stopSettings = subscribeSettings(configure);
    const states = new Map<string, string>();
    const stopStatus = languageServers.subscribe(() => {
      for (const service of Object.values(languageServers.services)) {
        const { state, program, message } = service.status;
        if (states.get(service.language) === state) continue;
        states.set(service.language, state);
        if (state === 'stopped' && !program) continue;
        const labels = getDisplayLanguage();
        const remedy = state === 'unavailable' ? labels[`server-install-${service.language}`]
          : state === 'untrusted' ? labels.languageServerAllow : undefined;
        output.append('language-servers', labels.languageServersSection,
          [`${serverLanguageNames[service.language]}: ${labels[`server-${state}`]}`, program, message, remedy].filter(Boolean).join(' — ') + '\n');
      }
    });
    const disconnect = languageServers.connect(root, (language, text) =>
      output.append('language-servers', getDisplayLanguage().languageServersSection, `${serverLanguageNames[language]}: ${text}\n`));
    return () => { stopSettings(); stopStatus(); disconnect(); };
  }, [root, languageServers]);
  const syncLanguageServers = () => { if (window.__TAURI__) languageServers?.setDocuments(openDocuments()); };
  useEffect(syncLanguageServers, [apiReadyVersion, badgeTick, worksets, languageServers]);
  const problemSource = useMemo<ProblemSource | undefined>(() => languageService && languageServers && {
    subscribe: listener => {
      const stops = [languageService.subscribe(listener), languageServers.subscribe(listener)];
      return () => { for (const stop of stops) stop(); };
    },
    getRevision: () => languageService.getRevision() + languageServers.getAnalysisRevision(),
    problems: async () => {
      const servers = languageServers.problems();
      try {
        const own = await languageService.problems();
        return { problems: [...own.problems.map(problem => ({ language: 'TS/JS', ...problem })), ...servers], limited: own.limited };
      } catch (error) {
        if (!servers.length) throw error;
        return { problems: servers, limited: true };
      }
    },
    absolutePath: relative => languageService.absolutePath(relative),
  }, [languageService, languageServers]);

  useEffect(() => {
    const docs = [...openDocuments()];
    const unsubs = docs.map(doc => doc.subscribe(() => setBadgeTick(n => n + 1)));
    return () => {
      for (const unsub of unsubs) unsub();
    };
  }, [apiReadyVersion, badgeTick, worksets]);

  useEffect(() => {
    return () => {
      window.clearTimeout(saveTimerRef.current);
      for (const dispose of disposersRef.current.values()) dispose();
      disposersRef.current.clear();
      for (const dock of apisRef.current.values()) {
        registeredDockApis.delete(dock);
        recentlyClosed.delete(dock.id);
      }
      apisRef.current.clear();
    };
  }, []);

  useEffect(() => {
    for (const item of worksets) {
      item.visibility.setVisible(item.id === activeWorksetId);
    }
    const currentApi = apisRef.current.get(activeWorksetId);
    setHasPanel(Boolean(currentApi?.activePanel));
    setMaximized(Boolean(currentApi?.hasMaximizedGroup()));
    if (!currentApi?.activePanel || currentApi.activePanel.view.contentComponent !== 'editor') {
      clearActiveEditorStatus();
    }
    const activePanel = currentApi?.activePanel;
    const activeFilePath: string | undefined = activePanel?.params?.file?.path ?? activePanel?.params?.path;
    const isEditor = Boolean(activePanel?.view.contentComponent === 'editor' && activePanel?.params?.file);
    const activeName: string = activePanel?.params?.name ?? activeFilePath ?? '';
    updateWorkspaceMenuContext({
      hasPanel: Boolean(activePanel),
      hasEditor: isEditor,
      hasActiveFile: Boolean(activeFilePath),
      hasLanguageService: Boolean(isEditor && !activePanel?.params?.external && languageService
        && (isTypeScriptOrJavaScript(activeName) || serverLanguage(activeName))),
      hasTerminal: activePanel?.view.contentComponent === 'terminal',
      canCloseWorkset: worksets.length > 1,
    });
    persistLayout();
  }, [activeWorksetId, worksets, apiReadyVersion, badgeTick, languageService]);

  useEffect(() => {
    if (switcherOpen) {
      setSwitcherQuery('');
      setSwitcherActive(0);
      switcherDialogRef.current?.showModal();
    } else if (switcherDialogRef.current?.open) {
      switcherDialogRef.current.close();
    }
  }, [switcherOpen]);

  useEffect(() => {
    if (renamingWorksetId) {
      requestAnimationFrame(() => {
        renameInputRef.current?.focus();
        renameInputRef.current?.select();
      });
    }
  }, [renamingWorksetId]);

  function focusTerminal(panelId: string) {
    const owner = findPanelOwner(panel => panel.id === panelId);
    if (!owner) return;
    if (owner.workset.id !== activeWorksetIdRef.current) {
      setActiveWorksetId(owner.workset.id);
    }
    if (owner.api.hasMaximizedGroup() && owner.panel.group !== owner.api.activeGroup) {
      owner.api.exitMaximizedGroup();
    }
    owner.panel.api.setActive();
    owner.api.focus();
  }

  function panelParams(
    kind: string,
    cwd = root,
    workset: WorksetRuntime | undefined = worksetsRef.current.find(w => w.id === activeWorksetIdRef.current),
    startupDelayMs = 0,
  ) {
    switch (kind) {
      case 'terminal': return {
        cwd, root, output, attention, statuses: terminalStatuses, fallbackToRoot: cwd !== root,
        persistLayout, openSource: openMatch, worksetVisibility: workset?.visibility, startupDelayMs,
        splitSelf: (direction: 'right' | 'below') => splitTerminal(direction),
        closeSelf: () => {
          const currentApi = activeApi();
          const activePanel = currentApi?.activePanel;
          if (currentApi && activePanel) void closePanel(activePanel.api, currentApi, activePanel.params?.file, allApis());
        },
      };
      case 'terminals': return { statuses: terminalStatuses, focusTerminal };
      case 'search': return { openMatch, openMatchToSide, applyReplacements: (files: RenamePlan['files']) => applyWorkspaceEdits(files, languageService?.getRevision()) };
      case 'diff': return { root, openSource: openMatch };
      case 'problems': return { service: problemSource, openSource: openMatch, openSourceToSide: openMatchToSide };
      case 'output': return { output };
      case 'usage': return { openSettings: () => addTab('settings') };
      case 'comments': return {
        root, store: comments, openSource: openMatch,
        absolutePath: (relative: string) => languageService?.absolutePath(relative) ?? relative,
        openContent: (path: string) => [...openDocuments()].find(document => document.path === path && document.getSnapshot().loaded)?.getSnapshot().content,
      };
    }
  }

  function editorParams(
    file: File,
    document: EditorDocument,
    preview = false,
    location?: { line: number; column: number },
    workset: WorksetRuntime | undefined = worksetsRef.current.find(w => w.id === activeWorksetIdRef.current),
  ) {
    const external = document.external;
    // 名前の変更で言語が変わるため、表示や適用のたびに選ぶ
    const serviceFor = (name: string) => external ? undefined
      : isTypeScriptOrJavaScript(name) ? languageService : languageServers?.forFile(name);
    return {
      path: file.path, name: file.name, root: external ? undefined : root, file: document, preview, location,
      serviceFor, external,
      comments: external ? undefined : comments,
      showCommit: root && !external ? (hash: string) => showHistory({ hash }) : undefined,
      openHistory: () => showHistory({ path: file.path }),
      openSource: openMatch, worksetVisibility: workset?.visibility, openPath: openMarkdownTarget,
      splitRight: () => split('right'),
      openDiff: root && !external ? () => addTab('diff') : undefined,
      applyRename: (plan: RenamePlan, revision: number) => applyWorkspaceEdits(plan.files, revision, serviceFor(document.path)),
    };
  }

  function persistLayout() {
    if (!root) return;
    const list = worksetsRef.current;
    if (list.length === 0 || !list.some(item => restoredWorksetsRef.current.has(item.id))) return;
    const sidebar = sidebarState.current;
    writeWorkspaceWorksets({
      root,
      sidebarVisible: sidebar.sidebarVisible,
      sidebarWidth: sidebar.sidebarWidth,
      activeWorksetId: activeWorksetIdRef.current,
      worksets: list.map(item => ({
        id: item.id,
        name: item.name,
        api: apisRef.current.get(item.id),
        fallback: item.initialSaved,
      })),
    });
  }

  function queueSave() {
    window.clearTimeout(saveTimerRef.current);
    saveTimerRef.current = window.setTimeout(persistLayout, 180);
  }

  useEffect(() => {
    const onPageHide = () => persistLayout();
    window.addEventListener('pagehide', onPageHide);
    return () => window.removeEventListener('pagehide', onPageHide);
  }, [root]);

  useEffect(() => { persistLayout(); }, [sidebarVisible, sidebarWidth]);

  function onWorksetReady(workset: WorksetRuntime, event: DockviewReadyEvent) {
    const dockApi = event.api;
    const prevDispose = disposersRef.current.get(workset.id);
    if (prevDispose) prevDispose();
    apisRef.current.set(workset.id, dockApi);
    registeredDockApis.add(dockApi);
    // 保存した配置の名前は、保存した時の言語になっているため付け直す
    dockApi.onDidAddPanel(retitleTool);
    dockApi.panels.forEach(retitleTool);

    const saved = workset.initialSaved;
    if (root && saved?.dockviewLayout && !dockApi.panels.length && !restoredWorksetsRef.current.has(workset.id)) {
      try {
        const layout = structuredClone(saved.dockviewLayout);
        if (Object.keys(layout.panels).length !== saved.tabs.length || new Set(saved.tabs.map(tab => tab.id)).size !== saved.tabs.length) {
          throw new Error('Invalid workset layout.');
        }
        const delayMs = workset.startupOrder * 150;
        for (const tab of saved.tabs) {
          const state = layout.panels[tab.id];
          if (!Object.hasOwn(layout.panels, tab.id) || state.contentComponent !== tab.kind || (tab.kind !== 'editor' && !Object.hasOwn(titles, tab.kind))) {
            throw new Error('Invalid workset layout.');
          }
          if (tab.kind === 'editor') {
            const path = tab.filePath;
            if (!path || !workspacePathContains(root, path)) throw new Error('Invalid editor path.');
            if (isImageFile(path)) {
              state.params = { path, name: tab.title, root };
            } else {
              const untitled = tab.isUntitled === true || readHotExitDraft(path)?.untitled === true;
              const existingDoc = sharedDocumentsRef.current.get(path)
                ?? findPanelOwner(panel => panel.params?.path === path)?.panel.params?.file;
              const document = existingDoc ?? new EditorDocument(path, untitled);
              sharedDocumentsRef.current.set(path, document);
              state.params = editorParams({ path, name: tab.title }, document, false, undefined, workset);
            }
          } else {
            const cwd = tab.initialCwd && workspacePathContains(root, tab.initialCwd) ? tab.initialCwd : root;
            state.params = {
              ...panelParams(tab.kind, cwd, workset, delayMs),
              ...(tab.kind === 'terminal' ? { customTitle: tab.customTitle, terminalColor: tab.terminalColor } : {}),
            };
          }
          state.params = { ...state.params, pinned: tab.isPinned === true };
          state.tabComponent = 'workspace';
          const id = Number(tab.id);
          if (Number.isSafeInteger(id) && id < Number.MAX_SAFE_INTEGER) nextId.current = Math.max(nextId.current, id);
        }
        dockApi.fromJSON(layout);
      } catch {
        dockApi.clear();
      }
    }
    restoredWorksetsRef.current.add(workset.id);

    const activeSub = dockApi.onDidActivePanelChange(() => {
      if (workset.id === activeWorksetIdRef.current) {
        setHasPanel(Boolean(dockApi.activePanel));
        if (!dockApi.activePanel || dockApi.activePanel.view.contentComponent !== 'editor') clearActiveEditorStatus();
      }
      setBadgeTick(n => n + 1);
      queueSave();
    });
    const layoutSub = dockApi.onDidLayoutChange(() => {
      if (workset.id === activeWorksetIdRef.current) {
        setHasPanel(Boolean(dockApi.activePanel));
      }
      setBadgeTick(n => n + 1);
      queueSave();
    });
    const zoomSub = dockApi.onDidMaximizedGroupChange(() => {
      if (workset.id === activeWorksetIdRef.current) {
        setMaximized(dockApi.hasMaximizedGroup());
      }
    });
    disposersRef.current.set(workset.id, () => {
      activeSub.dispose();
      layoutSub.dispose();
      zoomSub.dispose();
    });

    if (workset.id === activeWorksetIdRef.current) {
      setHasPanel(Boolean(dockApi.activePanel));
      setMaximized(dockApi.hasMaximizedGroup());
    }
    setApiReadyVersion(v => v + 1);
  }

  function createWorkset() {
    if (!root) return;
    worksetSeqRef.current += 1;
    const id = `ws-${worksetSeqRef.current}`;
    const name = nextWorksetName(worksetsRef.current.map(item => item.name), labels.tabGroupPrefix);
    const created: WorksetRuntime = {
      id,
      name,
      visibility: new WorksetVisibility(true),
      startupOrder: 0,
    };
    setWorksets(current => [...current, created]);
    setActiveWorksetId(id);
    setRenamingWorksetId(id);
    setRenameDraft(name);
  }

  function beginRenameWorkset(id = activeWorksetIdRef.current) {
    const target = worksetsRef.current.find(item => item.id === id);
    if (!target) return;
    setRenamingWorksetId(target.id);
    setRenameDraft(target.name);
  }

  function commitRenameWorkset(id: string, raw: string) {
    setWorksets(current => current.map(item => (
      item.id === id ? { ...item, name: normalizeWorksetName(raw, item.name) } : item
    )));
    setRenamingWorksetId(undefined);
    queueSave();
  }

  function moveWorkset(id: string, direction: 'left' | 'right') {
    setWorksets(current => reorderWorksets(current, id, direction));
    queueSave();
  }

  async function closeWorkset(id = activeWorksetIdRef.current) {
    const list = worksetsRef.current;
    if (list.length <= 1) return;
    const target = list.find(item => item.id === id);
    if (!target) return;
    const targetApi = apisRef.current.get(id);
    const panels = targetApi ? [...targetApi.panels] : [];
    if (panels.length > 0) {
      const pinnedCount = panels.filter(panel => (panel.api.getParameters()?.pinned ?? panel.params?.pinned) === true).length;
      if (window.__TAURI__) {
        const confirmed = await invoke<boolean>('confirm_workset_close', {
          name: target.name,
          tabCount: panels.length,
          pinnedCount,
        });
        if (!confirmed) return;
      }
      for (const panel of panels) {
        if (targetApi && targetApi.getPanel(panel.id)) {
          if (!await closePanel(panel.api, targetApi, panel.params?.file, allApis())) return;
        }
      }
    }
    const nextActive = nextActiveWorksetAfterRemove(worksetsRef.current, id, activeWorksetIdRef.current);
    disposersRef.current.get(id)?.();
    disposersRef.current.delete(id);
    if (targetApi) {
      registeredDockApis.delete(targetApi);
      recentlyClosed.delete(targetApi.id);
    }
    apisRef.current.delete(id);
    restoredWorksetsRef.current.delete(id);
    setWorksets(current => current.filter(item => item.id !== id));
    if (nextActive) setActiveWorksetId(nextActive);
    queueSave();
  }

  function addTab(kind: keyof typeof titles) {
    const currentApi = activeApi();
    if (!currentApi) return;
    if (kind === 'problems' && !languageService) return;
    if (kind !== 'terminal') {
      const existing = currentApi.panels.find(panel => panel.view.contentComponent === kind);
      if (existing) {
        existing.api.setActive();
        currentApi.focus();
        return;
      }
    }
    currentApi.addPanel({
      tabComponent: 'workspace', id: String(++nextId.current), component: kind, title: tabTitle(kind),
      params: panelParams(kind),
      renderer: kind === 'settings' ? undefined : 'always',
    });
    if (kind !== 'settings') currentApi.focus();
  }

  useEffect(() => {
    if (!root || !window.__TAURI__) return;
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
          // 要求元の端末があるグループで開き、表示中のグループは切り替えない
          const owner = findPanelOwner(panel => panel.view.contentComponent === 'terminal'
            && panel.params?.sessionId === payload.pane);
          if (!owner) return;
          const { api: targetApi, panel: terminal, workset: targetWorkset } = owner;
          if (targetApi.hasMaximizedGroup()) targetApi.exitMaximizedGroup();
          const groupId = controlEditorGroups.current.get(terminal.group.id);
          const group = groupId ? targetApi.getGroup(groupId) : undefined;
          const reference = group?.panels.find(panel => panel.view.contentComponent === 'editor');
          const terminalBounds = terminal.group.element.getBoundingClientRect();
          const editorBounds = reference?.group.element.getBoundingClientRect();
          const adjacent = editorBounds && Math.abs(terminalBounds.right - editorBounds.left) <= 2
            && terminalBounds.top < editorBounds.bottom && editorBounds.top < terminalBounds.bottom;
          const file = { path: payload.path, name: payload.path.split(/[/\\]/).at(-1) ?? payload.path };
          const editor = openFile(file, false, { line: payload.line, column: payload.column }, undefined,
            reference && adjacent ? { reference, direction: 'within' } : { reference: terminal, direction: 'right' },
            true, targetApi, targetWorkset);
          if (editor) controlEditorGroups.current.set(terminal.group.id, editor.group.id);
        } else {
          const owner = findPanelOwner(panel => panel.view.contentComponent === 'terminal'
            && panel.params?.sessionId === payload.pane);
          if (!owner) return;
          const { api: targetApi, panel: parent, workset: targetWorkset } = owner;
          if (targetApi.hasMaximizedGroup()) targetApi.exitMaximizedGroup();
          targetApi.addPanel({
            tabComponent: 'workspace', id: String(++nextId.current), component: 'terminal', title: titles.terminal, renderer: 'always',
            position: { referencePanel: parent.id, direction: payload.direction },
            params: {
              ...panelParams('terminal', payload.cwd, targetWorkset),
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
  }, [root]);

  // RL-17: コマンドラインで指定されたファイルは、レイアウトの準備ができてから開く
  useEffect(() => {
    if (!filesToOpen?.length || !activeApi()) return;
    const files = filesToOpen;
    onFilesOpened?.(files);
    void (async () => {
      for (const { path, line, column, create } of files) {
        const external = !(root && workspacePathContains(root, path));
        // 許可できない場合は、タブに読み込みのエラーが表示される
        if (external) await invoke('allow_external_file', { path }).catch(() => undefined);
        openFile({ path, name: path.split(/[/\\]/).at(-1) ?? path, external, create }, false, line ? { line, column: column ?? 1 } : undefined);
      }
    })();
  }, [filesToOpen, apiReadyVersion]);

  // CL3: フォルダー外のファイルは、タブがすべて閉じたら許可を取り消す
  const externalPaths = useRef(new Set<string>());
  useEffect(() => {
    const open = new Set<string>(allApis().flatMap(dock => dock.panels)
      .filter(panel => panel.params?.external).map(panel => panel.params!.path as string));
    for (const path of externalPaths.current) {
      if (!open.has(path) && !filesToOpen?.some(file => file.path === path)) {
        void invoke('release_external_file', { path }).catch(() => undefined);
      }
    }
    externalPaths.current = open;
  }, [badgeTick, apiReadyVersion]);

  // フォルダー外のファイルは監視の対象外のため、定期的に読み直して外部の変更を反映する
  useEffect(() => {
    const timer = window.setInterval(() => {
      for (const document of openDocuments()) {
        if (document.external) void document.refresh();
      }
    }, 2000);
    return () => window.clearInterval(timer);
  }, []);

  // MD3: プレビューの相対リンク。ファイルはタブで開き、フォルダーは Explorer で選ぶ
  async function openMarkdownTarget({ path, anchor }: MarkdownTarget) {
    if (path === root) return true;
    const entries = await invoke<{ path: string; isDirectory: boolean }[]>('fs_read_dir', { path: parentPath(path), showHidden: true })
      .catch(() => []);
    const entry = entries.find(item => item.path === path);
    if (!entry) return false;
    if (entry.isDirectory) onRevealInExplorer?.(path);
    else {
      const panel = openFile({ path, name: path.split(/[/\\]/).at(-1) ?? path });
      if (anchor) panel?.api.updateParameters({ anchor: { id: anchor, seq: performance.now() } });
    }
    return true;
  }

  function openMatch({ path, relativePath, line, column, external }: Pick<SearchMatch, 'path' | 'relativePath' | 'line' | 'column'> & { external?: boolean }) {
    openFile({ path, name: relativePath.split(/[/\\]/).at(-1) ?? relativePath, external }, false, { line, column });
  }

  function openMatchToSide({ path, relativePath, line, column }: Pick<SearchMatch, 'path' | 'relativePath' | 'line' | 'column'>) {
    const currentApi = activeApi();
    const active = currentApi?.activePanel;
    openFile(
      { path, name: relativePath.split(/[/\\]/).at(-1) ?? relativePath },
      false,
      { line, column },
      undefined,
      active ? { reference: active, direction: 'right' } : undefined,
    );
  }

  function relativeToRoot(filePath: string) {
    if (!root) return filePath;
    const prefix = root.replace(/[/\\]+$/, '');
    if (filePath.startsWith(prefix + '/') || filePath.startsWith(prefix + '\\')) {
      return filePath.slice(prefix.length + 1);
    }
    return filePath;
  }

  function openFile(
    file: File,
    preview = false,
    location?: { line: number; column: number },
    prepared?: EditorDocument,
    placement?: Placement,
    recordHistory = true,
    targetApi: DockviewApi | undefined = activeApi(),
    targetWorkset: WorksetRuntime | undefined = worksetsRef.current.find(w => w.id === activeWorksetIdRef.current),
  ) {
    if (!targetApi) return;
    // フォルダー外と未作成のファイルは、履歴から開き直せないため記録しない
    if (recordHistory && !file.external && !file.create) {
      history.push({
        path: file.path,
        name: file.name,
        relativePath: relativeToRoot(file.path),
        line: location?.line,
        column: location?.column,
      });
    }
    const active = placement?.reference ?? targetApi.activePanel;
    const group = placement?.direction === 'right' ? undefined : placement?.reference.group ?? targetApi.activeGroup;
    const existing = targetApi.panels.find(panel => panel.group === group && panel.params?.path === file.path);
    if (existing) {
      if (!preview) existing.api.updateParameters({ preview: false });
      if (location) existing.api.updateParameters({ location });
      existing.api.setActive();
      return existing;
    }
    const previousPreview = preview ? group?.panels.find(panel =>
      panel.params?.preview && !panel.params.file?.getSnapshot().dirty) : undefined;
    // 全グループを通して同じファイルの EditorDocument を共有する
    const sharedDoc = findPanelOwner(panel => panel.params?.path === file.path)?.panel.params?.file
      ?? prepared
      ?? new EditorDocument(file.path, false, { external: file.external, create: file.create });
    const params = isImageFile(file.name)
      ? { path: file.path, name: file.name, root: file.external ? undefined : root, preview, external: file.external }
      : editorParams(file, sharedDoc, preview, location, targetWorkset);
    const newPanel = targetApi.addPanel({
      tabComponent: 'workspace', id: String(++nextId.current), component: 'editor', title: file.name,
      params, renderer: 'always',
      position: active ? { referencePanel: active.id, direction: placement?.direction ?? 'within' } : undefined,
    });
    previousPreview?.api.close();
    return newPanel;
  }

  async function applyWorkspaceEdits(files: RenamePlan['files'], revision?: number, service: EditorLanguageService | undefined = languageService) {
    const currentApi = activeApi();
    if (!currentApi || !service || service.getRevision() !== revision) {
      throw new Error('The project changed. Preview the edits again.');
    }
    const byPath = new Map([...openDocuments()].map(document => [document.path, document]));
    const edits = await Promise.all(files.map(async file => {
      const path = service.absolutePath(file.relativePath);
      if (!root || !workspacePathContains(root, path)) throw new Error('An edit targets a file outside the workspace.');
      const document = byPath.get(path) ?? new EditorDocument(path);
      await document.ready;
      if (document.getSnapshot().readOnly) throw new Error(`${file.relativePath} is read-only and cannot be edited.`);
      if (!document.canApply(file.expected) || !await document.matchesDisk()) {
        throw new Error(`The contents of ${file.relativePath} changed. Preview the edits again.`);
      }
      return { file, document, changes: ChangeSet.of(file.edits, file.expected.length) };
    }));

    const current = new Map([...openDocuments()].map(document => [document.path, document]));
    if (service.getRevision() !== revision || edits.some(({ file, document }) =>
      current.get(document.path) !== byPath.get(document.path) || !document.canApply(file.expected))) {
      throw new Error('The project changed. Preview the edits again.');
    }

    for (const { document, changes } of edits) document.applyChanges(changes);
    service.changed();
    const origin = currentApi.activePanel;
    for (const { file, document } of edits) {
      const owner = findPanelOwner(panel => panel.params?.file === document);
      if (owner) owner.panel.api.updateParameters({ preview: false });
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
      if (discardedUntitled.size) {
        for (const dock of allApis()) {
          for (const panel of [...dock.panels]) {
            if (panel.params?.file && discardedUntitled.has(panel.params.file)) {
              panel.api.close();
            }
          }
        }
      }
      return true;
    },
    refreshOpenFiles() {
      for (const file of openDocuments()) void file.refresh();
    },
    refreshFiles(paths) {
      if ([...paths].some(path => path.endsWith('/.editorconfig') || path.endsWith('\\.editorconfig') || path === root)) {
        clearEditorConfigCache();
      }
      if (root && affectsLanguageProject(root, paths)) languageService?.invalidate();
      languageServers?.filesChanged(paths);
      for (const file of openDocuments()) {
        const parent = parentPath(file.path);
        if (paths.has(file.path) || paths.has(parent) || [...paths].some(path =>
          file.path.startsWith(path + '/') || file.path.startsWith(path + '\\'))) {
          void file.refresh();
        }
      }
    },
    renamePath(oldPath, newPath) {
      if (oldPath === newPath) return;
      history.renamePath(oldPath, newPath);
      const renamedDocuments = new Set<EditorDocument>();
      for (const dock of allApis()) {
        for (const panel of dock.panels) {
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
      }
      if (renamedDocuments.size) {
        syncLanguageServers();
        persistLayout();
      }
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
    openFileToSide(file: File) {
      const currentApi = activeApi();
      const active = currentApi?.activePanel;
      openFile(file, false, undefined, undefined, active ? { reference: active, direction: 'right' } : undefined);
    },
    openTerminalIn(cwd: string) {
      const currentApi = activeApi();
      if (!currentApi || !root) return;
      const safeCwd = workspacePathContains(root, cwd) ? cwd : root;
      currentApi.addPanel({
        tabComponent: 'workspace',
        id: String(++nextId.current),
        component: 'terminal',
        title: titles.terminal,
        params: panelParams('terminal', safeCwd),
        renderer: 'always',
      });
      currentApi.focus();
    },
    searchInFolder(includePattern: string) {
      const currentApi = activeApi();
      if (!currentApi || !root) return;
      const existing = currentApi.panels.find(panel => panel.view.contentComponent === 'search');
      if (existing) {
        existing.api.updateParameters({ initialInclude: includePattern });
        existing.api.setActive();
        currentApi.focus();
        return;
      }
      currentApi.addPanel({
        tabComponent: 'workspace',
        id: String(++nextId.current),
        component: 'search',
        title: tabTitle('search'),
        params: { ...panelParams('search'), initialInclude: includePattern },
        renderer: 'always',
      });
      currentApi.focus();
    },
    persistLayout,
    runMenuAction,
    showFileHistory: path => showHistory({ path }),
  }), [apiReadyVersion, activeWorksetId, worksets]);

  // GH1: 履歴を、ファイルまたはコミットを指定して開く
  function showHistory(target: { path?: string; hash?: string }) {
    addTab('diff');
    const relativePath = target.path && root ? target.path.slice(root.replace(/[/\\]+$/, '').length + 1) : undefined;
    activeApi()?.panels.find(panel => panel.view.contentComponent === 'diff')
      ?.api.updateParameters({ history: { ...target, relativePath, seq: ++nextId.current } });
  }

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
        tabComponent: 'workspace', id: String(++nextId.current), component: kind, title: tabTitle(kind),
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

  function movePanelToWorkset(panel: DockviewApi['panels'][number], targetWorkset: WorksetRuntime) {
    const targetApi = apisRef.current.get(targetWorkset.id);
    if (!targetApi) return;
    const kind = panel.view.contentComponent;
    if (kind === 'terminal') return;
    const pinned = (panel.api.getParameters()?.pinned ?? panel.params?.pinned) === true;
    if (kind === 'editor') {
      const path: string | undefined = panel.params?.file?.path ?? panel.params?.path;
      if (!path) return;
      const name: string = panel.params?.name ?? path.split(/[/\\]/).at(-1) ?? 'Editor';
      const lastLocation = panel.api.getParameters()?.lastLocation ?? panel.params?.location;
      const moved = openFile(
        { path, name },
        false,
        lastLocation,
        panel.params?.file,
        undefined,
        false,
        targetApi,
        targetWorkset,
      );
      moved?.api.updateParameters({ pinned, preview: false });
      panel.api.close();
      persistLayout();
      return;
    }
    if (Object.hasOwn(titles, kind)) {
      const existing = targetApi.panels.find(item => item.view.contentComponent === kind);
      if (existing) {
        if (pinned) existing.api.updateParameters({ pinned: true });
        existing.api.setActive();
      } else {
        targetApi.addPanel({
          tabComponent: 'workspace',
          id: String(++nextId.current),
          component: kind,
          title: tabTitle(kind as keyof typeof titles),
          params: { ...panelParams(kind, root, targetWorkset), pinned },
          renderer: kind === 'settings' ? undefined : 'always',
        });
      }
      panel.api.close();
      persistLayout();
    }
  }

  function showTabMenu(event: MouseEvent<HTMLDivElement>) {
    const currentApi = activeApi();
    if (!currentApi) return;
    const target = event.target;
    if (!(target instanceof HTMLElement)) return;
    const tabElement = target.closest<HTMLElement>('.dv-tab');
    if (!tabElement) return;
    const panelId = tabElement.querySelector<HTMLElement>('[data-panel-id]')?.dataset.panelId;
    if (!panelId) return;
    const panel = currentApi.getPanel(panelId);
    if (!panel) return;
    const panels = panel.group.panels;
    const index = panels.indexOf(panel);
    const pinned = (panel.api.getParameters()?.pinned ?? panel.params?.pinned) === true;
    const groupMaximized = currentApi.hasMaximizedGroup();
    const hasClosed = (recentlyClosed.get(currentApi.id)?.length ?? 0) > 0;
    const filePath: string | undefined = panel.params?.file?.path ?? panel.params?.path;
    const isFileTab = Boolean(filePath);
    const isTerminalTab = panel.view.contentComponent === 'terminal';
    const revealLabel = /Mac/.test(navigator.platform)
      ? labels.revealInFinder
      : /Windows/.test(navigator.userAgent)
        ? labels.revealInExplorer
        : labels.revealInFileManager;
    const savedTabs = panels.filter(tab => !tab.params?.file?.getSnapshot().dirty);
    const currentColor = (panel.api.getParameters()?.terminalColor ?? panel.params?.terminalColor ?? 'default') as string;
    const colorOptions: Array<[string, string]> = [
      ['default', labels.colorDefault],
      ['blue', labels.colorBlue],
      ['green', labels.colorGreen],
      ['amber', labels.colorAmber],
      ['rose', labels.colorRose],
      ['purple', labels.colorPurple],
    ];
    const keyFor = (id: AppCommandId) => formatShortcut(getEffectiveShortcut(id, mac), mac) ?? undefined;
    const otherWorksets = worksetsRef.current.filter(item => item.id !== activeWorksetIdRef.current);
    setTabContext(menuAt(event, [
      { id: 'split-left', label: labels.splitLeft, shortcut: keyFor('split-left'), run: () => split('left', panel) },
      { id: 'split-right', label: labels['split-right'], shortcut: keyFor('split-right'), run: () => split('right', panel) },
      { id: 'split-above', label: labels.splitUp, shortcut: keyFor('split-above'), run: () => split('above', panel) },
      { id: 'split-below', label: labels['split-below'], shortcut: keyFor('split-below'), run: () => split('below', panel) },
      { id: 'toggle-maximize', label: groupMaximized ? labels.restorePane : labels.maximizePane, shortcut: keyFor('zoom-pane'), run: () => toggleMaximize(panel) },
      ...(isTerminalTab
        ? [{ id: 'move-to-group-unsupported', label: labels.moveTabToGroupTerminalUnsupported, disabled: true, run: () => undefined }]
        : [{
          type: 'submenu' as const,
          id: 'move-to-group',
          label: labels.moveTabToGroup,
          disabled: otherWorksets.length === 0,
          items: otherWorksets.map(target => ({
            id: `move-to-group-${target.id}`,
            label: target.name,
            run: () => movePanelToWorkset(panel, target),
          })),
        }]),
      ...(isTerminalTab ? [
        { type: 'separator' as const, id: 'sep-terminal-tab' },
        { id: 'rename-terminal', label: labels.renameTerminal, run: () => {
          panel.api.setActive();
          window.dispatchEvent(new CustomEvent('sdedit:panel-action', { detail: { panelId: panel.id, action: 'rename-terminal' } }));
        } },
        {
          type: 'submenu' as const,
          id: 'terminal-color-menu',
          label: labels.terminalColor,
          items: colorOptions.map(([color, name]) => ({
            id: `terminal-color-${color}`,
            label: name,
            checked: currentColor === color,
            run: () => {
              window.dispatchEvent(new CustomEvent('sdedit:panel-action', { detail: { panelId: panel.id, action: `set-terminal-color:${color}` } }));
            },
          })),
        },
      ] : []),
      ...(isFileTab && filePath ? [
        { type: 'separator' as const, id: 'sep-file-paths' },
        { id: 'copy-path', label: labels.copyAbsolutePath, run: () => void copyText(filePath).catch(() => undefined) },
        { id: 'copy-relative-path', label: labels.copyRelativePath, run: () => void copyText(relativeToRoot(filePath)).catch(() => undefined) },
        { id: 'reveal-in-os', label: revealLabel, run: () => void invoke('fs_reveal_in_os', { path: filePath }).catch(() => undefined) },
        ...(root && workspacePathContains(root, filePath) ? [{ id: 'file-history', label: labels['file-history'], run: () => showHistory({ path: filePath }) }] : []),
        ...(onRevealInExplorer ? [{ id: 'reveal-in-explorer', label: labels.revealInExplorerTree, run: () => onRevealInExplorer(filePath) }] : []),
      ] : []),
      { type: 'separator', id: 'sep-tab-close' },
      { id: 'toggle-pin', label: pinned ? labels.unpinTab : labels.pinTab, run: () => {
        panel.api.updateParameters({ pinned: !pinned, preview: false });
        persistLayout();
      } },
      { id: 'close-tab', label: labels['close-tab'], shortcut: keyFor('close-tab'), run: () => void closePanel(panel.api, currentApi, panel.params?.file, allApis()) },
      { id: 'close-other-tabs', label: labels.closeOtherTabs, disabled: panels.length <= 1, run: () => void closeTabs(currentApi, panels.filter(tab => tab !== panel)) },
      { id: 'close-tabs-left', label: labels.closeTabsLeft, disabled: index <= 0, run: () => void closeTabs(currentApi, panels.slice(0, index)) },
      { id: 'close-tabs-right', label: labels.closeTabsRight, disabled: index >= panels.length - 1, run: () => void closeTabs(currentApi, panels.slice(index + 1)) },
      { id: 'close-saved-tabs', label: labels.closeSavedTabs, disabled: savedTabs.length === 0, run: () => void closeTabs(currentApi, savedTabs) },
      { id: 'close-all-tabs', label: labels.closeAllTabs, disabled: panels.length === 0, run: () => void closeTabs(currentApi, panels) },
      { id: 'restore-closed-tab', label: labels['restore-closed-tab'], shortcut: keyFor('restore-closed-tab'), disabled: !hasClosed, run: restoreClosedTab },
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
      case 'workset-new': createWorkset(); break;
      case 'workset-rename': beginRenameWorkset(); break;
      case 'workset-prev': {
        const prev = adjacentWorksetId(worksetsRef.current, activeWorksetIdRef.current, true);
        if (prev) setActiveWorksetId(prev);
        break;
      }
      case 'workset-next': {
        const next = adjacentWorksetId(worksetsRef.current, activeWorksetIdRef.current, false);
        if (next) setActiveWorksetId(next);
        break;
      }
      case 'workset-switch': setSwitcherOpen(true); break;
      case 'workset-close': void closeWorkset(); break;
      case 'zoom-pane': toggleMaximize(); break;
      case 'next-attention': nextAttention(); break;
      case 'git-branches': if (root) setBranchesOpen(true); break;
      case 'file-history': {
        const historyPath: string | undefined = panel?.params?.file?.path;
        if (root && historyPath && workspacePathContains(root, historyPath)) showHistory({ path: historyPath });
        break;
      }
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
      case 'send-to-terminal':
      case 'add-comment':
      case 'toggle-blame':
        if (panel) {
          window.dispatchEvent(new CustomEvent('sdedit:panel-action', { detail: { panelId: panel.id, action } }));
        }
        break;
      case 'terminal': case 'search': case 'diff': case 'problems': case 'output': case 'comments': case 'usage':
        if (root) addTab(action);
        break;
    }
  }

  function nextAttention() {
    const allEntries = worksetsRef.current.flatMap(workset => {
      const dock = apisRef.current.get(workset.id);
      return dock ? dock.panels.map(panel => ({ workset, api: dock, panel })) : [];
    });
    const currentApi = activeApi();
    const activeIndex = allEntries.findIndex(entry => entry.panel === currentApi?.activePanel);
    const ordered = activeIndex >= 0
      ? [...allEntries.slice(activeIndex + 1), ...allEntries.slice(0, activeIndex + 1)]
      : allEntries;
    const target = ordered.find(entry => attention.getSnapshot().has(entry.panel.id));
    if (target) {
      if (target.workset.id !== activeWorksetIdRef.current) {
        setActiveWorksetId(target.workset.id);
      }
      if (target.api.hasMaximizedGroup() && target.panel.group !== target.api.activeGroup) {
        target.api.exitMaximizedGroup();
      }
      target.panel.api.setActive();
      target.api.focus();
      attention.set(target.panel.id);
      return;
    }
    // AG-02: 未読通知がなければ待ち時間順の入力待ち／異常端末へ移動する
    const nextWaiting = terminalStatuses.nextWaiting(currentApi?.activePanel?.id);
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
        const worksetShortcut = root ? matchWorksetShortcut(event, mac) : undefined;
        if (worksetShortcut && canHandleKey(event, { terminalIntercept: true })) {
          event.preventDefault();
          event.stopPropagation();
          if (worksetShortcut.action === 'select') {
            const target = worksetsRef.current[worksetShortcut.index];
            if (target) setActiveWorksetId(target.id);
          } else if (worksetShortcut.action === 'previous') {
            const prev = adjacentWorksetId(worksetsRef.current, activeWorksetIdRef.current, true);
            if (prev) setActiveWorksetId(prev);
          } else if (worksetShortcut.action === 'next') {
            const next = adjacentWorksetId(worksetsRef.current, activeWorksetIdRef.current, false);
            if (next) setActiveWorksetId(next);
          } else if (worksetShortcut.action === 'switch') {
            setSwitcherOpen(true);
          }
          return;
        }
        const nav = matchNavigationShortcut(event, mac);
        if (nav && root && canHandleKey(event, { terminalIntercept: false })) {
          event.preventDefault();
          event.stopPropagation();
          runMenuAction(nav === 'back' ? 'navigate-back' : 'navigate-forward');
          return;
        }
        const tabSwitch = matchTabSwitchShortcut(event, mac);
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
      <div className="workspace-actions" role="group" aria-label={labels.workspaceActions}>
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
          <button className="icon-button" title={shortcutTooltip(labels.comments, 'comments', mac)} aria-label={labels.comments} aria-keyshortcuts={ariaShortcut('comments', mac)} disabled={!api}
            onClick={() => addTab('comments')}><MessageSquareText aria-hidden="true" /></button>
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
      {root && (
        <div className="workset-bar" role="tablist" aria-label={labels.tabGroups}>
          {worksets.map((workset, index) => {
            const dock = apisRef.current.get(workset.id);
            const panels = dock?.panels ?? [];
            const panelIds = new Set(panels.map(panel => panel.id));
            let attentionCount = 0;
            let hasError = false;
            for (const id of panelIds) {
              const unreadNotice = unread.get(id);
              const status = statusList.get(id);
              if (unreadNotice || status?.state === 'waiting' || status?.state === 'error') {
                attentionCount += 1;
                if (unreadNotice?.kind === 'error' || status?.state === 'error') hasError = true;
              }
            }
            const hasDirty = panels.some(panel => panel.params?.file?.getSnapshot().dirty);
            const selected = workset.id === activeWorkset?.id;
            const selectCommandId = index < 9 ? `workset-select-${index + 1}` as AppCommandId : undefined;
            const tabTitle = selectCommandId ? shortcutTooltip(workset.name, selectCommandId, mac) : workset.name;
            const tabAriaShortcut = selectCommandId ? ariaShortcut(selectCommandId, mac) : undefined;
            if (renamingWorksetId === workset.id) {
              return (
                <input
                  key={workset.id}
                  ref={renameInputRef}
                  className="workset-rename-input"
                  aria-label={labels['workset-rename']}
                  value={renameDraft}
                  maxLength={40}
                  onChange={event => setRenameDraft(event.target.value)}
                  onBlur={() => commitRenameWorkset(workset.id, renameDraft)}
                  onKeyDown={event => {
                    if (event.nativeEvent.isComposing) return;
                    if (event.key === 'Enter') {
                      event.preventDefault();
                      commitRenameWorkset(workset.id, renameDraft);
                    } else if (event.key === 'Escape') {
                      event.preventDefault();
                      setRenamingWorksetId(undefined);
                    }
                  }}
                />
              );
            }
            return (
              <button
                key={workset.id}
                type="button"
                role="tab"
                className="workset-tab"
                aria-selected={selected}
                aria-keyshortcuts={tabAriaShortcut}
                title={tabTitle}
                onClick={() => setActiveWorksetId(workset.id)}
                onDoubleClick={() => beginRenameWorkset(workset.id)}
                onContextMenu={event => setTabContext(menuAt(event, [
                  { id: 'workset-rename', label: labels['workset-rename'], run: () => beginRenameWorkset(workset.id) },
                  { id: 'workset-move-left', label: labels.moveGroupLeft, disabled: index <= 0, run: () => moveWorkset(workset.id, 'left') },
                  { id: 'workset-move-right', label: labels.moveGroupRight, disabled: index >= worksets.length - 1, run: () => moveWorkset(workset.id, 'right') },
                  { type: 'separator', id: 'sep-workset-close' },
                  { id: 'workset-close', label: labels['workset-close'], disabled: worksets.length <= 1, run: () => void closeWorkset(workset.id) },
                ]))}
              >
                <span className="workset-tab-name">{workset.name}</span>
                {hasDirty && <span className="workset-dirty" aria-hidden="true">●</span>}
                {attentionCount > 0 && (
                  <span className="workset-badge" data-error={hasError ? 'true' : undefined}>
                    {attentionCount}
                  </span>
                )}
              </button>
            );
          })}
          <button
            type="button"
            className="workset-add"
            title={shortcutTooltip(labels['workset-new'], 'workset-new', mac)}
            aria-label={labels['workset-new']}
            aria-keyshortcuts={ariaShortcut('workset-new', mac)}
            onClick={createWorkset}
          >
            <Plus aria-hidden="true" />
          </button>
        </div>
      )}
      <div className="dock-area" onContextMenu={showTabMenu}>
        <div className="dock-stack">
          {worksets.map(workset => {
            const isActive = workset.id === activeWorkset?.id;
            return (
              <div
                key={workset.id}
                className="dock-pane-layer"
                data-active={isActive ? 'true' : 'false'}
                inert={!isActive}
              >
                <DockviewReact
                  components={components}
                  onReady={event => onWorksetReady(workset, event)}
                  theme={themeAbyss}
                  dndStrategy="pointer"
                  tabComponents={tabComponents}
                  defaultTabComponent={FileTab}
                />
              </div>
            );
          })}
        </div>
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
                        <button
                          type="button"
                          disabled={choosing}
                          onClick={() => openRecentFolder(folder)}
                          title={folder}
                          onContextMenu={event => setTabContext(menuAt(event, [
                            { id: 'open-recent', label: labels.openFileItem, disabled: choosing, run: () => openRecentFolder(folder) },
                            ...(removeRecentFolder ? [{ id: 'remove-recent', label: labels.removeFromRecent, run: () => removeRecentFolder(folder) }] : []),
                            { type: 'separator', id: 'sep-recent-copy' },
                            { id: 'copy-recent-path', label: labels.copyAbsolutePath, run: () => void copyText(folder).catch(() => undefined) },
                          ]))}
                        >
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
      {sendRequest && <SendDialog request={sendRequest} statuses={terminalStatuses} onClose={() => setSendRequest(undefined)}
        onSent={panelId => {
          if (sendRequest.comments) comments?.markSent(sendRequest.comments);
          setSendRequest(undefined);
          focusTerminal(panelId);
        }} />}
      {branchesOpen && <BranchDialog output={output} openChanges={() => addTab('diff')} onClose={() => setBranchesOpen(false)} />}
      {commentDraft && comments && <CommentDialog draft={commentDraft} store={comments} onClose={() => setCommentDraft(undefined)} />}
      {tabContext && <ContextMenu menu={tabContext} dismiss={() => setTabContext(undefined)} />}
      {switcherOpen && (() => {
        const words = switcherQuery.toLowerCase().trim().split(/\s+/).filter(Boolean);
        const filtered = worksets
          .map((item, idx) => ({ item, index: idx }))
          .filter(({ item }) => words.every(word => item.name.toLowerCase().includes(word)));
        const selectedIdx = Math.min(switcherActive, Math.max(0, filtered.length - 1));
        const choose = (id: string) => {
          setSwitcherOpen(false);
          setActiveWorksetId(id);
        };
        return (
          <dialog
            className="workspace-dialog quick-open"
            ref={switcherDialogRef}
            aria-label={labels['workset-switch']}
            onCancel={event => { event.preventDefault(); setSwitcherOpen(false); }}
          >
            <input
              autoFocus
              aria-label={labels.switchTabGroupPlaceholder}
              placeholder={labels.switchTabGroupPlaceholder}
              value={switcherQuery}
              onChange={event => { setSwitcherQuery(event.target.value); setSwitcherActive(0); }}
              onKeyDown={event => {
                if (event.nativeEvent.isComposing || !filtered.length) return;
                if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
                  event.preventDefault();
                  const offset = event.key === 'ArrowDown' ? 1 : -1;
                  setSwitcherActive((selectedIdx + offset + filtered.length) % filtered.length);
                } else if (event.key === 'Enter') {
                  event.preventDefault();
                  choose(filtered[selectedIdx].item.id);
                }
              }}
            />
            {filtered.length ? (
              <ul>
                {filtered.map(({ item, index }, idx) => {
                  const keyHint = index < 9
                    ? formatShortcut(getEffectiveShortcut(`workset-select-${index + 1}` as AppCommandId, mac), mac)
                    : undefined;
                  return (
                    <li key={item.id}>
                      <button
                        type="button"
                        aria-current={selectedIdx === idx ? 'true' : undefined}
                        onClick={() => choose(item.id)}
                      >
                        <strong>{item.name}</strong>
                        {keyHint && <kbd>{keyHint}</kbd>}
                      </button>
                    </li>
                  );
                })}
              </ul>
            ) : <p role="status">{labels.noMatchingTabGroups}</p>}
          </dialog>
        );
      })()}
    </main>
  );
}

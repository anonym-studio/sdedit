import { ChevronRight, FilePlus2, FileText, Folder, FolderOpen, FolderPlus, PanelLeft, Search } from 'lucide-react';
import { collectAppData } from './services/migrationExport';
import { useEffect, useMemo, useRef, useState, useSyncExternalStore, type MouseEvent } from 'react';
import { createRoot } from 'react-dom/client';
import { ContextMenu, copyText, menuAt, type ContextMenuState } from './components/workspace/ContextMenu';
import { ErrorBoundary, reportClientError } from './components/ErrorBoundary';
import { AboutDialog } from './components/workspace/AboutDialog';
import { InstallSkillDialog } from './components/workspace/InstallSkillDialog';
import { InstallCommandDialog } from './components/workspace/InstallCommandDialog';
import { Workspace, type WorkspaceHandle } from './components/workspace/Workspace';
import { CreateEntry, type EntryKind } from './components/workspace/CreateEntry';
import { CommandPalette } from './components/workspace/CommandPalette';
import { createReloaders, fileVersions, throttle } from './services/fileRefresh';
import { GoToLineDialog } from './components/workspace/GoToLineDialog';
import { QuickOpen } from './components/workspace/QuickOpen';
import { SidebarResize } from './components/workspace/SidebarResize';
import { StatusBar } from './components/workspace/StatusBar';
import { gitBadge, gitDirectoryBadges, type GitDirBadge, type GitFile, type GitStatus } from './services/gitService';
import { readRecentWorkspaces, recentWorkspacesKey, recordRecentWorkspace, removeRecentWorkspace } from './services/recentWorkspaces';
import { readWorkspaceWorksets, type OpenFileTarget, type OpenRequest } from './services/workspaceState';
import { clearEditorConfigCache } from './services/editorConfig';
import { ariaShortcut, canHandleKey, formatShortcut, getEffectiveShortcut, getShortcutRevision, matchesAppShortcut, matchPaletteCommandShortcut, matchZoomShortcut, paletteCommands, shortcutTooltip, subscribeShortcuts } from './services/keybindingService';
import { baseName, dropDirectory, joinChildPath, parentPath, explorerKey, topLevelPaths } from './services/filePaths';
import { getDisplayLanguage, useDisplayLanguage } from './services/displayLanguage';
import { getSettings, resolveUiTheme, subscribeSettings, terminalSettingLimits, updateSettings } from './services/settings';
import { getStatusBarSnapshot, goToActiveEditorLine } from './services/statusBarStore';
import { getWorkspaceMenuContext, subscribeWorkspaceMenuContext } from './services/menuStateStore';
import { pluginRegistry } from './plugins/pluginRegistry';
import { errorMessage, invoke, listen, getCurrentWebview } from './services/tauriBridge';
import { connectUsage } from './services/usage';
import { endWorkspacePathDrag, quotePaths, startWorkspacePathDrag, workspacePathsType } from './services/terminalPaste';
import appIcon from './assets/app-icon.png';
import './style.css';

type FileNode = { name: string; path: string; isDirectory: boolean };
type DirectoryState = { nodes: FileNode[] } | { error: string } | 'loading';

function FileTree({ path, directories, expanded, toggle, open, selected, select, gitFiles, gitDirs, onMenu, showHidden, dropTarget, onDropTargetChange, onDropPaths, cutPaths }: {
  path: string;
  directories: Record<string, DirectoryState>;
  expanded: Set<string>;
  showHidden: boolean;
  toggle: (path: string) => void;
  open: (file: FileNode, preview: boolean) => void;
  selected: Set<string>;
  gitFiles: ReadonlyMap<string, GitFile>;
  gitDirs: ReadonlyMap<string, GitDirBadge>;
  onMenu(event: MouseEvent<HTMLElement>, file?: FileNode): void;
  select: (path: string, additive: boolean) => void;
  dropTarget?: string;
  onDropTargetChange: (dir?: string) => void;
  onDropPaths: (paths: string[], targetDir: string) => void;
  cutPaths?: ReadonlySet<string>;
}) {
  const labels = useDisplayLanguage();
  const directory = directories[path];
  if (!directory || directory === 'loading') return <p role="status">{labels.loading}</p>;
  if ('error' in directory) return <p role="alert">{directory.error}</p>;
  const nodes = showHidden ? directory.nodes : directory.nodes.filter(file => !file.name.startsWith('.'));
  if (!nodes.length) return <p>{labels.emptyFolder}</p>;

  return (
    <ul>
      {nodes.map(file => {
        const status = gitFiles.get(file.path);
        const badge = status && gitBadge(status);
        const dirBadge = file.isDirectory ? gitDirs.get(file.path) : undefined;
        return (
          <li key={file.path} data-cut={cutPaths?.has(file.path) ? 'true' : undefined}>
            <button
              title={file.path}
              aria-expanded={file.isDirectory ? expanded.has(file.path) : undefined}
              data-selected={selected.has(file.path)}
              data-drop-target={file.isDirectory && dropTarget === file.path ? 'true' : undefined}
              onContextMenu={event => onMenu(event, file)}
              draggable
              onDragStart={event => {
                const paths = selected.has(file.path) ? [...selected] : [file.path];
                startWorkspacePathDrag(paths);
                event.dataTransfer.effectAllowed = 'copyMove';
                event.dataTransfer.setData(workspacePathsType, JSON.stringify(paths));
                event.dataTransfer.setData('text/plain', quotePaths(paths));
              }}
              onDragEnd={() => { onDropTargetChange(undefined); endWorkspacePathDrag(); }}
              onDragOver={event => {
                if (!event.dataTransfer.types.includes(workspacePathsType)) return;
                event.preventDefault();
                event.stopPropagation();
                event.dataTransfer.dropEffect = 'move';
                onDropTargetChange(dropDirectory(file));
              }}
              onDragLeave={() => {
                if (dropTarget === dropDirectory(file)) onDropTargetChange(undefined);
              }}
              onDrop={event => {
                const raw = event.dataTransfer.getData(workspacePathsType);
                if (!raw) return;
                event.preventDefault();
                event.stopPropagation();
                onDropTargetChange(undefined);
                try {
                  const parsed = JSON.parse(raw);
                  if (Array.isArray(parsed)) onDropPaths(parsed.filter((p): p is string => typeof p === 'string'), dropDirectory(file));
                } catch { /* ignore */ }
              }}
              onDoubleClick={() => { if (!file.isDirectory) open(file, false); }}
              onClick={event => {
                const additive = event.ctrlKey || event.metaKey || event.shiftKey;
                select(file.path, additive);
                if (!additive) {
                  if (file.isDirectory) toggle(file.path);
                  else open(file, true);
                }
              }}
            >
              <ChevronRight aria-hidden="true" className="tree-chevron" />
              {file.isDirectory ? (
                expanded.has(file.path) ? <FolderOpen aria-hidden="true" className="tree-folder" /> : <Folder aria-hidden="true" className="tree-folder" />
              ) : <FileText aria-hidden="true" className="tree-file" />}
              <span className="tree-name">{file.name}</span>
              {badge && <span className="git-badge" data-status={badge.mark} title={badge.label} aria-label={badge.label}>{badge.mark}</span>}
              {!badge && dirBadge && <span className="git-badge git-dir-badge" data-status={dirBadge.mark} title={dirBadge.label} aria-label={dirBadge.label}>●</span>}
            </button>
            {file.isDirectory && expanded.has(file.path) && (
              <FileTree {...{ path: file.path, directories, expanded, toggle, open, selected, select, gitFiles, gitDirs, onMenu, showHidden, dropTarget, onDropTargetChange, onDropPaths, cutPaths }} />
            )}
          </li>
        );
      })}
    </ul>
  );
}

function App() {
  const labels = useDisplayLanguage();
  const mac = /Mac/.test(navigator.platform);
  useSyncExternalStore(subscribeShortcuts, getShortcutRevision);
  const [root, setRoot] = useState<string>();
  const [recentFolders, setRecentFolders] = useState<string[]>(() => readRecentWorkspaces());
  const [context, setContext] = useState<ContextMenuState>();
  const [error, setError] = useState<string>();
  const [choosing, setChoosing] = useState(false);
  const [showHidden, setShowHidden] = useState(true);
  const [sidebar, setSidebar] = useState(true);
  const [directoryUpdates, setDirectoryUpdates] = useState(new Set<string>());
  const [gitFiles, setGitFiles] = useState<ReadonlyMap<string, GitFile>>(new Map());
  const gitDirs = useMemo(() => gitDirectoryBadges(gitFiles.values(), root), [gitFiles, root]);
  const [gitBranch, setGitBranch] = useState<string | null>();
  const [gitTrusted, setGitTrusted] = useState<boolean>();
  const [directories, setDirectories] = useState<Record<string, DirectoryState>>({});
  const [expanded, setExpanded] = useState(new Set<string>());
  const [selected, setSelected] = useState(new Set<string>());
  const [clipboard, setClipboard] = useState<{ mode: 'copy' | 'cut'; paths: string[] }>();
  const [dropTarget, setDropTarget] = useState<string>();
  const cutPaths = useMemo(() => clipboard?.mode === 'cut' ? new Set(clipboard.paths) : undefined, [clipboard]);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [quickOpen, setQuickOpen] = useState(false);
  const [goToLineOpen, setGoToLineOpen] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [skillDialogOpen, setSkillDialogOpen] = useState(false);
  const [commandDialogOpen, setCommandDialogOpen] = useState(false);
  const [createEntry, setCreateEntry] = useState<{ parent: string; kind: EntryKind; renameFrom?: FileNode }>();
  const [sidebarWidth, setSidebarWidth] = useState(240);
  const [workspaceVersion, setWorkspaceVersion] = useState(0);
  const workspace = useRef<WorkspaceHandle>(null);
  const [pendingFiles, setPendingFiles] = useState<OpenFileTarget[]>([]);
  const generation = useRef(0);
  // FR2: 読み込み中に同じフォルダーの要求が続いても、結果を捨てずに表示する。
  const [directoryReloads] = useState(() => createReloaders<{ generation: number; result: DirectoryState }>(
    (path, { generation: read, result }) => {
      if (read === generation.current) setDirectories(previous => ({ ...previous, [path]: result }));
    },
  ));

  useEffect(() => {
    const media = window.matchMedia?.('(prefers-color-scheme: dark)');
    const applyTheme = () => {
      const settings = getSettings();
      document.documentElement.dataset.theme = resolveUiTheme(settings.uiTheme, media ? media.matches : true);
      document.documentElement.lang = settings.language;
      if (window.__TAURI__) {
        void invoke('set_display_language', { language: settings.language }).catch(() => undefined);
        void invoke('set_terminal_control_enabled', { enabled: settings.terminalControlEnabled }).catch(() => undefined);
        void invoke('set_restore_windows', { enabled: settings.restoreWindows }).catch(() => undefined);
      }
    };
    applyTheme();
    const unsubscribe = subscribeSettings(applyTheme);
    media?.addEventListener?.('change', applyTheme);
    return () => {
      unsubscribe();
      media?.removeEventListener?.('change', applyTheme);
    };
  }, []);

  // RL-12、RL-17: コマンドラインで指定されたフォルダーとファイルを開く。起動中に渡された指定も受け付ける
  useEffect(() => {
    if (!window.__TAURI__) return;
    let queue = Promise.resolve();
    // 取り出した指定は失われないように、順に最後まで処理する
    const drain = () => {
      queue = queue
        .then(async () => {
          for (const request of await invoke<OpenRequest[]>('take_open_requests')) await openRequested(request);
        })
        .catch(error => setError(errorMessage(error)));
    };
    const subscription = listen('workspace:open-external', drain);
    // 購読の開始後にも取り出し、起動中に届いた指定を取りこぼさない
    void subscription.then(drain, drain);
    return () => { void subscription.then(unlisten => unlisten()).catch(() => undefined); };
  }, []);

  // Tauri / WebView 標準の右クリックメニュー（Reload 等）を抑止し、入力欄の編集メニューだけ許可する
  useEffect(() => {
    const suppressNativeContextMenu = (event: globalThis.MouseEvent) => {
      if (event.defaultPrevented) return;
      const target = event.target;
      if (target instanceof HTMLElement && target.closest('input, textarea, [contenteditable="true"]')) return;
      event.preventDefault();
    };
    window.addEventListener('contextmenu', suppressNativeContextMenu);
    return () => window.removeEventListener('contextmenu', suppressNativeContextMenu);
  }, []);

  useEffect(() => {
    if (!window.__TAURI__) return;
    let disposed = false;
    let closing = false;
    const subscription = listen('workspace:close-requested', async () => {
      if (disposed || closing) return;
      closing = true;
      try {
        if (!workspace.current || await workspace.current.confirmClose()) {
          workspace.current?.persistLayout();
          await invoke('exit_workspace');
        } else {
          // アプリの終了の途中でやめた場合は、ほかのウィンドウも閉じない
          await invoke('cancel_window_close');
        }
      } catch (error) {
        void invoke('cancel_window_close').catch(() => undefined);
        if (!disposed) setError(errorMessage(error));
      } finally {
        closing = false;
      }
    });
    void subscription.catch(error => { if (!disposed) setError(errorMessage(error)); });
    return () => {
      disposed = true;
      void subscription.then(unlisten => unlisten()).catch(() => undefined);
    };
  }, []);

  // SE4: 端末の外へのドロップは開く。端末へのドロップは、端末がパスを入力する
  useEffect(() => {
    if (!window.__TAURI__) return;
    const subscription = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type !== 'drop' || !payload.paths.length) return;
      // Wry's WKWebView reports AppKit points even though the Tauri payload calls them physical pixels.
      const scale = /Mac/.test(navigator.platform) ? 1 : devicePixelRatio;
      const target = document.elementFromPoint(payload.position.x / scale, payload.position.y / scale);
      if (target?.closest('.terminal-panel')) return;
      void invoke('open_dropped_paths').catch(error => setError(errorMessage(error)));
    });
    return () => { void subscription.then(unlisten => unlisten()).catch(() => undefined); };
  }, []);

  // 最近のフォルダーは、ほかのウィンドウの追加も表示する
  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === recentWorkspacesKey) setRecentFolders(readRecentWorkspaces());
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const mac = /Mac/.test(navigator.platform);
      if (createEntry || choosing || quickOpen || paletteOpen || goToLineOpen) return;
      if (matchesAppShortcut(event, 'go-to-line', mac)
        && getStatusBarSnapshot().editor && canHandleKey(event)) {
        event.preventDefault();
        setGoToLineOpen(true);
        return;
      }
      const zoom = matchZoomShortcut(event, mac);
      if (zoom && canHandleKey(event, { terminalIntercept: false })) {
        event.preventDefault();
        runCommand(zoom === 'in' ? 'zoom-in' : zoom === 'out' ? 'zoom-out' : 'zoom-reset');
        return;
      }
      const palette = matchesAppShortcut(event, 'palette', mac);
      if (palette || (root && matchesAppShortcut(event, 'quick-open', mac))) {
        if (!canHandleKey(event, { terminalIntercept: mac || palette })) return;
        event.preventDefault();
        if (palette) setPaletteOpen(true);
        else setQuickOpen(true);
        return;
      }
      const handledByWorkspaceOrEditor = new Set([
        'search', 'next-attention', 'zoom-pane', 'toggle-explorer', 'close-tab',
        'save-all', 'new-file', 'save-as', 'save', 'navigate-back', 'navigate-forward',
        'split-left', 'split-right', 'split-above', 'split-below', 'previous-pane', 'next-pane',
        'previous-tab', 'next-tab', 'workset-prev', 'workset-next', 'workset-switch',
        'go-to-line', 'zoom-in', 'zoom-out', 'zoom-reset', 'terminal-find',
        'rename-symbol', 'go-to-definition', 'find-references', 'format-document', 'quick-fix',
        'toggle-word-wrap', 'quick-open',
      ]);
      const customMatch = matchPaletteCommandShortcut(event, mac, Boolean(root), handledByWorkspaceOrEditor);
      if (customMatch) {
        event.preventDefault();
        event.stopPropagation();
        runCommand(customMatch);
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [root, createEntry, choosing, quickOpen, paletteOpen, goToLineOpen]);

  function beginCreate(kind: EntryKind, explicitParent?: string) {
    if (explicitParent) { setCreateEntry({ parent: explicitParent, kind }); return; }
    if (!root) return;
    const selectedPath = selected.size === 1 ? [...selected][0] : undefined;
    let parent = root;
    for (const directory of Object.values(directories)) {
      if (directory === 'loading' || 'error' in directory) continue;
      const entry = directory.nodes.find(node => node.path === selectedPath);
      if (entry) {
        parent = entry.isDirectory ? entry.path : parentPath(entry.path);
        break;
      }
    }
    setCreateEntry({ parent, kind });
  }

  function readDirectory(path: string, refresh = false) {
    const requestGeneration = generation.current;
    if (!refresh) setDirectories(previous => ({ ...previous, [path]: 'loading' }));
    directoryReloads.request(path, String(requestGeneration), async () => {
      let result: DirectoryState;
      try {
        result = { nodes: await invoke<FileNode[]>('fs_read_dir', { path, showHidden: true }) };
      } catch (error) {
        result = { error: errorMessage(error) };
      }
      return { generation: requestGeneration, result };
    });
  }

  useEffect(() => {
    if (!root) return;
    let disposed = false;
    let timer: number | undefined;
    const changedPaths = new Set<string>();
    const subscription = listen<{ root: string; paths: string[] }>('fs:changed', ({ payload }) => {
      if (disposed || payload.root !== root) return;
      for (const path of payload.paths) changedPaths.add(path);
      if (timer !== undefined) return;
      timer = window.setTimeout(() => {
        const affected = new Set(changedPaths);
        changedPaths.clear();
        timer = undefined;
        workspace.current?.refreshFiles(affected);
        fileVersions.bump(affected);
        setDirectoryUpdates(previous => new Set([...previous, ...affected]));
      }, 120);
    });
    void subscription.catch(error => { if (!disposed) setError(errorMessage(error)); });
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      void subscription.then(unlisten => unlisten()).catch(() => undefined);
    };
  }, [root, workspaceVersion]);

  useEffect(() => {
    if (!root || !directoryUpdates.size) return;
    const affected = new Set<string>();
    if (directoryUpdates.has(root)) {
      for (const path of expanded) affected.add(path);
    }
    for (const path of directoryUpdates) {
      affected.add(path);
      if (path !== root) affected.add(parentPath(path));
    }
    for (const path of affected) {
      if (path === root || expanded.has(path)) void readDirectory(path, true);
    }
    setDirectoryUpdates(previous => new Set([...previous].filter(path => !directoryUpdates.has(path))));
  }, [directoryUpdates, root, expanded]);

  // FW2: 通知を取りこぼしても、ウィンドウに戻った時に追いつく
  useEffect(() => {
    if (!root) return;
    const refresh = throttle(() => {
      workspace.current?.refreshOpenFiles();
      fileVersions.bumpAll();
      setDirectoryUpdates(previous => new Set([...previous, root]));
    }, 1000);
    const onVisible = () => { if (document.visibilityState === 'visible') refresh(); };
    window.addEventListener('focus', refresh);
    document.addEventListener('visibilitychange', onVisible);
    return () => {
      window.removeEventListener('focus', refresh);
      document.removeEventListener('visibilitychange', onVisible);
    };
  }, [root, workspaceVersion]);

  useEffect(() => {
    if (!root) return;
    let disposed = false;
    let timer: number | undefined;
    let inFlight = false;
    let needsRefresh = false;

    function refresh() {
      needsRefresh = true;
      if (disposed || timer !== undefined || inFlight) return;
      timer = window.setTimeout(async () => {
        timer = undefined;
        needsRefresh = false;
        inFlight = true;
        try {
          const enabled = await invoke<boolean>('git_is_enabled');
          if (disposed) return;
          setGitTrusted(enabled);
          if (!enabled) {
            setGitFiles(new Map());
            setGitBranch(undefined);
            return;
          }
          const result = await invoke<GitStatus>('git_status');
          if (!disposed) {
            setGitFiles(new Map(result.files.map(file => [file.path, file])));
            setGitBranch([result.branch ?? result.commit, result.operation && `(${result.operation})`].filter(Boolean).join(' ') || null);
          }
        } catch {
          if (!disposed) {
            setGitFiles(new Map());
            setGitBranch(undefined);
          }
        } finally {
          inFlight = false;
          if (needsRefresh) refresh();
        }
      }, 150);
    }

    refresh();
    window.addEventListener('focus', refresh);
    const subscriptions = [
      listen<string>('git:changed', ({ payload }) => { if (payload === root) refresh(); }),
      listen<{ root: string }>('fs:changed', ({ payload }) => { if (payload.root === root) refresh(); }),
    ];
    for (const subscription of subscriptions) void subscription.catch(() => undefined);
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      window.removeEventListener('focus', refresh);
      for (const subscription of subscriptions) {
        void subscription.then(unlisten => unlisten()).catch(() => undefined);
      }
    };
  }, [root, workspaceVersion]);

  useEffect(() => {
    const onOpenGoToLine = () => {
      if (getStatusBarSnapshot().editor) setGoToLineOpen(true);
    };
    window.addEventListener('sdedit:open-go-to-line', onOpenGoToLine);
    return () => window.removeEventListener('sdedit:open-go-to-line', onOpenGoToLine);
  }, []);

  // AG-16: 使用量の設定を伝え、値を受け取る
  useEffect(() => {
    if (!window.__TAURI__) return;
    return connectUsage();
  }, []);

  const lastMenuStateJson = useRef('');
  const menuContext = useSyncExternalStore(subscribeWorkspaceMenuContext, getWorkspaceMenuContext);
  const currentSettings = useSyncExternalStore(subscribeSettings, getSettings);

  useEffect(() => {
    if (!window.__TAURI__) return;
    const state = {
      hasWorkspace: Boolean(root),
      hasPanel: menuContext.hasPanel,
      hasEditor: menuContext.hasEditor,
      hasActiveFile: menuContext.hasActiveFile,
      hasLanguageService: menuContext.hasLanguageService,
      hasTerminal: menuContext.hasTerminal,
      canCloseWorkset: menuContext.canCloseWorkset,
      explorerVisible: Boolean(root && sidebar),
      statusBarVisible: currentSettings.showStatusBar,
      wordWrap: currentSettings.editorWordWrap,
      renderWhitespace: currentSettings.editorRenderWhitespace,
      indentGuides: currentSettings.editorIndentGuides,
    };
    const serialized = JSON.stringify(state);
    if (serialized === lastMenuStateJson.current) return;
    lastMenuStateJson.current = serialized;
    void invoke('set_menu_state', { state }).catch(() => undefined);
  }, [root, sidebar, menuContext, currentSettings]);

  useEffect(() => {
    if (!window.__TAURI__) return;
    void invoke('set_recent_folders', { folders: recentFolders }).catch(() => undefined);
  }, [recentFolders]);

  useEffect(() => {
    if (!window.__TAURI__) return;
    let disposed = false;
    const subscription = listen<string>('desktop:menu-action', ({ payload }) => {
      if (disposed || paletteOpen) return;
      runCommand(payload);
    });
    void subscription.catch(() => undefined);
    return () => {
      disposed = true;
      void subscription.then(unlisten => unlisten()).catch(() => undefined);
    };
  }, [root, choosing, createEntry, quickOpen, paletteOpen, recentFolders]);

  function openHelpPage(path: string) {
    const lang = getSettings().language === 'ja' ? 'ja' : 'en';
    const url = path.startsWith('https://')
      ? path
      : `https://anonym-studio.github.io/sdedit/${lang}/${path}`;
    void invoke('open_http_url', { url }).catch(error => setError(errorMessage(error)));
  }

  function runCommand(id: string) {
    if (id.startsWith('recent-folder:')) {
      const index = Number(id.slice('recent-folder:'.length));
      const target = Number.isInteger(index) ? recentFolders[index] : undefined;
      if (target && !choosing) void openFolder(target);
      return;
    }
    if (id === 'open-folder') { if (!choosing) void chooseFolder(); }
    else if (id === 'new-window' || id === 'open-folder-new-window') {
      void invoke(id.replaceAll('-', '_')).catch(error => setError(errorMessage(error)));
    }
    else if (id === 'quick-open') { if (root && !choosing && !createEntry) setQuickOpen(true); }
    else if (id === 'command-palette') { if (!choosing && !createEntry && !quickOpen) setPaletteOpen(true); }
    else if (id === 'toggle-explorer') { if (root) setSidebar(value => !value); }
    else if (id === 'toggle-status-bar') { updateSettings({ showStatusBar: !getSettings().showStatusBar }); }
    else if (id === 'toggle-editor-toolbar') { updateSettings({ editorShowToolbar: !getSettings().editorShowToolbar }); }
    else if (id === 'toggle-word-wrap') { updateSettings({ editorWordWrap: !getSettings().editorWordWrap }); }
    else if (id === 'toggle-whitespace') { updateSettings({ editorRenderWhitespace: !getSettings().editorRenderWhitespace }); }
    else if (id === 'toggle-indent-guides') { updateSettings({ editorIndentGuides: !getSettings().editorIndentGuides }); }
    else if (id === 'zoom-in') {
      const [min, max] = terminalSettingLimits.editorFontSize;
      updateSettings({ editorFontSize: Math.min(max, Math.max(min, getSettings().editorFontSize + 1)) });
    } else if (id === 'zoom-out') {
      const [min, max] = terminalSettingLimits.editorFontSize;
      updateSettings({ editorFontSize: Math.min(max, Math.max(min, getSettings().editorFontSize - 1)) });
    } else if (id === 'zoom-reset') {
      updateSettings({ editorFontSize: 13 });
    } else if (id === 'help-manual') { openHelpPage('manual/'); }
    else if (id === 'help-shortcuts') { openHelpPage('manual/shortcuts/'); }
    else if (id === 'help-limitations') { openHelpPage('manual/limitations/'); }
    else if (id === 'help-releases') { openHelpPage('https://github.com/anonym-studio/sdedit/releases/latest'); }
    else if (id === 'help-report-issue') { openHelpPage('https://github.com/anonym-studio/sdedit/issues'); }
    else if (id === 'help-error-log') { void invoke('reveal_error_log').catch(error => setError(errorMessage(error))); }
    else if (id === 'about') { setAboutOpen(true); }
    else if (id === 'export-data') {
      void invoke('migration_export', { items: collectAppData(localStorage) }).catch(error => setError(errorMessage(error)));
    }
    else if (id === 'install-agent-skill') { setSkillDialogOpen(true); }
    else if (id === 'install-sdedit-command') { setCommandDialogOpen(true); }
    else if (id === 'go-to-line') { if (getStatusBarSnapshot().editor) setGoToLineOpen(true); }
    else void pluginRegistry.runCommand(id).then(handled => {
      if (!handled) workspace.current?.runMenuAction(id);
    }, error => setError(errorMessage(error)));
  }

  async function openRequested(request: OpenRequest) {
    if (request.folder) await openFolder(request.folder);
    if (request.files.length) setPendingFiles(files => [...files, ...request.files]);
    if (request.missing.length) {
      setError(getDisplayLanguage().openPathNotFound.replace('{paths}', () => request.missing.join(', ')));
    }
  }

  async function openFolder(explicitPath?: string) {
    setChoosing(true);
    setError(undefined);
    try {
      if (workspace.current && !await workspace.current.confirmClose()) return;
      workspace.current?.persistLayout();
      const path = explicitPath
        ? await invoke<string | null>('open_workspace_path', { path: explicitPath })
        : await invoke<string | null>('open_workspace');
      if (path === null) return;
      generation.current += 1;
      clearEditorConfigCache();
      setRoot(path);
      setRecentFolders(recordRecentWorkspace(path));
      setContext(undefined);
      const saved = readWorkspaceWorksets(path);
      setSidebar(saved?.sidebarVisible !== false);
      setSidebarWidth(typeof saved?.sidebarWidth === 'number' && saved.sidebarWidth >= 130 && saved.sidebarWidth <= 360 ? saved.sidebarWidth : 240);
      setDirectories({});
      setGitFiles(new Map());
      setGitBranch(undefined);
      setGitTrusted(undefined);
      setDirectoryUpdates(new Set());
      setExpanded(new Set());
      setSelected(new Set());
      setClipboard(undefined);
      setWorkspaceVersion(version => version + 1);
      pluginRegistry.emitWorkspaceOpen({ rootPath: path });
      void readDirectory(path);
    } catch (error) {
      if (explicitPath) setRecentFolders(removeRecentWorkspace(explicitPath));
      setError(errorMessage(error));
    } finally {
      setChoosing(false);
    }
  }

  function chooseFolder() {
    return openFolder();
  }

  function toggleDirectory(path: string) {
    const next = new Set(expanded);
    if (next.has(path)) {
      next.delete(path);
    } else {
      next.add(path);
      void readDirectory(path, Boolean(directories[path] && directories[path] !== 'loading' && 'nodes' in directories[path]));
    }
    setExpanded(next);
  }

  function refreshAfterMutation(path: string) {
    workspace.current?.refreshFiles(new Set([path]));
    setSelected(new Set());
    void readDirectory(parentPath(path), true);
  }

  async function removeEntry(path: string) {
    const currentGeneration = generation.current;
    const dirtyFiles = workspace.current?.dirtyFilesUnder(path) ?? [];
    try {
      if (await invoke<boolean>('fs_remove', { path, dirtyFiles }) && currentGeneration === generation.current) refreshAfterMutation(path);
    } catch (error) {
      if (currentGeneration === generation.current) setError(errorMessage(error));
    }
  }

  // SE2: 複数の項目は、1回の確認でごみ箱へ移す
  async function removeEntries(paths: string[]) {
    const targets = topLevelPaths(paths);
    const currentGeneration = generation.current;
    const dirtyFiles = targets.flatMap(path => workspace.current?.dirtyFilesUnder(path) ?? []);
    setError(undefined);
    try {
      const result = await invoke<{ removed: string[]; failed: string[] }>('fs_remove_many', { paths: targets, dirtyFiles });
      if (currentGeneration !== generation.current) return;
      workspace.current?.refreshFiles(new Set(result.removed));
      if (result.removed.length) setSelected(new Set());
      for (const parent of new Set(result.removed.map(parentPath))) void readDirectory(parent, true);
      if (result.failed.length) setError(result.failed.join('\n'));
    } catch (error) {
      if (currentGeneration === generation.current) setError(errorMessage(error));
    }
  }

  async function duplicateEntries(paths: string[]) {
    const currentGeneration = generation.current;
    const failed: string[] = [];
    const parents = new Set<string>();
    setError(undefined);
    for (const path of topLevelPaths(paths)) {
      try {
        await invoke<string>('fs_copy', { path });
        parents.add(parentPath(path));
      } catch (error) {
        failed.push(`${baseName(path)}: ${errorMessage(error)}`);
      }
    }
    if (currentGeneration !== generation.current) return;
    for (const parent of parents) void readDirectory(parent, true);
    if (failed.length) setError(failed.join('\n'));
  }

  /** 貼り付け先。選んだ項目がフォルダーならその中、ファイルなら同じフォルダー */
  function pasteTarget() {
    const [first] = selected;
    if (!root || !first) return root;
    const entry = Object.values(directories)
      .flatMap(directory => directory !== 'loading' && 'nodes' in directory ? directory.nodes : [])
      .find(node => node.path === first);
    return entry ? dropDirectory(entry) : root;
  }

  // E8: エクスプローラーのドラッグ移動および切り取り後の貼り付け
  async function moveEntries(sources: string[], targetDir: string) {
    const currentGeneration = generation.current;
    const refreshDirs = new Set<string>([targetDir]);
    setError(undefined);
    for (const source of sources) {
      const fromParent = parentPath(source);
      if (fromParent === targetDir || source === targetDir) continue;
      const prefix = source.endsWith('/') || source.endsWith('\\') ? source : `${source}/`;
      const prefixWin = source.endsWith('\\') ? source : `${source}\\`;
      if (targetDir.startsWith(prefix) || targetDir.startsWith(prefixWin)) continue;
      const dest = joinChildPath(targetDir, baseName(source));
      try {
        await invoke('fs_rename', { from: source, to: dest });
        if (currentGeneration !== generation.current) return;
        workspace.current?.renamePath(source, dest);
        refreshDirs.add(fromParent);
      } catch (err) {
        if (currentGeneration === generation.current) setError(errorMessage(err));
      }
    }
    if (currentGeneration !== generation.current) return;
    setSelected(new Set());
    if (root && targetDir !== root) {
      setExpanded(previous => new Set([...previous, targetDir]));
    }
    for (const dir of refreshDirs) void readDirectory(dir, true);
  }

  // E8: エクスプローラーのコピー / 切り取りを貼り付け
  async function pasteEntries(targetDir: string) {
    if (!clipboard?.paths.length) return;
    if (clipboard.mode === 'cut') {
      const paths = clipboard.paths;
      setClipboard(undefined);
      await moveEntries(paths, targetDir);
      return;
    }
    const currentGeneration = generation.current;
    setError(undefined);
    for (const source of clipboard.paths) {
      try {
        await invoke<string>('fs_copy_to', { source, targetDir });
      } catch (err) {
        if (currentGeneration === generation.current) setError(errorMessage(err));
      }
    }
    if (currentGeneration !== generation.current) return;
    if (root && targetDir !== root) {
      setExpanded(previous => new Set([...previous, targetDir]));
    }
    void readDirectory(targetDir, true);
  }

  async function enableGitFromExplorer() {
    if (!root) return;
    try {
      if (await invoke<boolean>('git_enable', { root })) {
        setGitTrusted(true);
      }
    } catch (error) {
      setError(errorMessage(error));
    }
  }

  function revealInExplorer(targetPath: string) {
    if (!root) return;
    setSidebar(true);
    const ancestors: string[] = [];
    let current = parentPath(targetPath);
    while (current && current !== root && current.length >= root.length) {
      ancestors.push(current);
      const next = parentPath(current);
      if (next === current) break;
      current = next;
    }
    setExpanded(prev => {
      const next = new Set(prev);
      for (const dir of ancestors) next.add(dir);
      return next;
    });
    for (const dir of ancestors.reverse()) {
      void readDirectory(dir);
    }
    setSelected(new Set([targetPath]));
  }

  function showExplorerMenu(event: MouseEvent<HTMLElement>, file?: FileNode) {
    if (!root) return;
    const target = file?.path ?? root;
    const parent = !file || file.isDirectory ? target : parentPath(target);
    const copy = (path: string) => void copyText(path).catch(error => setError(errorMessage(error)));
    const normalizedRoot = root.replace(/[/\\]$/, '');
    const relative = target === root ? '.' : target.slice(normalizedRoot.length + 1);
    const parentRelative = parent === root ? '' : parent.slice(normalizedRoot.length + 1).replaceAll('\\', '/');
    const searchPattern = parentRelative ? `${parentRelative}/**` : '';
    const multiSelected = Boolean(file && selected.has(target) && selected.size > 1);
    const chosen = multiSelected ? [...selected] : [target];
    const gitEntry = gitTrusted === true && file && !file.isDirectory
      ? gitFiles.get(target) ?? gitFiles.get(relative.replaceAll('\\', '/'))
      : undefined;
    const hasStaged = Boolean(gitEntry && gitEntry.index !== ' ' && gitEntry.index !== '?');
    const hasUnstaged = Boolean(gitEntry && gitEntry.worktree !== ' ');
    const isUntracked = Boolean(gitEntry && gitEntry.index === '?' && gitEntry.worktree === '?');
    const revealLabel = /Mac/.test(navigator.platform)
      ? labels.revealInFinder
      : /Windows/.test(navigator.userAgent)
        ? labels.revealInExplorer
        : labels.revealInFileManager;
    setContext(menuAt(event, [
      ...(file ? [
        {
          id: file.isDirectory ? 'toggle-folder' : 'open-file',
          label: file.isDirectory ? (expanded.has(target) ? labels.collapseFolder : labels.expandFolder) : labels.openFileItem,
          disabled: multiSelected,
          run: () => file.isDirectory ? toggleDirectory(target) : workspace.current?.openFile(file),
        },
        ...(!file.isDirectory ? [{
          id: 'open-to-side',
          label: labels.openToSide,
          disabled: multiSelected,
          run: () => workspace.current?.openFileToSide(file),
        }] : []),
      ] : []),
      {
        id: 'open-terminal-here',
        label: labels.openTerminalHere,
        disabled: multiSelected,
        run: () => workspace.current?.openTerminalIn(parent),
      },
      {
        id: 'search-in-folder',
        label: labels.searchInFolder,
        disabled: multiSelected,
        run: () => workspace.current?.searchInFolder(searchPattern),
      },
      { type: 'separator', id: 'sep-view' },
      { id: 'collapse-all-folders', label: labels.collapseAllFolders, disabled: expanded.size === 0, run: () => setExpanded(new Set()) },
      { id: 'refresh-explorer', label: labels.refreshExplorer, run: () => void readDirectory(parent, true) },
      { id: 'toggle-hidden', label: showHidden ? labels.hideHiddenFiles : labels.showHiddenFiles, run: () => {
        setShowHidden(!showHidden);
        setSelected(new Set());
      } },
      ...(gitEntry ? [
        { type: 'separator' as const, id: 'sep-git' },
        { id: 'git-show-changes', label: labels.showGitChanges, disabled: multiSelected, run: () => workspace.current?.runMenuAction('diff') },
        ...(hasUnstaged ? [{
          id: 'git-stage-file',
          label: labels.stageFile,
          disabled: multiSelected,
          run: () => void invoke('git_set_staged', { filePath: gitEntry.path, staged: true }).catch(error => setError(errorMessage(error))),
        }] : []),
        ...(hasStaged ? [{
          id: 'git-unstage-file',
          label: labels.unstageFile,
          disabled: multiSelected,
          run: () => void invoke('git_set_staged', { filePath: gitEntry.path, staged: false }).catch(error => setError(errorMessage(error))),
        }] : []),
        ...(hasUnstaged ? [{
          id: 'git-discard-changes',
          label: labels.discardChanges,
          disabled: multiSelected,
          run: () => void invoke('git_discard', { filePath: gitEntry.path, untracked: isUntracked }).catch(error => setError(errorMessage(error))),
        }] : []),
      ] : []),
      ...(file ? [
        { type: 'separator' as const, id: 'sep-clipboard' },
        { id: 'cut', label: labels.cut, run: () => {
          const paths = selected.has(target) ? [...selected] : [target];
          setClipboard({ mode: 'cut', paths });
        } },
        { id: 'copy', label: labels.copy, run: () => {
          const paths = selected.has(target) ? [...selected] : [target];
          setClipboard({ mode: 'copy', paths });
        } },
      ] : []),
      ...(clipboard?.paths.length ? [
        { id: 'paste', label: labels.paste, run: () => void pasteEntries(parent) },
      ] : []),
      { type: 'separator', id: 'sep-create' },
      { id: 'new-file', label: `${labels.newFile}…`, disabled: multiSelected, run: () => beginCreate('file', parent) },
      { id: 'new-folder', label: `${labels.newFolder}…`, disabled: multiSelected, run: () => beginCreate('folder', parent) },
      ...(file ? [
        { id: 'duplicate', label: labels.duplicateItem, run: () => multiSelected ? void duplicateEntries(chosen) : void invoke<string>('fs_copy', { path: target })
          .then(created => refreshAfterMutation(created))
          .catch(error => setError(errorMessage(error))) },
        { id: 'rename', label: labels.renameItem, disabled: multiSelected, run: () => setCreateEntry({
          parent: parentPath(target), kind: file.isDirectory ? 'folder' : 'file', renameFrom: file,
        }) },
      ] : []),
      ...(file && !file.isDirectory && gitTrusted ? [{ id: 'file-history', label: labels['file-history'], disabled: multiSelected, run: () => workspace.current?.showFileHistory(target) }] : []),
      { type: 'separator', id: 'sep-paths' },
      { id: 'copy-absolute-path', label: labels.copyAbsolutePath, disabled: multiSelected, run: () => copy(target) },
      { id: 'copy-relative-path', label: labels.copyRelativePath, disabled: multiSelected, run: () => copy(relative) },
      { id: 'reveal-in-os', label: revealLabel, disabled: multiSelected, run: () => void invoke('fs_reveal_in_os', { path: target }).catch(error => setError(errorMessage(error))) },
      ...(file ? [
        { type: 'separator' as const, id: 'sep-danger' },
        { id: 'delete', label: labels.deleteItem, run: () => void (multiSelected ? removeEntries(chosen) : removeEntry(target)) },
      ] : []),
    ]));
  }

  const rootName = root?.split(/[/\\]/).filter(Boolean).at(-1) ?? root;
  return (
    <>
      <header className={window.__TAURI__ && /Mac/.test(navigator.platform) ? 'app-bar app-bar-macos' : 'app-bar'} data-tauri-drag-region>
        <div className="app-identity" data-tauri-drag-region>
          <img data-tauri-drag-region className="app-mark" src={appIcon} alt="" draggable={false} />
          <strong data-tauri-drag-region>sdedit</strong>
          {root && <span data-tauri-drag-region className="app-project" title={root}>{rootName}</span>}
        </div>
        {root && <button className="search-trigger" onClick={() => setQuickOpen(true)}
          title={shortcutTooltip(labels['quick-open'], 'quick-open', mac)} aria-keyshortcuts={ariaShortcut('quick-open', mac)}>
          <Search aria-hidden="true" /><span>{labels.quickOpenShort}</span><kbd>{formatShortcut(getEffectiveShortcut('quick-open', mac), mac)}</kbd>
        </button>}
        <div className="app-actions" data-tauri-drag-region>
          {root && <button className="icon-button" title={shortcutTooltip(labels.explorer, 'toggle-explorer', mac)} aria-label={labels.explorer} aria-keyshortcuts={ariaShortcut('toggle-explorer', mac)} aria-pressed={sidebar}
            onClick={() => setSidebar(value => !value)}><PanelLeft aria-hidden="true" /></button>}
          {root && <button className="button-secondary" aria-label={labels['open-folder']} title={shortcutTooltip(labels['open-folder'], 'open-folder', mac)} aria-keyshortcuts={ariaShortcut('open-folder', mac)} onClick={chooseFolder} disabled={choosing}>
            <FolderOpen aria-hidden="true" /><span>{labels['open-folder']}</span>
          </button>}
        </div>
      </header>
      {error && <p className="notice" role="alert">{error}</p>}
      <div className="workspace">
        {root && sidebar && (
          <aside id="explorer" tabIndex={-1} onContextMenu={showExplorerMenu} aria-label={labels.explorer} style={{ width: sidebarWidth }}
            data-drop-target={dropTarget === root ? 'true' : undefined}
            onDragOver={event => {
              if (!event.dataTransfer.types.includes(workspacePathsType)) return;
              event.preventDefault();
              event.dataTransfer.dropEffect = 'move';
              setDropTarget(root);
            }}
            onDragLeave={event => {
              if (event.currentTarget === event.target && dropTarget === root) setDropTarget(undefined);
            }}
            onDrop={event => {
              const raw = event.dataTransfer.getData(workspacePathsType);
              if (!raw) return;
              event.preventDefault();
              setDropTarget(undefined);
              try {
                const parsed = JSON.parse(raw);
                if (Array.isArray(parsed)) void moveEntries(parsed.filter((p): p is string => typeof p === 'string'), root);
              } catch { /* ignore */ }
            }}
            onKeyDown={event => {
              const action = explorerKey(event, mac);
              if (action === 'cut' && selected.size) {
                event.preventDefault();
                setClipboard({ mode: 'cut', paths: [...selected] });
                return;
              }
              if (action === 'paste' && clipboard) {
                event.preventDefault();
                const target = pasteTarget();
                if (target) void pasteEntries(target);
                return;
              }
              // GU2: Escape cancels a pending cut. It only applies while the focus is in the Explorer.
              if (event.key !== 'Escape' || clipboard?.mode !== 'cut') return;
              event.preventDefault();
              setClipboard(undefined);
            }}
            onCopy={event => {
              if (!selected.size || window.getSelection()?.toString()) return;
              event.clipboardData.setData('text/plain', quotePaths([...selected]));
              event.preventDefault();
              // 切り取りの後にコピーした場合は、貼り付けもコピーになる
              setClipboard({ mode: 'copy', paths: [...selected] });
            }}>
            <div className="explorer-header">
              <h2>{labels.explorer}</h2>
              <div className="explorer-actions" role="group" aria-label={labels.explorerActions}>
                <button className="icon-button" title={shortcutTooltip(labels.newFile, 'new-file', mac)} aria-label={labels.newFile} aria-keyshortcuts={ariaShortcut('new-file', mac)} onClick={() => beginCreate('file')}><FilePlus2 aria-hidden="true" /></button>
                <button className="icon-button" title={shortcutTooltip(labels.newFolder, 'new-folder', mac)} aria-label={labels.newFolder} aria-keyshortcuts={ariaShortcut('new-folder', mac)} onClick={() => beginCreate('folder')}><FolderPlus aria-hidden="true" /></button>
              </div>
            </div>
            {gitTrusted === false && (
              <div className="explorer-git-notice" role="status">
                <span>{labels.gitDisabledUntilTrusted}</span>
                <button className="button-secondary" onClick={() => void enableGitFromExplorer()}>{labels.trustAction}</button>
              </div>
            )}
            <FileTree showHidden={showHidden} onMenu={showExplorerMenu} path={root} directories={directories} expanded={expanded} gitFiles={gitFiles} gitDirs={gitDirs}
              dropTarget={dropTarget} onDropTargetChange={setDropTarget} onDropPaths={(paths, dir) => void moveEntries(paths, dir)} cutPaths={cutPaths}
              toggle={toggleDirectory} open={(file, preview) => workspace.current?.openFile(file, preview)}
              selected={selected} select={(path, additive) => setSelected(previous => {
                if (!additive) return new Set([path]);
                const next = new Set(previous);
                if (!next.delete(path)) next.add(path);
                return next;
              })} />
          </aside>
        )}
        {root && sidebar && <SidebarResize width={sidebarWidth} onResize={setSidebarWidth} />}
        <Workspace key={workspaceVersion} ref={workspace} root={root}
          filesToOpen={pendingFiles}
          onFilesOpened={opened => setPendingFiles(files => files.filter(file => !opened.includes(file)))}
          openQuickly={() => setQuickOpen(true)}
          chooseFolder={chooseFolder}
          openRecentFolder={path => void openFolder(path)}
          removeRecentFolder={path => setRecentFolders(removeRecentWorkspace(path))}
          recentFolders={recentFolders}
          choosing={choosing} sidebarVisible={sidebar} sidebarWidth={sidebarWidth}
          toggleSidebar={root ? () => setSidebar(value => !value) : undefined}
          onRevealInExplorer={root ? revealInExplorer : undefined} />
      </div>
      <StatusBar
        root={root}
        gitBranch={gitBranch}
        gitTrusted={gitTrusted}
        onOpenGit={() => workspace.current?.runMenuAction('git-branches')}
        onTrustGit={() => void enableGitFromExplorer()}
        onOpenUsage={() => workspace.current?.runMenuAction('usage')}
        onOpenGoToLine={() => { if (getStatusBarSnapshot().editor) setGoToLineOpen(true); }}
      />
      {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
      {aboutOpen && <AboutDialog onClose={() => setAboutOpen(false)} />}
      {skillDialogOpen && <InstallSkillDialog onClose={() => setSkillDialogOpen(false)} />}
      {commandDialogOpen && <InstallCommandDialog onClose={() => setCommandDialogOpen(false)} />}
      {goToLineOpen && getStatusBarSnapshot().editor && (
        <GoToLineDialog
          maxLines={getStatusBarSnapshot().editor!.lineCount}
          initialLine={getStatusBarSnapshot().editor!.line}
          onJump={(line, column) => goToActiveEditorLine(line, column)}
          onClose={() => setGoToLineOpen(false)}
        />
      )}
      {paletteOpen && <CommandPalette commands={[
        ...paletteCommands.filter(command => root || command.availability === 'global')
          .map(command => ({
            id: command.id,
            label: labels[command.id],
            shortcut: formatShortcut(getEffectiveShortcut(command.id, mac), mac) ?? undefined,
          })),
        ...pluginRegistry.getCommands().map(command => ({ id: command.id, label: command.title })),
      ]}
        onClose={() => setPaletteOpen(false)} onRun={runCommand} />}
      {quickOpen && <QuickOpen recentFiles={workspace.current?.recentFiles()} onClose={() => setQuickOpen(false)}
        onOpen={file => workspace.current?.openFile(
          file,
          false,
          file.line ? { line: file.line, column: file.column ?? 1 } : undefined,
        )} />}
      {createEntry && <CreateEntry {...createEntry} onClose={() => setCreateEntry(undefined)}
        onCreate={entry => {
          if (createEntry.parent !== root) {
            setExpanded(previous => new Set([...previous, createEntry.parent]));
          }
          void readDirectory(createEntry.parent);
          if (createEntry.renameFrom) {
            workspace.current?.renamePath(createEntry.renameFrom.path, entry.path);
            refreshAfterMutation(createEntry.renameFrom.path);
          } else if (createEntry.kind === 'file') workspace.current?.openFile(entry);
          setCreateEntry(undefined);
        }} />}
    </>
  );
}

window.addEventListener('error', event => reportClientError('window.error', event.error ?? event.message));
window.addEventListener('unhandledrejection', event => reportClientError('unhandledrejection', event.reason));

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary>
    <App />
  </ErrorBoundary>,
);

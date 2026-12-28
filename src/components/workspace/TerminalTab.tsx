import { getDisplayLanguage, useDisplayLanguage } from '../../services/displayLanguage';
import { formatShortcut, getEffectiveShortcut, matchesAppShortcut, type AppCommandId } from '../../services/keybindingService';
import { getSettings, subscribeSettings } from '../../services/settings';
import { terminalThemes } from '../../services/editorThemes';
import { findTerminalMatches, stepMatchIndex } from '../../services/terminalSearch';
import { ContextMenu, copyText, menuAt, type ContextMenuState } from './ContextMenu';
import { ChevronDown, ChevronUp, X } from 'lucide-react';
import { Fragment, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { IDockviewPanelProps } from 'dockview-react';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import { WebglAddon } from '@xterm/addon-webgl';
import '@xterm/xterm/css/xterm.css';
import { Channel, errorMessage, getCurrentWebview, invoke, listen } from '../../services/tauriBridge';
import { TerminalOutputDecoder, type WorkspaceOutput } from '../../services/workspaceOutput';
import { terminalLinkProvider } from '../../services/terminalLinks';
import type { Attention, TerminalAttention } from '../../services/terminalAttention';
import { advanceActivity, ignoresBell, initialActivity, type TerminalActivity, type TerminalActivityEvent, type TerminalForeground, type TerminalLifecycleState, type TerminalStatusStore } from '../../services/terminalStatus';
import { workspacePathContains, type TerminalColor } from '../../services/workspaceState';
import type { WorksetVisibility } from '../../services/worksetModel';
import { formatTerminalOutput, registerTerminalInput, requestSend } from '../../services/agentMessage';
import { usageAgentForProcess, type UsageAgent } from '../../services/usage';
import { TerminalUsage } from './TerminalUsage';
import { portAddress } from '../../services/terminalPorts';
import { formatPastePreview, hasTerminalInputControls, quotePaths, takeWorkspacePathDrag, workspacePathsType } from '../../services/terminalPaste';

export type TerminalLaunch = { program: string; args: string[] };

type PtyEvent = ArrayBuffer | number[] | { type: 'exit'; exitCode: number | null };

type PtyMetadata = {
  cwd: string | null;
  process: string | null;
  gitBranch: string | null;
  gitWorktree: string | null;
  ports: number[] | null;
};

const emptyAttention = new Map<string, Attention>();
const noAttention = () => emptyAttention;
const noSubscription = () => () => {};

export function TerminalTab({ api, params }: IDockviewPanelProps<{ cwd: string; root?: string; initialSessionId?: string; customTitle?: string; terminalColor?: TerminalColor; launch?: TerminalLaunch; attention?: TerminalAttention; statuses?: TerminalStatusStore; output?: WorkspaceOutput; fallbackToRoot?: boolean; persistLayout?: () => void; openSource?: (source: { path: string; relativePath: string; line: number; column: number }) => void; worksetVisibility?: WorksetVisibility; startupDelayMs?: number; splitSelf?: (direction: 'right' | 'below') => void; closeSelf?: () => void }>) {
  const labels = useDisplayLanguage();
  const [copiedPort, setCopiedPort] = useState<number>();
  const copiedTimer = useRef<number | undefined>(undefined);
  const [context, setContext] = useState<ContextMenuState>();
  const sendSelectionRef = useRef<() => void>(() => undefined);
  const contextActions = useRef<() => ContextMenuState['items']>(() => []);
  const host = useRef<HTMLDivElement>(null);
  const surface = useRef<HTMLDivElement>(null);
  const terminalRef = useRef<Terminal | null>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const renameInputRef = useRef<HTMLInputElement>(null);
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [searchStatus, setSearchStatus] = useState<{ index: number; total: number }>({ index: -1, total: 0 });
  const [renameOpen, setRenameOpen] = useState(false);
  const [renameDraft, setRenameDraft] = useState(params.customTitle ?? '');
  const customTitleRef = useRef(params.customTitle ?? '');
  const updateTitleRef = useRef<() => void>(() => {});
  const [allowEnter, setAllowEnter] = useState(false);
  const allowEnterRef = useRef(false);
  const sessionIdRef = useRef<string>('');
  const [error, setError] = useState<string>();
  const [details, setDetails] = useState<Pick<PtyMetadata, 'gitBranch' | 'gitWorktree' | 'ports'>>();
  const [agent, setAgent] = useState<UsageAgent>();

  function toggleAllowEnter(next?: boolean) {
    const target = next ?? !allowEnterRef.current;
    allowEnterRef.current = target;
    setAllowEnter(target);
    if (window.__TAURI__ && sessionIdRef.current) {
      void invoke('set_terminal_allow_enter', { sessionId: sessionIdRef.current, allow: target }).catch(() => undefined);
    }
  }

  function applyCustomTitle(nextTitle: string) {
    const trimmed = nextTitle.trim();
    customTitleRef.current = trimmed;
    api.updateParameters({ customTitle: trimmed || undefined });
    updateTitleRef.current();
    params.persistLayout?.();
  }

  function applyTerminalColor(color: TerminalColor) {
    api.updateParameters({ terminalColor: color === 'default' ? undefined : color });
    params.persistLayout?.();
  }

  function runTerminalSearch(query: string, backwards: boolean, resetIndex = false) {
    const term = terminalRef.current;
    if (!term || !query) {
      setSearchStatus({ index: -1, total: 0 });
      term?.clearSelection();
      return;
    }
    const buffer = term.buffer.active;
    const lines: string[] = [];
    for (let i = 0; i < buffer.length; i += 1) {
      lines.push(buffer.getLine(i)?.translateToString(true) ?? '');
    }
    const matches = findTerminalMatches(lines, query, false);
    if (!matches.length) {
      setSearchStatus({ index: -1, total: 0 });
      term.clearSelection();
      return;
    }
    const nextIndex = stepMatchIndex(matches.length, resetIndex ? -1 : searchStatus.index, backwards);
    const match = matches[nextIndex];
    setSearchStatus({ index: nextIndex, total: matches.length });
    term.scrollToLine(Math.max(0, match.row - Math.floor(term.rows / 3)));
    term.select(match.column, match.row, match.length);
  }
  const attention = useSyncExternalStore(
    params.attention?.subscribe ?? noSubscription, params.attention?.getSnapshot ?? noAttention,
  ).get(api.id);
  const terminalStatus = useSyncExternalStore(
    params.statuses?.subscribe ?? noSubscription,
    () => params.statuses?.getSnapshot().get(api.id),
  );

  useEffect(() => {
    const element = host.current!;
    const cwd = params.cwd;
    if (!cwd) return;
    const openUrl = (url: string) => {
      if (/^https?:\/\//i.test(url)) void invoke('open_http_url', { url }).catch(error => {
        if (!disposed) setError(errorMessage(error));
      });
    };
    const isWorksetVisible = () => params.worksetVisibility?.isVisible() ?? true;
    const isRenderedVisible = () => api.isVisible && isWorksetVisible();
    const initialSettings = getSettings();
    const defaultTerminalFont = 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';
    const terminal = new Terminal({
      linkHandler: { activate: (event, url) => { if (event.metaKey || event.ctrlKey) openUrl(url); } },
      cursorBlink: isRenderedVisible(),
      fontSize: initialSettings.fontSize,
      fontFamily: initialSettings.terminalFontFamily || defaultTerminalFont,
      scrollback: initialSettings.scrollback,
      overviewRuler: { width: 8 },
      theme: terminalThemes[initialSettings.theme] ?? terminalThemes.dark,
    });
    const fit = new FitAddon();
    terminal.loadAddon(fit);
    terminal.open(surface.current!);
    terminalRef.current = terminal;
    let webglRenderer: WebglAddon | undefined;
    function updateRenderer(visible: boolean) {
      terminal.options.cursorBlink = visible;
      if (!visible) {
        webglRenderer?.dispose();
        webglRenderer = undefined;
        return;
      }
      if (webglRenderer) return;
      const renderer = new WebglAddon();
      try {
        terminal.loadAddon(renderer);
        webglRenderer = renderer;
        renderer.onContextLoss(() => {
          if (webglRenderer === renderer) webglRenderer = undefined;
          renderer.dispose();
        });
      } catch {
        renderer.dispose();
        // Keep xterm's default renderer when the WebView has no WebGL context.
      }
    }
    updateRenderer(isRenderedVisible());

    const sessionId = params.initialSessionId
      || Array.from(crypto.getRandomValues(new Uint32Array(4)), value => value.toString(16).padStart(8, '0')).join('');
    sessionIdRef.current = sessionId;
    allowEnterRef.current = false;
    setAllowEnter(false);
    api.updateParameters({ sessionId, initialSessionId: undefined });
    let unregisterInput: (() => void) | undefined;
    const events = new Channel<PtyEvent>();
    let decoder: TerminalOutputDecoder | undefined;
    let captureToken: object | undefined;
    const output = params.output;
    const channel = `Terminal ${api.id}`;
    function log(text: string) { output?.append(sessionId, channel, text); }
    let disposed = false;
    let ready = false;
    let exited = false;
    let operations = Promise.resolve();
    const startupInput: string[] = [];
    let startupInputLength = 0;
    let startupFailed = false;
    let terminalCwd = cwd;
    const windowsPaths = /^(?:[A-Za-z]:[\\/]|\\\\)/.test(cwd);
    let reportedCwd: string | undefined;
    let processName = '';
    let shellTitle = '';
    let metadataPending = false;
    let nextDetails = 0;
    const recentNotifications = new Map<Attention['kind'], number>();

    function reportWindowsCwd(path: string) {
      if (!windowsPaths || path.length > 8192 || !/^[A-Za-z]:[\\/]/.test(path) || /[\x00-\x1f]/.test(path)) return;
      const next = path.replaceAll('/', '\\');
      if (next !== reportedCwd) {
        reportedCwd = next;
        nextDetails = 0;
        setDetails(undefined);
        void refreshMetadata();
      }
    }

    // AG-15: 待機・実行中は前面のプロセス、ほかは合図で決める。Windows のシェルは合図があるまで表示しない
    let activity: TerminalActivity = initialActivity(
      params.launch || !/Windows/.test(navigator.userAgent) ? 'running' : undefined,
      params.launch ? `Launched ${params.launch.program}` : 'Terminal started',
    );
    let idleTimer: number | undefined;

    function publishState() {
      const { state, reason } = activity;
      if (!state) return;
      params.statuses?.upsert({
        panelId: api.id,
        sessionId,
        title: api.title || 'Terminal',
        state,
        reason,
      });
      if (window.__TAURI__) {
        void invoke('set_terminal_status', { sessionId, state }).catch(() => undefined);
      }
    }

    function applyActivity(event: TerminalActivityEvent) {
      const previous = activity;
      activity = advanceActivity(previous, event);
      if (activity.idleAt !== previous.idleAt) {
        window.clearTimeout(idleTimer);
        if (activity.idleAt !== undefined) {
          idleTimer = window.setTimeout(() => applyActivity({ type: 'tick', now: performance.now() }),
            Math.max(0, Math.ceil(activity.idleAt - performance.now()) + 1));
        }
      }
      if (activity.state !== previous.state || activity.reason !== previous.reason) publishState();
    }

    function reportForeground(foreground: TerminalForeground) {
      if (!disposed && !exited) applyActivity({ type: 'foreground', foreground, now: performance.now() });
    }

    function notify(kind: Attention['kind'], message: string) {
      const nextState: TerminalLifecycleState = kind === 'notice' ? 'waiting' : kind === 'completed' ? 'completed' : 'error';
      applyActivity({ type: 'signal', state: nextState, reason: message, now: performance.now() });
      const focused = document.hasFocus();
      if (api.isActive && api.isGroupActive && focused) return;
      params.attention?.set(api.id, { kind, message });
      const now = performance.now();
      if (!focused && now - (recentNotifications.get(kind) ?? -Infinity) >= 3000) {
        recentNotifications.set(kind, now);
        void invoke('notify_terminal_background', { kind }).catch(error => {
          if (!disposed) output?.append('system', 'System', `Could not send OS notification: ${errorMessage(error)}\n`);
        });
      }
    }

    function acknowledge() {
      if (isRenderedVisible() && api.isActive && api.isGroupActive && document.hasFocus()) params.attention?.set(api.id);
    }

    function updateTitle() {
      const custom = customTitleRef.current;
      const label = custom || [processName || shellTitle || 'Terminal', terminalCwd].filter(Boolean).join(' · ');
      if (api.title !== label) api.setTitle(label);
      params.statuses?.updateTitle(api.id, label);
      if (window.__TAURI__) {
        void invoke('set_terminal_title', { sessionId, title: label, isCustom: Boolean(custom) }).catch(() => undefined);
      }
      if (api.getParameters()?.restoreCwd !== terminalCwd) {
        api.updateParameters({ restoreCwd: terminalCwd });
        params.persistLayout?.();
      }
    }
    updateTitleRef.current = updateTitle;

    let lastBackgroundMetadata = 0;
    async function refreshMetadata() {
      if (!ready || disposed || exited || !api.isVisible || metadataPending) return;
      const worksetVisible = isWorksetVisible();
      const now = performance.now();
      if (!worksetVisible && now - lastBackgroundMetadata < 5000) return;
      metadataPending = true;
      const includeDetails = worksetVisible && now >= nextDetails;
      const cwdHint = reportedCwd;
      try {
        const metadata = await invoke<PtyMetadata>('pty_metadata', { sessionId, includeDetails, reportedCwd: cwdHint });
        if (disposed || exited || cwdHint !== reportedCwd) return;
        if (!worksetVisible) lastBackgroundMetadata = performance.now();
        if (includeDetails) {
          nextDetails = performance.now() + 5000;
          setDetails({ gitBranch: metadata.gitBranch, gitWorktree: metadata.gitWorktree, ports: metadata.ports });
        } else if (metadata.cwd && metadata.cwd !== terminalCwd) {
          nextDetails = 0;
          setDetails(undefined);
        }
        terminalCwd = metadata.cwd ?? terminalCwd;
        processName = metadata.process ?? '';
        setAgent(usageAgentForProcess(metadata.process));
        updateTitle();
      } catch {
        // The session can end while the metadata request is in flight.
      } finally {
        metadataPending = false;
      }
    }

    const metadataTimer = window.setInterval(() => { void refreshMetadata(); }, 1000);
    updateTitle();
    publishState();
    const foregroundEvents = window.__TAURI__ && listen<TerminalForeground & { sessionId: string }>(
      'pty:foreground', ({ payload }) => { if (payload.sessionId === sessionId) reportForeground(payload); },
    ).catch(() => undefined);
    
    const enqueue = (command: string, args: object) => {
      operations = operations.then(async () => {
        if (!ready || exited || disposed) return;
        try {
          await invoke(command, { sessionId, ...args });
        } catch (error) {
          if (!disposed && !exited && errorMessage(error) !== 'session_ended') setError(errorMessage(error));
        }
      });
    };
    events.onmessage = event => {
      if (disposed) return;
      const capture = output?.terminalCapture();
      if (capture !== captureToken) {
        captureToken = capture;
        decoder = capture ? new TerminalOutputDecoder() : undefined;
      }
      if (event instanceof ArrayBuffer || Array.isArray(event)) {
        const bytes = event instanceof ArrayBuffer ? new Uint8Array(event) : Uint8Array.from(event);
        terminal.write(bytes, () => {
          if (!disposed) void invoke('pty_ack_output', { sessionId, bytes: bytes.byteLength }).catch(error => {
            if (!disposed && !exited) setError(errorMessage(error));
          });
        });
        if (decoder) log(decoder.decode(bytes));
      } else {
        exited = true;
        setAgent(undefined);
        unregisterInput?.();
        toggleAllowEnter(false);
        startupInput.length = 0;
        const message = '[Process exited' + (event.exitCode === null ? '' : ' with code ' + event.exitCode) + ']';
        terminal.writeln('\r\n' + message, () => {
          if (!disposed) notify(event.exitCode ? 'error' : 'completed', message);
        });
        if (decoder) log(decoder.decode() + '\n' + message + '\n');
      }
    };

    let creation: Promise<unknown> | undefined;
    function layout() {
      if (!api.isVisible || !element.clientWidth || !element.clientHeight) return;
      fit.fit();
      if (creation) return;
      const initialSize = { cols: terminal.cols, rows: terminal.rows };
      const { shellPath } = getSettings();
      const launch = params.launch;
      const shell = launch ? undefined : (shellPath || undefined);
      creation = invoke<string>('pty_create', {
        cwd, sessionId, ...initialSize, events, fallbackToRoot: params.fallbackToRoot, launch, shell,
      }).then(startedCwd => {
        if (disposed) return;
        ready = true;
        // すぐに終了した場合は、起動の応答より先に終了が届く
        if (!exited) unregisterInput = registerTerminalInput(sessionId, {
          panelId: api.id,
          bracketedPaste: () => terminal.modes.bracketedPasteMode,
          paste: text => terminal.paste(text),
        });
        // 購読より前の通知を取りこぼさないように、現在の前面を一度取得する
        void invoke<TerminalForeground | null>('pty_foreground', { sessionId })
          .then(foreground => { if (foreground) reportForeground(foreground); })
          .catch(() => undefined);
        for (const data of startupInput) enqueue('pty_write', { data });
        startupInput.length = 0;
        if (startedCwd && terminalCwd === cwd) {
          terminalCwd = startedCwd;
          updateTitle();
        }
        void refreshMetadata();
        if (initialSize.cols !== terminal.cols || initialSize.rows !== terminal.rows) {
          enqueue('pty_resize', { cols: terminal.cols, rows: terminal.rows });
        }
      }).catch(error => {
        startupFailed = true;
        startupInput.length = 0;
        if (!disposed) {
          const message = errorMessage(error);
          setError(message);
          output?.append('system', 'System', `Could not start ${channel}: ${message}\n`);
        }
      });
    }

    let confirmingPaste = false;
    async function paste(text: string) {
      if (!text || !ready || disposed || exited || confirmingPaste) return;
      if (hasTerminalInputControls(text)) {
        setError('Cannot paste text that contains terminal control characters.');
        return;
      }
      if (/[\r\n]/.test(text)) {
        confirmingPaste = true;
        try {
          const preview = formatPastePreview(text);
          if (!await invoke<boolean>('confirm_terminal_paste', { preview })) return;
        } catch (error) {
          if (!disposed && !exited) setError(errorMessage(error));
          return;
        } finally {
          confirmingPaste = false;
        }
        if (disposed || exited) return;
      }
      setError(undefined);
      api.setActive();
      terminal.focus();
      terminal.paste(text);
    }

    // AI3: 出力の選択範囲を、確認の画面へ渡す
    function sendSelection() {
      if (terminal.hasSelection()) requestSend({ text: formatTerminalOutput(api.title || 'Terminal', terminal.getSelection()), fromTerminal: true });
    }
    sendSelectionRef.current = sendSelection;

    contextActions.current = () => {
      const colorOptions: Array<[TerminalColor, string]> = [
        ['default', labels.colorDefault],
        ['blue', labels.colorBlue],
        ['green', labels.colorGreen],
        ['amber', labels.colorAmber],
        ['rose', labels.colorRose],
        ['purple', labels.colorPurple],
      ];
      const currentColor = (api.getParameters()?.terminalColor ?? params.terminalColor ?? 'default') as TerminalColor;
      const canRevealCwd = Boolean(terminalCwd && params.root && workspacePathContains(params.root, terminalCwd));
      const mac = /Mac/.test(navigator.platform);
      const keyFor = (id: AppCommandId) => formatShortcut(getEffectiveShortcut(id, mac), mac) ?? undefined;
      return [
        { id: 'terminal-find', label: labels.findInTerminal, shortcut: keyFor('terminal-find'), run: () => {
          setSearchOpen(true);
          requestAnimationFrame(() => searchInputRef.current?.focus());
        } },
        ...(params.splitSelf ? [
          { id: 'split-right', label: labels['split-right'], shortcut: keyFor('split-right'), run: () => params.splitSelf?.('right') },
          { id: 'split-below', label: labels['split-below'], shortcut: keyFor('split-below'), run: () => params.splitSelf?.('below') },
        ] : []),
        { type: 'separator', id: 'sep-edit' },
        { id: 'copy-selection', label: labels.copySelection, disabled: !terminal.hasSelection(),
          run: () => void copyText(terminal.getSelection()).catch(error => setError(errorMessage(error))) },
        { id: 'send-to-terminal', label: `${labels.sendToTerminal}…`, disabled: !terminal.hasSelection(), run: sendSelection },
        { id: 'paste', label: labels.paste, disabled: !ready || exited,
          run: () => void navigator.clipboard.readText().then(text => paste(text)).catch(error => setError(errorMessage(error))) },
        { id: 'select-all', label: labels.selectAll, run: () => terminal.selectAll() },
        { type: 'separator', id: 'sep-terminal-config' },
        { id: 'rename-terminal', label: labels.renameTerminal, run: () => {
          setRenameDraft(customTitleRef.current);
          setRenameOpen(true);
          requestAnimationFrame(() => renameInputRef.current?.focus());
        } },
        {
          type: 'submenu',
          id: 'terminal-color-menu',
          label: labels.terminalColor,
          items: colorOptions.map(([color, name]) => ({
            id: `terminal-color-${color}`,
            label: name,
            checked: currentColor === color,
            run: () => applyTerminalColor(color),
          })),
        },
        { id: 'toggle-enter-send', label: allowEnterRef.current ? labels.revokeEnterSend : labels.allowEnterSend,
          disabled: exited,
          run: () => toggleAllowEnter() },
        { type: 'separator', id: 'sep-paths' },
        { id: 'copy-terminal-id', label: labels.copyTerminalId,
          run: () => void copyText(sessionId).catch(error => setError(errorMessage(error))) },
        { id: 'copy-cwd', label: labels.copyWorkingDirectory, disabled: !terminalCwd,
          run: () => void copyText(terminalCwd).catch(error => setError(errorMessage(error))) },
        { id: 'reveal-cwd', label: labels.revealWorkingDirectory, disabled: !canRevealCwd,
          run: () => void invoke('fs_reveal_in_os', { path: terminalCwd }).catch(error => setError(errorMessage(error))) },
        { type: 'separator', id: 'sep-danger' },
        { id: 'clear-scrollback', label: labels.clearScrollback, run: () => terminal.clear() },
        ...(params.closeSelf ? [{ id: 'close-terminal', label: labels.closeTerminal, run: () => params.closeSelf?.() }] : []),
      ];
    };

    function onPaste(event: ClipboardEvent) {
      event.preventDefault();
      event.stopImmediatePropagation();
      paste(event.clipboardData?.getData('text/plain') ?? '');
    }

    function onDragOver(event: DragEvent) {
      if (event.dataTransfer?.types.some(type => type === workspacePathsType || type === 'text/plain')) {
        event.preventDefault();
        event.dataTransfer.dropEffect = 'copy';
        element.dataset.dropTarget = 'true';
      }
    }

    function clearDropTarget() {
      delete element.dataset.dropTarget;
    }

    function onDragLeave(event: DragEvent) {
      if (!(event.relatedTarget instanceof Node && element.contains(event.relatedTarget))) clearDropTarget();
    }

    function onDrop(event: DragEvent) {
      clearDropTarget();
      if (!event.dataTransfer || !event.dataTransfer.types.some(type => type === workspacePathsType || type === 'text/plain')) return;
      event.preventDefault();
      event.stopPropagation();
      const text = event.dataTransfer.types.includes(workspacePathsType)
        ? quotePaths(takeWorkspacePathDrag()) : event.dataTransfer.getData('text/plain');
      paste(text);
    }

    const nativeDrop = window.__TAURI__ && getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (disposed) return;
      if (payload.type === 'leave' || !isRenderedVisible()) {
        clearDropTarget();
        return;
      }
      // Wry's WKWebView reports AppKit points even though the Tauri payload calls them physical pixels.
      const scale = /Mac/.test(navigator.platform) ? 1 : devicePixelRatio;
      const target = document.elementFromPoint(payload.position.x / scale, payload.position.y / scale);
      const over = element.contains(target);
      clearDropTarget();
      if (payload.type === 'drop') {
        if (over) {
          const paths = payload.paths.length ? payload.paths : takeWorkspacePathDrag();
          if (/Windows/.test(navigator.userAgent) && paths.some(path => path.startsWith('\\\\?\\'))) {
            void invoke<string[]>('normalize_terminal_drop_paths', { paths })
              .then(normalized => paste(quotePaths(normalized)))
              .catch(error => { if (!disposed && !exited) setError(errorMessage(error)); });
          } else {
            void paste(quotePaths(paths));
          }
        }
      } else if (over) {
        element.dataset.dropTarget = 'true';
      }
    }).catch(() => undefined);

    const resize = new ResizeObserver(layout);
    resize.observe(element);
    const controlNotice = window.__TAURI__ && listen<Attention & { pane: string }>(
      'control:terminal-notify', ({ payload }) => {
        if (!disposed && payload.pane === sessionId) notify(payload.kind, payload.message || getDisplayLanguage().terminalNotification);
      },
    ).catch(() => undefined);

    const controlSend = window.__TAURI__ && listen<{ pane: string; text: string; enter?: boolean }>(
      'control:terminal-send', ({ payload }) => {
        if (!disposed && ready && !exited && payload.pane === sessionId) {
          terminal.paste(payload.text);
          if (payload.enter) {
            enqueue('pty_send_enter', {});
            applyActivity({ type: 'input', now: performance.now() });
          }
        }
      },
    ).catch(() => undefined);

    const subscriptions = [
      terminal.onBell(() => { if (!ignoresBell(activity)) notify('notice', getDisplayLanguage().terminalBell); }),
      terminal.parser.registerOscHandler(9, message => {
        if (message.startsWith('9;')) reportWindowsCwd(message.slice(2).replace(/^"(.*)"$/, '$1'));
        else if (!message.startsWith('4;')) notify('notice', message.trim() || getDisplayLanguage().terminalNotification);
        return true;
      }),
      terminal.parser.registerOscHandler(133, data => {
        const status = /^D;(\d+)(?:;|$)/.exec(data);
        if (status) {
          const code = Number(status[1]);
          notify(code ? 'error' : 'completed', getDisplayLanguage().commandExitedWithCode.replace('{code}', String(code)));
        }
        return false;
      }),
      terminal.parser.registerOscHandler(777, data => {
        const [command, ...parts] = data.split(';');
        if (command === 'notify') notify('notice', parts.filter(Boolean).join(' · ') || getDisplayLanguage().terminalNotification);
        return true;
      }),
      terminalLinkProvider(terminal, target => {
        if ('url' in target) {
          openUrl(target.url);
          return;
        }
        if (!params.openSource) return;
        void invoke<string>('resolve_terminal_file', { cwd: terminalCwd, path: target.path }).then(
          path => {
            if (!disposed) params.openSource?.({ ...target, path, relativePath: path });
          },
          error => { if (!disposed) setError(errorMessage(error)); },
        );
      }),
      terminal.onData(data => {
        if (ready) {
          enqueue('pty_write', { data });
          if (data.includes('\r')) {
            applyActivity({ type: 'input', now: performance.now() });
          }
        } else if (!exited && !disposed && !startupFailed && startupInputLength + data.length <= 65536) {
          startupInput.push(data);
          startupInputLength += data.length;
        }
      }),
      terminal.onResize(size => { if (ready) enqueue('pty_resize', size); }),
      terminal.onTitleChange(title => {
        shellTitle = title.trim();
        updateTitle();
      }),
      terminal.parser.registerOscHandler(7, data => {
        if (data.length > 8192) return true;
        try {
          const uri = new URL(data);
          if (uri.protocol === 'file:') {
            const path = decodeURIComponent(uri.pathname);
            if (windowsPaths) {
              if (!uri.hostname && path.startsWith('/')) reportWindowsCwd(path.slice(1));
              return true;
            }
            if (terminalCwd !== path) {
              nextDetails = 0;
              setDetails(undefined);
            }
            terminalCwd = path;
            updateTitle();
          }
        } catch {
          // Ignore malformed shell integration sequences.
        }
        return true;
      }),
      api.onDidVisibilityChange(({ isVisible }) => {
        updateRenderer(isVisible && isWorksetVisible());
        if (isVisible) layout();
      }),
      api.onDidFocusChange(event => { if (event.isFocused && isWorksetVisible()) { acknowledge(); terminal.focus(); } }),
      api.onDidActiveChange(acknowledge),
      api.onDidActiveGroupChange(acknowledge),
    ];
    const unsubscribeWorkset = params.worksetVisibility?.subscribe(() => {
      const visible = isRenderedVisible();
      updateRenderer(visible);
      if (visible) {
        layout();
        acknowledge();
        void refreshMetadata();
      }
    });
    const unsubscribeSettings = subscribeSettings(() => {
      const settings = getSettings();
      terminal.options.fontSize = settings.fontSize;
      terminal.options.fontFamily = settings.terminalFontFamily || defaultTerminalFont;
      terminal.options.scrollback = settings.scrollback;
      terminal.options.theme = terminalThemes[settings.theme] ?? terminalThemes.dark;
      layout();
    });
    window.addEventListener('focus', acknowledge);
    element.addEventListener('paste', onPaste, true);
    element.addEventListener('dragover', onDragOver);
    element.addEventListener('dragleave', onDragLeave);
    element.addEventListener('drop', onDrop);
    let startupTimer: number | undefined;
    if (!isWorksetVisible() && params.startupDelayMs && params.startupDelayMs > 0) {
      startupTimer = window.setTimeout(() => {
        if (!disposed) layout();
      }, params.startupDelayMs);
    } else {
      layout();
    }

    return () => {
      disposed = true;
      unregisterInput?.();
      if (startupTimer !== undefined) window.clearTimeout(startupTimer);
      unsubscribeWorkset?.();
      unsubscribeSettings();
      params.attention?.set(api.id);
      params.statuses?.remove(api.id);
      window.removeEventListener('focus', acknowledge);
      resize.disconnect();
      window.clearInterval(metadataTimer);
      window.clearTimeout(idleTimer);
      if (foregroundEvents) void foregroundEvents.then(unlisten => unlisten?.());
      subscriptions.forEach(subscription => subscription.dispose());
      element.removeEventListener('paste', onPaste, true);
      element.removeEventListener('dragover', onDragOver);
      element.removeEventListener('dragleave', onDragLeave);
      element.removeEventListener('drop', onDrop);
      void nativeDrop?.then(unlisten => unlisten?.());
      if (controlNotice) void controlNotice.then(unlisten => unlisten?.());
      if (controlSend) void controlSend.then(unlisten => unlisten?.());
      terminalRef.current = null;
      terminal.dispose();
      void creation?.then(() => invoke('pty_kill', { sessionId })).catch(() => undefined);
    };
  }, [api, params.cwd, params.output, params.fallbackToRoot, params.persistLayout, params.openSource, params.attention, params.launch]);

  useEffect(() => {
    const onPanelAction = (event: Event) => {
      const detail = (event as CustomEvent<{ panelId?: string; action?: string }>).detail;
      if (!detail || detail.panelId !== api.id || !(params.worksetVisibility?.isVisible() ?? true)) return;
      switch (detail.action) {
        case 'find':
        case 'terminal-find':
          setSearchOpen(true);
          requestAnimationFrame(() => searchInputRef.current?.focus());
          break;
        case 'rename-terminal':
          setRenameDraft(customTitleRef.current);
          setRenameOpen(true);
          requestAnimationFrame(() => renameInputRef.current?.focus());
          break;
        case 'send-to-terminal':
          sendSelectionRef.current();
          break;
        case 'clear-scrollback':
          terminalRef.current?.clear();
          break;
        default:
          if (detail.action?.startsWith('set-terminal-color:')) {
            applyTerminalColor(detail.action.slice('set-terminal-color:'.length) as TerminalColor);
          }
          break;
      }
    };
    window.addEventListener('sdedit:panel-action', onPanelAction);
    return () => window.removeEventListener('sdedit:panel-action', onPanelAction);
  }, [api.id]);

  return <div className="terminal-panel" data-attention={attention?.kind} onKeyDown={event => {
    const mac = /Mac/.test(navigator.platform);
    if (matchesAppShortcut(event.nativeEvent, 'terminal-find', mac)) {
      event.preventDefault();
      event.stopPropagation();
      setSearchOpen(true);
      requestAnimationFrame(() => searchInputRef.current?.focus());
    }
  }}>
    {error && <p className="notice" role="alert">{error}</p>}
    {renameOpen && (
      <form className="terminal-search" onSubmit={event => {
        event.preventDefault();
        applyCustomTitle(renameDraft);
        setRenameOpen(false);
        terminalRef.current?.focus();
      }}>
        <input
          ref={renameInputRef}
          aria-label={labels.renameTerminal}
          placeholder={labels.terminalNamePlaceholder}
          value={renameDraft}
          onChange={event => setRenameDraft(event.target.value)}
          onKeyDown={event => {
            if (event.key === 'Escape') {
              event.preventDefault();
              setRenameOpen(false);
              terminalRef.current?.focus();
            }
          }}
        />
        <button type="submit" className="button-primary">{labels.save}</button>
        <button type="button" className="icon-button" title={labels.close} aria-label={labels.close}
          onClick={() => { setRenameOpen(false); terminalRef.current?.focus(); }}>
          <X aria-hidden="true" />
        </button>
      </form>
    )}
    {searchOpen && (
      <div className="terminal-search" role="search" aria-label={labels.findInTerminal}>
        <input
          ref={searchInputRef}
          type="search"
          aria-label={labels.findInTerminal}
          placeholder={labels.findInTerminal}
          value={searchQuery}
          onChange={event => {
            const next = event.target.value;
            setSearchQuery(next);
            runTerminalSearch(next, true, true);
          }}
          onKeyDown={event => {
            if (event.key === 'Enter') {
              event.preventDefault();
              runTerminalSearch(searchQuery, event.shiftKey, false);
            } else if (event.key === 'Escape') {
              event.preventDefault();
              setSearchOpen(false);
              terminalRef.current?.clearSelection();
              terminalRef.current?.focus();
            }
          }}
        />
        <span className="terminal-search-count">
          {searchStatus.total > 0 ? `${searchStatus.index + 1} / ${searchStatus.total}` : searchQuery ? '0 / 0' : ''}
        </span>
        <button type="button" className="icon-button" title={labels.previousMatch} aria-label={labels.previousMatch}
          disabled={!searchQuery} onClick={() => runTerminalSearch(searchQuery, true, false)}>
          <ChevronUp aria-hidden="true" />
        </button>
        <button type="button" className="icon-button" title={labels.nextMatch} aria-label={labels.nextMatch}
          disabled={!searchQuery} onClick={() => runTerminalSearch(searchQuery, false, false)}>
          <ChevronDown aria-hidden="true" />
        </button>
        <button type="button" className="icon-button" title={labels.close} aria-label={labels.close}
          onClick={() => {
            setSearchOpen(false);
            terminalRef.current?.clearSelection();
            terminalRef.current?.focus();
          }}>
          <X aria-hidden="true" />
        </button>
      </div>
    )}
    {(terminalStatus || allowEnter || details?.gitWorktree || details?.gitBranch || Boolean(details?.ports?.length)) &&
      <div className="terminal-details" aria-label={labels.terminalDetails}>
        {terminalStatus && (
          <span
            className="terminal-state-badge"
            data-state={terminalStatus.state}
            title={terminalStatus.reason}
          >
            {terminalStatus.state === 'idle'
              ? labels.terminalStateIdle
              : terminalStatus.state === 'running'
              ? labels.terminalStateRunning
              : terminalStatus.state === 'waiting'
                ? labels.terminalStateWaiting
                : terminalStatus.state === 'completed'
                  ? labels.terminalStateCompleted
                  : labels.terminalStateError}
          </span>
        )}
        {allowEnter && (
          <button
            type="button"
            className="terminal-enter-badge"
            title={labels.enterSendAllowedTooltip}
            onClick={() => toggleAllowEnter(false)}
          >
            {labels.enterSendAllowedBadge}
          </button>
        )}
        {agent && <TerminalUsage agent={agent} />}
        {details?.gitBranch && <span title={`Git branch: ${details.gitBranch}`}>{details.gitBranch}</span>}
        {details?.gitWorktree && <span title={`Git worktree: ${details.gitWorktree}`}>{details.gitWorktree}</span>}
        {Boolean(details?.ports?.length) && <span className="terminal-ports">
          {labels.listeningPorts}: {details!.ports!.map((port, index) => <Fragment key={port}>
            {index > 0 && ', '}
            <button type="button" title={labels.copyPortAddress.replace('{address}', portAddress(port))}
              onClick={() => void copyText(portAddress(port)).then(() => {
                setCopiedPort(port);
                window.clearTimeout(copiedTimer.current);
                copiedTimer.current = window.setTimeout(setCopiedPort, 1500, undefined);
              }, error => setError(errorMessage(error)))}>{port}</button>
          </Fragment>)}
          {copiedPort !== undefined && <span role="status">{labels.copiedAddress.replace('{address}', portAddress(copiedPort))}</span>}
        </span>}
      </div>}
    <div className="terminal-host" ref={host} tabIndex={-1}
      onContextMenu={event => setContext(menuAt(event, contextActions.current()))}>
      <div className="terminal-surface" ref={surface} />
    </div>
    {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
  </div>;
}

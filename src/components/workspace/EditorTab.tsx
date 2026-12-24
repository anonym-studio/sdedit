import { useDisplayLanguage } from '../../services/displayLanguage';
import { ariaShortcut, bindingToCodeMirrorKey, formatShortcut, getEffectiveShortcut, getShortcutRevision, matchesAppShortcut, shortcutTooltip, subscribeShortcuts, type AppCommandId } from '../../services/keybindingService';
import { ContextMenu, copyText, menuAt, type ContextMenuState } from './ContextMenu';
import { RefreshCw, Save } from 'lucide-react';
import { lazy, Suspense, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { IDockviewPanelProps } from 'dockview-react';
import { Annotation, Compartment, EditorState, Transaction } from '@codemirror/state';
import { copyLineDown, indentWithTab, redo, redoDepth, toggleLineComment, undo, undoDepth } from '@codemirror/commands';
import { EditorView, keymap, type KeyBinding } from '@codemirror/view';
import { openSearchPanel } from '@codemirror/search';
import { basicSetup } from 'codemirror';
import { wordCompletion } from '../../services/wordCompletion';
import { ensureSyntaxTree, indentUnit, syntaxTree } from '@codemirror/language';
import { linter, setDiagnostics, type Diagnostic } from '@codemirror/lint';
import type { MarkdownTarget } from '../../services/markdownLinks';
import { errorMessage, invoke, listen } from '../../services/tauriBridge';
import { resolveEditorConfig, subscribeEditorConfigChange } from '../../services/editorConfig';
import { rainbowBrackets } from '../../services/bracketHighlight';
import { editorLanguage, languageOptions } from '../../services/editorLanguage';
import { indentGuides } from '../../services/indentGuides';
import { gitGutter, setGitBaseEffect } from '../../services/gitGutter';
import { detectIndentation, isImageFile, isJsoncFile, languageDisplayName, nextIndentSetting, type IndentSetting } from '../../services/editorMeta';
import { ImagePreview } from './ImagePreview';
import { createEditorAppearance } from '../../services/editorThemes';
import { getSettings, subscribeSettings, updateSettings } from '../../services/settings';
import { clearActiveEditorStatus, setActiveEditorStatus } from '../../services/statusBarStore';
import { type LanguageAction, type LanguageResult, type QuickFixAction, type RenamePlan, type SourceLocation } from '../../services/languageProtocol';
import { RenameSymbol } from './RenameSymbol';
import { ServerLanguageService } from '../../services/languageServer';
import { blameGutter } from '../../services/blameGutter';
import type { Blame } from '../../services/blameModel';
import { conflictMarkers } from '../../services/conflictMarkers';
import type { CommentStore } from '../../services/agentComments';
import { formatSelection, requestSend } from '../../services/agentMessage';
import { commentGutter, setCommentLinesEffect } from '../../services/commentGutter';
import { requestComment } from './AgentDialogs';
import { projectLanguageFeatures } from '../../services/editorLanguageFeatures';
import type { EditorLanguageService } from '../../services/languageService';
import type { EditorDocument } from '../../services/editorDocument';
import type { WorksetVisibility } from '../../services/worksetModel';

const MarkdownPreview = lazy(() => import('./MarkdownPreview'));

export type EditorParams = { file?: EditorDocument; path?: string; name?: string; root?: string; preview?: boolean; serviceFor?: (name: string) => EditorLanguageService | undefined; applyRename?: (plan: RenamePlan, revision: number) => Promise<void>; openSource?: (source: SourceLocation & { path: string }) => void; location?: { line: number; column: number }; worksetVisibility?: WorksetVisibility; splitRight?: () => void; openDiff?: () => void; anchor?: { id: string; seq: number }; openPath?: (target: MarkdownTarget) => Promise<boolean>; comments?: CommentStore; showCommit?: (hash: string) => void; openHistory?: () => void };
const noSubscription = () => () => {};
const sharedChange = Annotation.define<boolean>();

function syntaxDiagnostics(view: EditorView) {
  const tree = ensureSyntaxTree(view.state, view.state.doc.length, 30) ?? syntaxTree(view.state);
  const diagnostics: Diagnostic[] = [];
  tree.iterate({ enter(node) {
    if (node.type.isError) {
      diagnostics.push({ from: node.from, to: node.to, severity: 'error', message: 'Syntax error' });
    }
  } });
  return diagnostics;
}

export function EditorTab({ params, api }: IDockviewPanelProps<EditorParams>) {
  if (params.path && isImageFile(params.name ?? params.path)) {
    return <ImagePreview key={params.path} path={params.path} name={params.name ?? ''} root={params.root} />;
  }
  return params.file
    ? <EditorBody key={params.file.path} file={params.file} name={params.name ?? ''} root={params.root} location={params.location} languageService={params.serviceFor?.(params.name ?? params.file.path)} openSource={params.openSource} applyRename={params.applyRename} worksetVisibility={params.worksetVisibility} splitRight={params.splitRight} openDiff={params.openDiff} anchor={params.anchor} openPath={params.openPath} comments={params.comments} showCommit={params.showCommit} openHistory={params.openHistory} api={api} />
    : <p className="notice">Select a file in Explorer.</p>;
}

function EditorBody({ file, name, root, api, location, languageService, openSource, applyRename, worksetVisibility, splitRight, openDiff, anchor, comments, showCommit, openHistory, openPath }: {
  file: EditorDocument;
  name: string;
  root?: string;
  languageService?: EditorLanguageService;
  location?: EditorParams['location'];
  anchor?: EditorParams['anchor'];
  openPath?: EditorParams['openPath'];
  comments?: CommentStore;
  showCommit?: EditorParams['showCommit'];
  openHistory?: () => void;
  openSource?: EditorParams['openSource'];
  applyRename?: EditorParams['applyRename'];
  worksetVisibility?: WorksetVisibility;
  splitRight?: () => void;
  openDiff?: () => void;
  api: IDockviewPanelProps['api'];
}) {
  const labels = useDisplayLanguage();
  const mac = /Mac/.test(navigator.platform);
  useSyncExternalStore(subscribeShortcuts, getShortcutRevision);
  const snapshot = useSyncExternalStore(file.subscribe, file.getSnapshot);
  const showToolbar = useSyncExternalStore(subscribeSettings, getSettings).editorShowToolbar;
  const service = languageService;
  const server = service instanceof ServerLanguageService ? service : undefined;
  const revision = useSyncExternalStore(service?.subscribe ?? noSubscription, service?.getAnalysisRevision ?? (() => 0));
  // LS5: 使えない機能は、メニューを無効にして理由を示す
  const languageItem = (action: LanguageAction, label: string) => {
    const supported = service?.supports(action) ?? false;
    return { disabled: !supported, label: supported ? label : `${label} (${server?.live ? labels.languageServerUnsupported : labels.languageServerNotReady})` };
  };
  const [comparison, setComparison] = useState<{ content: string } | null>();
  const [comparisonError, setComparisonError] = useState<string>();
  const [copySaved, setCopySaved] = useState(false);
  const [analysis, setAnalysis] = useState<LanguageResult>();
  const [analysisError, setAnalysisError] = useState<string>();
  const typeDiagnostics = useRef<Diagnostic[]>([]);
  const [context, setContext] = useState<ContextMenuState>();
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView>(null);
  const [viewMode, setViewMode] = useState<'source' | 'split' | 'preview'>('source');
  const markdown = /\.(md|markdown)$/i.test(name);

  const [languageMessage, setLanguageMessage] = useState<string>();
  const [references, setReferences] = useState<SourceLocation[]>();
  const [quickFixes, setQuickFixes] = useState<QuickFixAction[]>();
  const actionSequence = useRef(0);

  const [blameOn, setBlameOn] = useState(false);
  const blameSlot = useRef(new Compartment());

  const [renameTarget, setRenameTarget] = useState<{ position: number; content: string }>();

  function goToSymbol(index: number) {
    const symbol = analysis?.symbols[index];
    const editor = view.current;
    if (!symbol || !editor) return;
    const line = editor.state.doc.line(symbol.line);
    const position = line.from + symbol.column - 1;
    editor.dispatch({ selection: { anchor: position }, effects: EditorView.scrollIntoView(position, { y: 'center' }) });
    editor.focus();
  }

  const normalizedRoot = root?.replace(/[/\\]+$/, '');
  const relativePath = normalizedRoot && (file.path.startsWith(normalizedRoot + '/') || file.path.startsWith(normalizedRoot + '\\'))
    ? file.path.slice(normalizedRoot.length + 1)
    : file.path;
  const commentPath = relativePath.replaceAll('\\', '/');

  // AI3: 選択範囲（なければカーソルの行）を、確認の画面へ渡す
  function sendSelection() {
    const state = view.current?.state;
    if (!state) return;
    const { from, to, empty } = state.selection.main;
    const first = state.doc.lineAt(from);
    // 次の行の先頭までの選択は、前の行までとして扱う
    const last = state.doc.lineAt(!empty && state.doc.lineAt(to).from === to ? to - 1 : to);
    requestSend({ text: formatSelection(relativePath, first.number, last.number, empty ? first.text : state.sliceDoc(from, to)) });
  }

  // AI2: カーソルの行へのコメント。既にある場合は編集する
  function commentOnLine(lineNumber?: number) {
    const state = view.current?.state;
    if (!comments || !state) return;
    const line = lineNumber === undefined ? state.doc.lineAt(state.selection.main.head) : state.doc.line(lineNumber);
    requestComment(comments.getSnapshot().find(item => !item.sent && item.relativePath === commentPath && item.line === line.number)
      ?? { relativePath: commentPath, line: line.number, text: line.text });
  }

  function canUse(action: LanguageAction) {
    if (service?.supports(action)) return true;
    if (service) setLanguageMessage(server?.live ? labels.languageServerUnsupported : labels.languageServerNotReady);
    return false;
  }

  function startRename() {
    const state = view.current?.state;
    if (state && canUse('rename')) setRenameTarget({ position: state.selection.main.head, content: state.doc.toString() });
  }

  function navigate(source: SourceLocation) {
    if (service) openSource?.({ ...source, path: service.absolutePath(source.relativePath) });
  }

  async function saveDocument() {
    if (file.getSnapshot().readOnly) return;
    if (getSettings().editorFormatOnSave && service?.supports('format') && view.current && file.getSnapshot().dirty) {
      await performLanguageAction('format');
    }
    await file.save();
  }

  async function requestQuickFixes() {
    const editor = view.current;
    if (!service || !editor || snapshot.readOnly || !canUse('codeFixes')) return;
    const sel = editor.state.selection.main;
    setLanguageMessage(undefined);
    setQuickFixes(undefined);
    try {
      const fixes = await service.request(file, editor.state.doc.toString(), 'codeFixes', {
        from: sel.from,
        to: sel.to,
      });
      if (!fixes.length) {
        setLanguageMessage(labels.noQuickFixes);
      } else {
        setQuickFixes(fixes);
      }
    } catch (error) {
      setLanguageMessage(errorMessage(error));
    }
  }

  function applyQuickFix(fix: QuickFixAction) {
    const editor = view.current;
    if (!editor) return;
    editor.dispatch({ changes: fix.edits, userEvent: 'input.complete' });
    setQuickFixes(undefined);
    editor.focus();
  }

  async function performLanguageAction(action: 'definition' | 'references' | 'format') {
    const editor = view.current;
    if (!service || !editor || !canUse(action)) return;
    const state = editor.state;
    const sourceRevision = service.getRevision();
    const request = ++actionSequence.current;
    setLanguageMessage(undefined);
    setReferences(undefined);
    const isCurrent = () => actionSequence.current === request && view.current === editor
      && editor.state.doc === state.doc && service.getRevision() === sourceRevision
      && (action === 'format' || editor.state.selection.main.head === state.selection.main.head);
    try {
      if (action === 'format') {
        const changes = await service.request(file, state.doc.toString(), 'format', undefined);
        if (!isCurrent()) return;
        if (changes.length) editor.dispatch({ changes, userEvent: 'input.format' });
        editor.focus();
        return;
      }
      const targets = await service.request(file, state.doc.toString(), action, state.selection.main.head);
      if (!isCurrent()) return;
      if (!targets.length) setLanguageMessage(action === 'definition' ? 'No workspace definition found.' : 'No workspace references found.');
      else if (action === 'definition' && targets.length === 1) navigate(targets[0]);
      else setReferences(targets);
    } catch (error) {
      if (isCurrent()) setLanguageMessage(errorMessage(error));
    }
  }

  useEffect(() => {
    const onPanelAction = (event: Event) => {
      const detail = (event as CustomEvent<{ panelId?: string; action?: string }>).detail;
      if (!detail || detail.panelId !== api.id || !(worksetVisibility?.isVisible() ?? true)) return;
      switch (detail.action) {
        case 'send-to-terminal': sendSelection(); break;
        case 'add-comment': commentOnLine(); break;
        case 'toggle-blame': if (showCommit) setBlameOn(current => !current); break;
        case 'find':
          if (view.current) {
            view.current.focus();
            openSearchPanel(view.current);
          }
          break;
        case 'rename-symbol':
          if (service) startRename();
          break;
        case 'format-document':
          if (service) void performLanguageAction('format');
          break;
        case 'quick-fix':
          if (service) void requestQuickFixes();
          break;
        case 'go-to-definition':
          if (service) void performLanguageAction('definition');
          break;
        case 'find-references':
          if (service) void performLanguageAction('references');
          break;
      }
    };
    window.addEventListener('sdedit:panel-action', onPanelAction);
    return () => window.removeEventListener('sdedit:panel-action', onPanelAction);
  });

  useEffect(() => {
    if (!snapshot.loaded || !host.current) return;
    const language = new Compartment();
    const appearance = new Compartment();
    const indentation = new Compartment();
    const guides = new Compartment();
    const appKeymap = new Compartment();
    const readAppKeymap = () => {
      const entries: Array<[string | null, KeyBinding['run']]> = [
        [bindingToCodeMirrorKey(getEffectiveShortcut('save', mac)), () => { void saveDocument(); return true; }],
        [bindingToCodeMirrorKey(getEffectiveShortcut('duplicate-line', mac)), copyLineDown],
        [bindingToCodeMirrorKey(getEffectiveShortcut('toggle-word-wrap', mac)), () => { updateSettings({ editorWordWrap: !getSettings().editorWordWrap }); return true; }],
        ...(service ? [
          [bindingToCodeMirrorKey(getEffectiveShortcut('rename-symbol', mac)), () => { startRename(); return true; }] as [string | null, KeyBinding['run']],
          [bindingToCodeMirrorKey(getEffectiveShortcut('go-to-definition', mac)), () => { void performLanguageAction('definition'); return true; }] as [string | null, KeyBinding['run']],
          [bindingToCodeMirrorKey(getEffectiveShortcut('find-references', mac)), () => { void performLanguageAction('references'); return true; }] as [string | null, KeyBinding['run']],
          [bindingToCodeMirrorKey(getEffectiveShortcut('format-document', mac)), () => { void performLanguageAction('format'); return true; }] as [string | null, KeyBinding['run']],
          [bindingToCodeMirrorKey(getEffectiveShortcut('quick-fix', mac)), () => { void requestQuickFixes(); return true; }] as [string | null, KeyBinding['run']],
        ] : []),
      ];
      const bindings: KeyBinding[] = [indentWithTab];
      for (const [key, run] of entries) {
        if (key) bindings.push({ key, run });
      }
      return keymap.of(bindings);
    };
    let currentIndent: IndentSetting = detectIndentation(file.getSnapshot().content, name);
    let currentLanguageId = 'auto';
    const indentExtension = (indent: IndentSetting) => [
      indentUnit.of(indent.kind === 'tabs' ? '\t' : ' '.repeat(indent.size)),
      EditorState.tabSize.of(indent.size),
    ];
    const readGuides = (indent: IndentSetting) =>
      getSettings().editorIndentGuides ? indentGuides(indent.size) : [];
    const readAppearance = () => {
      const settings = getSettings();
      return createEditorAppearance({
        theme: settings.editorTheme,
        fontSize: settings.editorFontSize,
        fontFamily: settings.editorFontFamily,
        wordWrap: settings.editorWordWrap,
        renderWhitespace: settings.editorRenderWhitespace,
      });
    };

    // 言語サーバーの診断は、表示中の内容に合わせて位置を求める
    const allDiagnostics = (editor: EditorView): Diagnostic[] => server?.live
      ? server.diagnosticsFor(file.path, editor.state.doc.toString())
      : [...syntaxDiagnostics(editor), ...typeDiagnostics.current];

    const loadLanguageExtension = (editor: EditorView, overrideId: string) => {
      void editorLanguage(name, file.getSnapshot().content, overrideId).then(support => {
        if (disposed) return;
        const extensions = support
          ? (isJsoncFile(name) || overrideId === 'jsonc'
            ? [support]
            : [support, linter(view => allDiagnostics(view))])
          : [];
        editor.dispatch({ effects: language.reconfigure(extensions) });
      }).catch(() => undefined);
    };

    const publishStatus = (editor: EditorView) => {
      if (!api.isActive || !(worksetVisibility?.isVisible() ?? true)) return;
      const state = editor.state;
      const main = state.selection.main;
      const line = state.doc.lineAt(main.head);
      const column = main.head - line.from + 1;
      api.updateParameters({ lastLocation: { line: line.number, column } });
      const selectedChars = state.selection.ranges.reduce((sum, range) => sum + Math.abs(range.to - range.from), 0);
      const detectedLabel = languageDisplayName(name, file.getSnapshot().content);
      const resolvedLabel = currentLanguageId === 'auto'
        ? detectedLabel
        : (languageOptions.find(opt => opt.id === currentLanguageId)?.label ?? detectedLabel);
      setActiveEditorStatus(
        {
          panelId: api.id,
          path: file.path,
          line: line.number,
          column: main.head - line.from + 1,
          lineCount: state.doc.lines,
          selectedChars,
          cursorCount: state.selection.ranges.length,
          indent: currentIndent,
          encoding: file.encoding,
          lineEnding: file.lineEnding,
          language: resolvedLabel,
          languageId: currentLanguageId,
          dirty: file.getSnapshot().dirty,
        },
        {
          goToLine: (targetLine, targetColumn) => {
            setViewMode(current => current === 'preview' ? 'source' : current);
            const clampedLine = editor.state.doc.line(Math.min(Math.max(1, targetLine), editor.state.doc.lines));
            const pos = Math.min(clampedLine.to, clampedLine.from + Math.max(0, targetColumn - 1));
            editor.dispatch({ selection: { anchor: pos }, effects: EditorView.scrollIntoView(pos, { y: 'center' }) });
            editor.focus();
          },
          cycleIndent: () => {
            currentIndent = nextIndentSetting(currentIndent);
            editor.dispatch({
              effects: [
                indentation.reconfigure(indentExtension(currentIndent)),
                guides.reconfigure(readGuides(currentIndent)),
              ],
            });
            publishStatus(editor);
          },
          setLineEnding: ending => {
            file.setLineEnding(ending);
            publishStatus(editor);
          },
          setLanguage: nextId => {
            currentLanguageId = nextId;
            loadLanguageExtension(editor, nextId);
            publishStatus(editor);
          },
        },
      );
    };

    const editor = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: file.getSnapshot().content,
        extensions: [
          appKeymap.of(readAppKeymap()),
          blameSlot.current.of([]),
          snapshot.readOnly ? [] : conflictMarkers({ current: labels.useCurrent, incoming: labels.useIncoming, both: labels.useBoth }),
          comments ? commentGutter(labels.editComment, line => commentOnLine(line)) : [],
          basicSetup, gitGutter(labels.revertChange, () => file.getSnapshot().readOnly), rainbowBrackets(), appearance.of(readAppearance()), indentation.of(indentExtension(currentIndent)), guides.of(readGuides(currentIndent)), language.of([]),
          snapshot.readOnly ? [EditorState.readOnly.of(true), EditorView.editable.of(false)] : [],
          service && !snapshot.readOnly ? projectLanguageFeatures(service, file) : [],
          snapshot.readOnly ? [] : wordCompletion(name),
          EditorView.updateListener.of(update => {
            if (update.docChanged && !update.transactions.some(transaction => transaction.annotation(sharedChange))) {
              file.edit(update.changes, update.state.doc.toString(), editor);
              service?.changed();
              setReferences(undefined);
            }
            if (update.docChanged || update.selectionSet) publishStatus(update.view);
          }),
        ],
      }),
    });
    view.current = editor;
    const unsubscribe = file.subscribeView((changes, source) => {
      if (source === editor) return;
      editor.dispatch({ changes, annotations: [sharedChange.of(true), Transaction.addToHistory.of(source === undefined)] });
    });
    const unsubscribeDoc = file.subscribe(() => publishStatus(editor));
    const unsubscribeSettings = subscribeSettings(() => {
      editor.dispatch({
        effects: [
          appearance.reconfigure(readAppearance()),
          guides.reconfigure(readGuides(currentIndent)),
        ],
      });
    });
    const unsubscribeShortcuts = subscribeShortcuts(() => {
      editor.dispatch({
        effects: appKeymap.reconfigure(readAppKeymap()),
      });
    });
    const activeChange = api.onDidActiveChange(event => {
      if (event.isActive) publishStatus(editor);
    });
    const unsubscribeWorkset = worksetVisibility?.subscribe(() => {
      if (worksetVisibility.isVisible() && api.isActive) publishStatus(editor);
    });
    const focus = api.onDidFocusChange(event => {
      if (event.isFocused && (worksetVisibility?.isVisible() ?? true) && !editor.dom.parentElement?.hidden) {
        publishStatus(editor);
        editor.focus();
      }
    });
    const onBlur = () => {
      const current = file.getSnapshot();
      if (getSettings().editorAutoSave === 'onFocusChange' && current.dirty && !current.diskChanged && !current.saving) {
        void file.save();
      }
    };
    editor.contentDOM.addEventListener('blur', onBlur);
    if (api.isActive && (worksetVisibility?.isVisible() ?? true)) {
      publishStatus(editor);
      editor.focus();
    }

    let disposed = false;
    const applyWorkspaceEditorConfig = () => {
      if (!root) return;
      void resolveEditorConfig(file.path, root).then(config => {
        if (disposed) return;
        file.setEditorConfig(config);
        if (config.indentStyle || config.indentSize || config.tabWidth) {
          const kind = config.indentStyle === 'tab' ? 'tabs' : config.indentStyle === 'space' ? 'spaces' : currentIndent.kind;
          const size = config.indentSize ?? config.tabWidth ?? currentIndent.size;
          currentIndent = { kind, size };
          editor.dispatch({
            effects: [
              indentation.reconfigure(indentExtension(currentIndent)),
              guides.reconfigure(readGuides(currentIndent)),
            ],
          });
        }
        publishStatus(editor);
      }).catch(() => undefined);
    };
    applyWorkspaceEditorConfig();
    const unsubscribeEditorConfig = root ? subscribeEditorConfigChange(applyWorkspaceEditorConfig) : undefined;
    loadLanguageExtension(editor, currentLanguageId);

    // E7: 信頼済み Git リポジトリなら HEAD 内容を取得して行番号横に差分マーカーを表示する
    const refreshGitBase = () => {
      if (!root || file.isUntitled) return;
      void invoke<boolean>('git_is_enabled').then(enabled => {
        if (disposed) return;
        if (!enabled) {
          editor.dispatch({ effects: setGitBaseEffect.of(null) });
          return;
        }
        return invoke<string | null>('git_head_content', { filePath: file.path }).then(base => {
          if (!disposed) editor.dispatch({ effects: setGitBaseEffect.of(base) });
        });
      }).catch(() => undefined);
    };
    refreshGitBase();
    const gitSub = root
      ? listen<string>('git:changed', ({ payload }) => { if (!disposed && payload === root) refreshGitBase(); })
      : undefined;
    void gitSub?.catch(() => undefined);

    return () => {
      disposed = true;
      void gitSub?.then(unlisten => unlisten()).catch(() => undefined);
      unsubscribeEditorConfig?.();
      editor.contentDOM.removeEventListener('blur', onBlur);
      activeChange.dispose();
      unsubscribeWorkset?.();
      unsubscribeDoc();
      unsubscribeSettings();
      unsubscribeShortcuts();
      focus.dispose();
      unsubscribe();
      clearActiveEditorStatus(api.id);
      view.current = null;
      editor.destroy();
    };
  }, [api, file, name, root, snapshot.loaded, snapshot.readOnly, service]);

  // GH2: 保存とコミットのたびに読み直す。編集中の行は、読み直すまで「未保存」と表示する
  useEffect(() => {
    if (!blameOn || !snapshot.loaded) return;
    let disposed = false;
    const load = async () => {
      try {
        const [disk, blame] = await Promise.all([
          invoke<{ content: string }>('fs_read_file', { path: file.path }),
          invoke<Blame>('git_blame', { filePath: file.path }),
        ]);
        if (!disposed) view.current?.dispatch({ effects: blameSlot.current.reconfigure(blameGutter(
          blame, disk.content.replace(/^\uFEFF/, ''), { unsaved: labels.blameUnsaved, uncommitted: labels.blameUncommitted }, hash => showCommit?.(hash),
        )) });
      } catch (error) {
        if (disposed) return;
        setLanguageMessage(errorMessage(error));
        setBlameOn(false);
      }
    };
    void load();
    const subscription = listen<string>('git:changed', ({ payload }) => { if (payload === root) void load(); });
    void subscription.catch(() => undefined);
    return () => {
      disposed = true;
      void subscription.then(stop => stop()).catch(() => undefined);
      view.current?.dispatch({ effects: blameSlot.current.reconfigure([]) });
    };
  }, [blameOn, file, root, snapshot.loaded, snapshot.readOnly, snapshot.dirty, file.diskRevision, service]);

  useEffect(() => {
    if (!comments || !snapshot.loaded) return;
    const update = () => view.current?.dispatch({ effects: setCommentLinesEffect.of(new Set(comments.getSnapshot()
      .filter(item => !item.sent && item.relativePath === commentPath).map(item => item.line))) });
    update();
    return comments.subscribe(update);
  }, [comments, commentPath, snapshot.loaded, snapshot.readOnly]);

  useEffect(() => {
    const editor = view.current;
    if (!server || !snapshot.loaded || !editor) return;
    editor.dispatch(setDiagnostics(editor.state, server.live
      ? server.diagnosticsFor(file.path, editor.state.doc.toString()) : syntaxDiagnostics(editor)));
  }, [file, server, revision, snapshot.loaded]);

  useEffect(() => {
    if (!service || server || !snapshot.loaded) return;
    let cancelled = false;
    if (typeDiagnostics.current.length && view.current) {
      view.current.dispatch(setDiagnostics(view.current.state, syntaxDiagnostics(view.current)));
    }
    typeDiagnostics.current = [];
    setAnalysis(undefined);
    setAnalysisError(undefined);
    const timer = window.setTimeout(async () => {
      try {
        const result = await service.analyze(file, snapshot.content);
        if (cancelled) return;
        typeDiagnostics.current = result.diagnostics;
        setAnalysis(result);
        if (view.current) {
          const editor = view.current;
          editor.dispatch(setDiagnostics(editor.state, [...syntaxDiagnostics(editor), ...result.diagnostics]));
        }
      } catch (error) {
        if (!cancelled) setAnalysisError(errorMessage(error));
      }
    }, 220);
    return () => { cancelled = true; window.clearTimeout(timer); };
  }, [file, service, revision, snapshot.loaded, snapshot.content]);

  useEffect(() => {
    if (!location || !snapshot.loaded || !view.current) return;
    setViewMode(current => current === 'preview' ? 'source' : current);
    const frame = requestAnimationFrame(() => {
      const editor = view.current;
      if (!editor) return;
      const line = editor.state.doc.line(Math.min(Math.max(1, location.line), editor.state.doc.lines));
      const position = Math.min(line.to, line.from + Math.max(0, location.column - 1));
      editor.dispatch({ selection: { anchor: position }, effects: EditorView.scrollIntoView(position, { y: 'center' }) });
      editor.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [location, snapshot.loaded]);

  // MD3: 見出しを指定したリンクから開いた場合は、プレビューで表示する
  useEffect(() => {
    if (anchor) setViewMode(current => current === 'source' ? 'preview' : current);
  }, [anchor?.seq]);

  // ED-04: 時間経過（1.5秒）による自動保存
  useEffect(() => {
    // まだないファイルは、利用者が保存するまで作らない（CL5）
    if (!snapshot.loaded || snapshot.readOnly || !snapshot.dirty || snapshot.diskChanged || snapshot.saving || file.isNew) return;
    if (getSettings().editorAutoSave !== 'afterDelay') return;
    const timer = window.setTimeout(() => {
      const current = file.getSnapshot();
      if (getSettings().editorAutoSave === 'afterDelay' && current.dirty && !current.diskChanged && !current.saving && !current.readOnly) {
        void saveDocument();
      }
    }, 1500);
    return () => window.clearTimeout(timer);
  }, [file, snapshot.loaded, snapshot.readOnly, snapshot.dirty, snapshot.diskChanged, snapshot.saving, snapshot.content]);

  return <div className="editor-panel" onKeyDown={event => {
    if (matchesAppShortcut(event.nativeEvent, 'save', /Mac/.test(navigator.platform))) {
      event.preventDefault();
      void saveDocument();
    }
  }}>
    {snapshot.loading && <p className="notice" role="status">{labels.loading}</p>}
    {snapshot.error && <div className="editor-notice">
      <p className="notice" role="alert">{snapshot.error}</p>
      {snapshot.diskChanged && snapshot.loaded && <>
        <button disabled={snapshot.saving} onClick={() => {
          setComparisonError(undefined);
          void file.diskVersion().then(setComparison, error => setComparisonError(errorMessage(error)));
        }}>{labels.compareWithDisk}</button>
        {(snapshot.dirty || snapshot.diskMissing) && <>
          <button disabled={snapshot.saving} onClick={() => {
            setCopySaved(false);
            void file.resolveConflict(true).then(setCopySaved);
          }}>{labels.saveACopy}</button>
          <button disabled={snapshot.saving} onClick={() => void file.resolveConflict(false)}>
            {snapshot.diskMissing ? labels.recreateFile : labels.replaceOrRecreateFile}
          </button>
        </>}
        <button disabled={snapshot.saving} onClick={() => void file.reload()}>{labels.reloadFromDisk}</button>
      </>}
    </div>}
    {snapshot.diskChanged && copySaved && <p className="notice" role="status">{labels.copySavedNotice}</p>}
    {snapshot.diskChanged && comparisonError && <p className="notice" role="alert">{comparisonError}</p>}
    {snapshot.diskChanged && comparison !== undefined && <section className="editor-conflict-comparison" aria-label={labels.compareWithDisk}>
      <header><button onClick={() => setComparison(undefined)}>{labels.closeComparison}</button></header>
      <div><strong>{labels.onDisk}</strong>{comparison ? <pre>{comparison.content}</pre> : <p>{labels.fileMissing}</p>}</div>
      <div><strong>{labels.yourEdits}</strong><pre>{snapshot.content}</pre></div>
    </section>}
    {languageMessage && <p className="notice" role="status">{languageMessage}</p>}
    {analysisError && <p className="notice" role="status">TypeScript analysis: {analysisError}</p>}
    {analysis?.limited && <p className="notice">TypeScript analysis is using a partial workspace snapshot.</p>}
    {snapshot.readOnly && <p className="notice" role="status">
      {snapshot.truncated ? `${labels.largeFileReadOnly} (${(snapshot.totalBytes / (1024 * 1024)).toFixed(2)} MiB)` : labels.outsideFolderReadOnly}
    </p>}
    {snapshot.hotExitSkipped && !snapshot.readOnly && <p className="notice" role="status">
      {labels.hotExitSkippedWarning}
    </p>}
    {snapshot.mixedLineEndings && !snapshot.readOnly && <p className="notice">{labels.mixedLineEndingsNotice}</p>}
    {snapshot.loaded && <>
      {(showToolbar || markdown) && <div className="editor-toolbar" data-compact={showToolbar ? undefined : 'true'}>
        {showToolbar && <div className="editor-toolbar-primary">
          <button disabled={snapshot.readOnly || !snapshot.dirty || snapshot.saving} onClick={() => void saveDocument()}>
            <Save aria-hidden="true" />{snapshot.saving ? labels.saving : labels.save}
          </button>
          <button className="icon-button" disabled={snapshot.saving} title={shortcutTooltip(labels.reloadFromDisk, 'reload-file', mac)} aria-label={labels.reloadFromDisk} aria-keyshortcuts={ariaShortcut('reload-file', mac)}
            onClick={() => void file.reload()}>
            <RefreshCw aria-hidden="true" />
          </button>
        </div>}
        {showToolbar && service && <div className="editor-language-actions">
          <button disabled={!service.supports('format')} title={languageItem('format', labels.formatDocument).label}
            onClick={() => void performLanguageAction('format')}>{labels.formatDocument}</button>
          <select aria-label={labels.symbolActions} value="" onChange={event => {
            if (event.target.value === 'rename') startRename();
            if (event.target.value === 'quickfix') void requestQuickFixes();
            if (event.target.value === 'references' || event.target.value === 'definition') void performLanguageAction(event.target.value);
          }}>
            <option value="" disabled>{labels.symbolActions}</option>
            <option value="quickfix" {...languageItem('codeFixes', labels.quickFix)}>{languageItem('codeFixes', labels.quickFix).label}</option>
            <option value="definition" {...languageItem('definition', labels.goToDefinition)}>{languageItem('definition', labels.goToDefinition).label}</option>
            <option value="references" {...languageItem('references', labels.findReferences)}>{languageItem('references', labels.findReferences).label}</option>
            <option value="rename" {...languageItem('rename', labels.renameSymbol)}>{languageItem('rename', labels.renameSymbol).label}</option>
          </select>
        </div>}
        {showToolbar && service && !server && <select className="editor-symbols" aria-label={labels.goToSymbol} value=""
          disabled={!analysis?.symbols.length} onChange={event => goToSymbol(Number(event.target.value))}>
          <option value="" disabled>{labels.goToSymbol}</option>
          {analysis?.symbols.map((symbol, index) => <option value={index} key={index}>{symbol.name}</option>)}
        </select>}
        {markdown && <div role="group" aria-label={labels.markdownView}>
          <button aria-pressed={viewMode === 'source'} onClick={() => { setViewMode('source'); requestAnimationFrame(() => view.current?.focus()); }}>{labels.source}</button>
          <button aria-pressed={viewMode === 'split'} onClick={() => { setViewMode('split'); requestAnimationFrame(() => view.current?.focus()); }}>{labels.splitView}</button>
          <button aria-pressed={viewMode === 'preview'} onClick={() => setViewMode('preview')}>{labels.preview}</button>
        </div>}
      </div>}
      {renameTarget && service && applyRename && <RenameSymbol file={file} target={renameTarget}
        service={service} apply={applyRename} onClose={() => setRenameTarget(undefined)} />}
      {quickFixes && <div className="editor-references" aria-label={labels.quickFix}>
        <button onClick={() => setQuickFixes(undefined)}>{labels.closeResults}</button>
        <ol className="search-results">
          {quickFixes.map((fix, index) => <li key={index}>
            <button onClick={() => applyQuickFix(fix)}>
              <strong>{fix.description}</strong>
            </button>
          </li>)}
        </ol>
      </div>}
      {references && <div className="editor-references" aria-label={labels.findReferences}>
        <button onClick={() => setReferences(undefined)}>{labels.closeResults}</button>
        <ol className="search-results">
          {references.map((source, index) => <li key={index}>
            <button onClick={() => { setReferences(undefined); navigate(source); }}>
              <strong>{source.relativePath}:{source.line}:{source.column}</strong>
            </button>
          </li>)}
        </ol>
      </div>}
      <div className={viewMode === 'split' && markdown ? 'editor-body editor-body-split' : 'editor-body'}>
        <div className="editor-source" ref={host} hidden={markdown && viewMode === 'preview'} onContextMenu={event => {
          const editor = view.current;
          if (!editor) return;
          const selection = editor.state.selection.main;
          const settings = getSettings();
          const lineNumber = editor.state.doc.lineAt(selection.head).number;
          const revealLabel = /Mac/.test(navigator.platform)
            ? labels.revealInFinder
            : /Windows/.test(navigator.userAgent)
              ? labels.revealInExplorer
              : labels.revealInFileManager;
          const keyFor = (id: AppCommandId) => formatShortcut(getEffectiveShortcut(id, mac), mac) ?? undefined;
          setContext(menuAt(event, [
            { id: 'find', label: labels.find, shortcut: keyFor('find'), run: () => { editor.focus(); openSearchPanel(editor); } },
            { id: 'go-to-line', label: labels['go-to-line'], shortcut: keyFor('go-to-line'), run: () => window.dispatchEvent(new CustomEvent('sdedit:open-go-to-line')) },
            ...(splitRight ? [{ id: 'open-to-side', label: labels.openToSide, run: splitRight }] : []),
            ...(openDiff ? [{ id: 'show-git-changes', label: labels.showGitChanges, shortcut: keyFor('diff'), run: openDiff }] : []),
            ...(service ? [
              { type: 'separator' as const, id: 'sep-language' },
              { id: 'go-to-definition', ...languageItem('definition', labels.goToDefinition), shortcut: keyFor('go-to-definition'), run: () => void performLanguageAction('definition') },
              { id: 'find-references', ...languageItem('references', labels.findReferences), shortcut: keyFor('find-references'), run: () => void performLanguageAction('references') },
              { id: 'rename-symbol', ...languageItem('rename', `${labels.renameSymbol}…`), shortcut: keyFor('rename-symbol'), run: startRename },
              { id: 'quick-fix', ...languageItem('codeFixes', labels.quickFix), shortcut: keyFor('quick-fix'), run: () => void requestQuickFixes() },
              { id: 'format-document', ...languageItem('format', labels.formatDocument), shortcut: keyFor('format-document'), run: () => void performLanguageAction('format') },
              // GU3: the symbol list is only in the toolbar, so offer it here while the toolbar is hidden.
              ...(!showToolbar && analysis?.symbols.length ? [{
                type: 'submenu' as const, id: 'go-to-symbol', label: labels.goToSymbol,
                items: analysis.symbols.map((symbol, index) => ({ id: `go-to-symbol-${index}`, label: symbol.name, run: () => goToSymbol(index) })),
              }] : []),
            ] : []),
            ...(showCommit ? [
              { id: 'file-history', label: labels['file-history'], shortcut: keyFor('file-history'), run: () => openHistory?.() },
              { id: 'toggle-blame', label: labels['toggle-blame'], shortcut: keyFor('toggle-blame'), checked: blameOn, run: () => setBlameOn(!blameOn) },
            ] : []),
            { type: 'separator', id: 'sep-agent' },
            { id: 'send-to-terminal', label: `${labels.sendToTerminal}…`, shortcut: keyFor('send-to-terminal'), run: sendSelection },
            ...(comments ? [{ id: 'add-comment', label: `${labels['add-comment']}…`, shortcut: keyFor('add-comment'), run: () => commentOnLine() }] : []),
            { type: 'separator', id: 'sep-edit' },
            { id: 'undo', label: labels.undo, disabled: undoDepth(editor.state) === 0, run: () => { undo(editor); editor.focus(); } },
            { id: 'redo', label: labels.redo, disabled: redoDepth(editor.state) === 0, run: () => { redo(editor); editor.focus(); } },
            { id: 'toggle-line-comment', label: labels.toggleLineComment, run: () => { toggleLineComment(editor); editor.focus(); } },
            { type: 'separator', id: 'sep-clipboard' },
            { id: 'cut', label: labels.cut, disabled: selection.empty,
              run: () => void copyText(editor.state.sliceDoc(selection.from, selection.to)).then(() => {
                editor.dispatch({ changes: { from: selection.from, to: selection.to, insert: '' }, userEvent: 'delete.cut' });
              }).catch(error => setLanguageMessage(errorMessage(error))) },
            { id: 'copy', label: labels.copy, disabled: selection.empty,
              run: () => void copyText(editor.state.sliceDoc(selection.from, selection.to)).catch(error => setLanguageMessage(errorMessage(error))) },
            { id: 'paste', label: labels.paste,
              run: () => void navigator.clipboard.readText().then(text => {
                if (!text) return;
                const current = editor.state.selection.main;
                editor.dispatch({ changes: { from: current.from, to: current.to, insert: text }, userEvent: 'input.paste' });
                editor.focus();
              }).catch(error => setLanguageMessage(errorMessage(error))) },
            { id: 'select-all', label: labels.selectAll,
              run: () => {
                editor.dispatch({ selection: { anchor: 0, head: editor.state.doc.length } });
                editor.focus();
              } },
            { type: 'separator', id: 'sep-file' },
            { id: 'save', label: labels.save, shortcut: keyFor('save'), disabled: !snapshot.dirty || snapshot.saving, run: () => void file.save() },
            { id: 'reload-file', label: labels.reloadFromDisk, shortcut: keyFor('reload-file'), disabled: snapshot.saving, run: () => void file.reload() },
            { id: 'toggle-word-wrap', label: settings.editorWordWrap ? `${labels['toggle-word-wrap']} (${labels.wrapOn})` : `${labels['toggle-word-wrap']} (${labels.wrapOff})`,
              shortcut: keyFor('toggle-word-wrap'),
              run: () => updateSettings({ editorWordWrap: !settings.editorWordWrap }) },
            { id: 'toggle-whitespace', label: labels['toggle-whitespace'], shortcut: keyFor('toggle-whitespace'),
              run: () => updateSettings({ editorRenderWhitespace: !settings.editorRenderWhitespace }) },
            { type: 'separator', id: 'sep-paths' },
            { id: 'copy-file-path', label: labels.copyFilePath,
              run: () => void copyText(file.path).catch(error => setLanguageMessage(errorMessage(error))) },
            { id: 'copy-relative-path', label: labels.copyRelativePath,
              run: () => void copyText(relativePath).catch(error => setLanguageMessage(errorMessage(error))) },
            { id: 'copy-path-with-line', label: labels.copyPathWithLine,
              run: () => void copyText(`${relativePath}:${lineNumber}`).catch(error => setLanguageMessage(errorMessage(error))) },
            ...(file.external ? [] : [{ id: 'reveal-in-os', label: revealLabel,
              run: () => void invoke('fs_reveal_in_os', { path: file.path }).catch(error => setLanguageMessage(errorMessage(error))) }]),
          ], editor.contentDOM));
        }} />
        {markdown && (viewMode === 'preview' || viewMode === 'split') && <Suspense fallback={<p className="notice" role="status">{labels.loadingPreview}</p>}>
          <MarkdownPreview content={snapshot.content} path={file.path} root={root} anchor={anchor} openPath={openPath} />
        </Suspense>}
      </div>
      {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
    </>}
  </div>;
}

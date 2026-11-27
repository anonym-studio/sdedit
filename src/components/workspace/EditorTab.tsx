import { ContextMenu, copyText, menuAt, type ContextMenuState } from './ContextMenu';
import { tags } from '@lezer/highlight';
import { Save } from 'lucide-react';
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { IDockviewPanelProps } from 'dockview-react';
import { Annotation, Compartment, EditorState, Transaction } from '@codemirror/state';
import { copyLineDown } from '@codemirror/commands';
import { EditorView, keymap } from '@codemirror/view';
import { basicSetup } from 'codemirror';
import { ensureSyntaxTree, HighlightStyle, syntaxHighlighting, syntaxTree } from '@codemirror/language';
import { linter, setDiagnostics, type Diagnostic } from '@codemirror/lint';
import Markdown from 'react-markdown';
import rehypeSlug from 'rehype-slug';
import remarkGfm from 'remark-gfm';
import { errorMessage, invoke } from '../../services/tauriBridge';
import { editorLanguage } from '../../services/editorLanguage';
import { isTypeScriptOrJavaScript, type LanguageResult, type RenamePlan, type SourceLocation } from '../../services/languageProtocol';
import { RenameSymbol } from './RenameSymbol';
import { projectLanguageFeatures } from '../../services/editorLanguageFeatures';
import type { WorkspaceLanguageService } from '../../services/languageService';
import type { EditorDocument } from '../../services/editorDocument';

export type EditorParams = { file?: EditorDocument; path?: string; name?: string; preview?: boolean; languageService?: WorkspaceLanguageService; applyRename?: (plan: RenamePlan, revision: number) => Promise<void>; openSource?: (source: SourceLocation & { path: string }) => void; location?: { line: number; column: number } };
const sharedChange = Annotation.define<boolean>();

const theme = EditorView.theme({
  '&': { height: '100%', fontSize: '13px', color: '#e7e6ef' },
  '.cm-content': { fontFamily: 'ui-monospace, monospace', lineHeight: '1.55', paddingBlock: '8px' },
  '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: '#252631' },
  '.cm-cursor': { borderLeftColor: 'var(--accent)' },
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground': { backgroundColor: '#403952' },
  '.cm-scroller': { overflow: 'auto' },
  '.cm-gutters': { backgroundColor: 'var(--canvas)', borderRight: '1px solid var(--line)' },
}, { dark: true });

const syntaxColors = HighlightStyle.define([
  { tag: [tags.keyword, tags.modifier, tags.operatorKeyword], color: '#c5b7ff' },
  { tag: [tags.string, tags.regexp], color: '#afd7a8' },
  { tag: [tags.number, tags.bool, tags.null, tags.atom], color: '#f2bf95' },
  { tag: [tags.typeName, tags.className], color: '#f0d795' },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: '#a9c9fa' },
  { tag: [tags.comment, tags.meta, tags.processingInstruction], color: '#9794a7' },
  { tag: tags.heading, color: '#d4caff', fontWeight: 'bold' },
  { tag: tags.link, color: '#a9c9fa', textDecoration: 'underline' },
  { tag: tags.emphasis, fontStyle: 'italic' },
  { tag: tags.strong, fontWeight: 'bold' },
  { tag: tags.strikethrough, textDecoration: 'line-through' },
  { tag: tags.invalid, color: '#ffbcac' },
]);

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
  return params.file
    ? <EditorBody key={params.file.path} file={params.file} name={params.name ?? ''} location={params.location} languageService={params.languageService} openSource={params.openSource} applyRename={params.applyRename} api={api} />
    : <p className="notice">Select a file in Explorer.</p>;
}

function EditorBody({ file, name, api, location, languageService, openSource, applyRename }: {
  file: EditorDocument;
  name: string;
  languageService?: WorkspaceLanguageService;
  location?: EditorParams['location'];
  openSource?: EditorParams['openSource'];
  applyRename?: EditorParams['applyRename'];
  api: IDockviewPanelProps['api'];
}) {
  const snapshot = useSyncExternalStore(file.subscribe, file.getSnapshot);
  const service = isTypeScriptOrJavaScript(name) ? languageService : undefined;
  const revision = useSyncExternalStore(service?.subscribe ?? (() => () => {}), service?.getRevision ?? (() => 0));
  const [comparison, setComparison] = useState<{ content: string } | null>();
  const [comparisonError, setComparisonError] = useState<string>();
  const [copySaved, setCopySaved] = useState(false);
  const [analysis, setAnalysis] = useState<LanguageResult>();
  const [analysisError, setAnalysisError] = useState<string>();
  const typeDiagnostics = useRef<Diagnostic[]>([]);
  const [context, setContext] = useState<ContextMenuState>();
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView>(null);
  const [preview, setPreview] = useState(false);
  const [linkError, setLinkError] = useState<string>();
  const previewHost = useRef<HTMLDivElement>(null);
  const markdown = /\.(md|markdown)$/i.test(name);

  const [languageMessage, setLanguageMessage] = useState<string>();
  const [references, setReferences] = useState<SourceLocation[]>();
  const actionSequence = useRef(0);

  const [renameTarget, setRenameTarget] = useState<{ position: number; content: string }>();

  function startRename() {
    const state = view.current?.state;
    if (state) setRenameTarget({ position: state.selection.main.head, content: state.doc.toString() });
  }

  function navigate(source: SourceLocation) {
    if (service) openSource?.({ ...source, path: service.absolutePath(source.relativePath) });
  }

  async function performLanguageAction(action: 'definition' | 'references' | 'format') {
    const editor = view.current;
    if (!service || !editor) return;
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
    if (!snapshot.loaded || !host.current) return;
    const language = new Compartment();
    const editor = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: file.getSnapshot().content,
        extensions: [
          keymap.of([
            { key: 'Mod-s', run: () => { void file.save(); return true; } },
            { key: 'Mod-Shift-d', run: copyLineDown },
            ...(service ? [
              { key: 'F2', run: () => { startRename(); return true; } },
              { key: 'F12', run: () => { void performLanguageAction('definition'); return true; } },
              { key: 'Shift-F12', run: () => { void performLanguageAction('references'); return true; } },
              { key: 'Alt-Shift-f', run: () => { void performLanguageAction('format'); return true; } },
            ] : []),
          ]),
          basicSetup, theme, syntaxHighlighting(syntaxColors), language.of([]),
          service ? projectLanguageFeatures(service, file) : [],
          EditorView.updateListener.of(update => {
            if (update.docChanged && !update.transactions.some(transaction => transaction.annotation(sharedChange))) {
              file.edit(update.changes, update.state.doc.toString(), editor);
              service?.changed();
              setReferences(undefined);
            }
          }),
        ],
      }),
    });
    view.current = editor;
    const unsubscribe = file.subscribeView((changes, source) => {
      if (source === editor) return;
      editor.dispatch({ changes, annotations: [sharedChange.of(true), Transaction.addToHistory.of(source === undefined)] });
    });
    const focus = api.onDidFocusChange(event => {
      if (event.isFocused && !editor.dom.parentElement?.hidden) editor.focus();
    });
    if (api.isActive) editor.focus();

    let disposed = false;
    void editorLanguage(name).then(support => {
      if (!disposed && support) editor.dispatch({ effects: language.reconfigure([support, linter(editor => [...syntaxDiagnostics(editor), ...typeDiagnostics.current])]) });
    }).catch(() => undefined);

    return () => {
      disposed = true;
      focus.dispose();
      unsubscribe();
      view.current = null;
      editor.destroy();
    };
  }, [api, file, name, snapshot.loaded, service]);

  useEffect(() => {
    if (!service || !snapshot.loaded) return;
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
    setPreview(false);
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

  return <div className="editor-panel" onKeyDown={event => {
    if ((event.metaKey || event.ctrlKey) && !event.shiftKey && !event.altKey && event.key === 's' && !event.defaultPrevented) {
      event.preventDefault();
      void file.save();
    }
  }}>
    {snapshot.loading && <p className="notice" role="status">Loading…</p>}
    {snapshot.error && <div className="editor-notice">
      <p className="notice" role="alert">{snapshot.error}</p>
      {snapshot.diskChanged && snapshot.loaded && <>
        <button disabled={snapshot.saving} onClick={() => {
          setComparisonError(undefined);
          void file.diskVersion().then(setComparison, error => setComparisonError(errorMessage(error)));
        }}>Compare with Disk</button>
        {snapshot.dirty && <>
          <button disabled={snapshot.saving} onClick={() => {
            setCopySaved(false);
            void file.resolveConflict(true).then(setCopySaved);
          }}>Save a Copy…</button>
          <button disabled={snapshot.saving} onClick={() => void file.resolveConflict(false)}>Replace or Re-create File…</button>
        </>}
        <button disabled={snapshot.saving} onClick={() => void file.reload()}>Reload from Disk</button>
      </>}
    </div>}
    {snapshot.diskChanged && copySaved && <p className="notice" role="status">Copy saved. This tab still holds your edits.</p>}
    {snapshot.diskChanged && comparisonError && <p className="notice" role="alert">{comparisonError}</p>}
    {snapshot.diskChanged && comparison !== undefined && <section className="editor-conflict-comparison" aria-label="Compare with Disk">
      <header><button onClick={() => setComparison(undefined)}>Close Comparison</button></header>
      <div><strong>On Disk</strong>{comparison ? <pre>{comparison.content}</pre> : <p>File missing</p>}</div>
      <div><strong>Your Edits</strong><pre>{snapshot.content}</pre></div>
    </section>}
    {languageMessage && <p className="notice" role="status">{languageMessage}</p>}
    {analysisError && <p className="notice" role="status">TypeScript analysis: {analysisError}</p>}
    {analysis?.limited && <p className="notice">TypeScript analysis is using a partial workspace snapshot.</p>}
    {snapshot.mixedLineEndings && <p className="notice">Mixed line endings will be normalized on save.</p>}
    {snapshot.loaded && <>
      <div className="editor-toolbar">
        <button disabled={!snapshot.dirty || snapshot.saving} onClick={() => void file.save()}>
          <Save aria-hidden="true" />{snapshot.saving ? 'Saving…' : 'Save'}
        </button>
        {service && <div className="editor-language-actions">
          <button onClick={() => void performLanguageAction('format')}>Format Document</button>
          <select aria-label="Symbol actions" value="" onChange={event => {
            if (event.target.value === 'rename') startRename();
            if (event.target.value === 'references' || event.target.value === 'definition') void performLanguageAction(event.target.value);
          }}>
            <option value="" disabled>Symbol Actions</option>
            <option value="definition">Go to Definition</option>
            <option value="references">Find References</option>
            <option value="rename">Rename Symbol</option>
          </select>
        </div>}
        {service && <select className="editor-symbols" aria-label="Go to Symbol" value=""
          disabled={!analysis?.symbols.length} onChange={event => {
            const symbol = analysis?.symbols[Number(event.target.value)];
            const editor = view.current;
            if (!symbol || !editor) return;
            const line = editor.state.doc.line(symbol.line);
            const position = line.from + symbol.column - 1;
            editor.dispatch({ selection: { anchor: position }, effects: EditorView.scrollIntoView(position, { y: 'center' }) });
            editor.focus();
          }}>
          <option value="" disabled>Go to Symbol</option>
          {analysis?.symbols.map((symbol, index) => <option value={index} key={index}>{symbol.name}</option>)}
        </select>}
        {markdown && <div role="group" aria-label="Markdown view">
          <button aria-pressed={!preview} onClick={() => { setPreview(false); requestAnimationFrame(() => view.current?.focus()); }}>Source</button>
          <button aria-pressed={preview} onClick={() => setPreview(true)}>Preview</button>
        </div>}
      </div>
      {renameTarget && service && applyRename && <RenameSymbol file={file} target={renameTarget}
        service={service} apply={applyRename} onClose={() => setRenameTarget(undefined)} />}
      {references && <div className="editor-references" aria-label="Symbol locations">
        <button onClick={() => setReferences(undefined)}>Close Results</button>
        <ol className="search-results">
          {references.map((source, index) => <li key={index}>
            <button onClick={() => { setReferences(undefined); navigate(source); }}>
              <strong>{source.relativePath}:{source.line}:{source.column}</strong>
            </button>
          </li>)}
        </ol>
      </div>}
      <div className="editor-source" ref={host} hidden={preview} onContextMenu={event => {
        const editor = view.current;
        if (!editor) return;
        const selection = editor.state.selection.main;
        setContext({ ...menuAt(event, [
          { label: 'Copy Selection', disabled: selection.empty,
            run: () => void copyText(editor.state.sliceDoc(selection.from, selection.to)).catch(error => setLanguageMessage(errorMessage(error))) },
          { label: 'Save', disabled: !snapshot.dirty || snapshot.saving, run: () => void file.save() },
          ...(service ? [
            { label: 'Go to Definition', run: () => void performLanguageAction('definition') },
            { label: 'Find References', run: () => void performLanguageAction('references') },
            { label: 'Rename Symbol…', run: startRename },
            { label: 'Format Document', run: () => void performLanguageAction('format') },
          ] : []),
        ]), anchor: editor.contentDOM });
      }} />
      {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
      {preview && <div className="markdown-preview" tabIndex={0} ref={previewHost}>
        {linkError && <p role="alert">{linkError}</p>}
        <Markdown remarkPlugins={[remarkGfm]} rehypePlugins={[[rehypeSlug, { prefix: 'md-' }]]}
          components={{
            img: ({ alt }) => <span>{alt}</span>,
            a: ({ children, href }) => {
              if (!href || !/^(#|https?:\/\/)/i.test(href)) return <span>{children}</span>;
              return <a href={href} onClick={event => {
                event.preventDefault();
                if (href.startsWith('#')) {
                  try {
                    const id = 'md-' + decodeURIComponent(href.slice(1));
                    previewHost.current?.querySelector(`#${CSS.escape(id)}`)?.scrollIntoView();
                  } catch {
                    // Ignore invalid fragment encoding.
                  }
                } else {
                  setLinkError(undefined);
                  void invoke('open_http_url', { url: href }).catch(error => setLinkError(errorMessage(error)));
                }
              }}>{children}</a>;
            },
          }}>
          {snapshot.content}
        </Markdown>
      </div>}
    </>}
  </div>;
}

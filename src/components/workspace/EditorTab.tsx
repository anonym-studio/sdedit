import { tags } from '@lezer/highlight';
import { Save } from 'lucide-react';
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { IDockviewPanelProps } from 'dockview-react';
import { Annotation, Compartment, EditorState, Transaction } from '@codemirror/state';
import { copyLineDown } from '@codemirror/commands';
import { EditorView, keymap } from '@codemirror/view';
import { basicSetup } from 'codemirror';
import { ensureSyntaxTree, HighlightStyle, syntaxHighlighting, syntaxTree } from '@codemirror/language';
import { linter, type Diagnostic } from '@codemirror/lint';
import Markdown from 'react-markdown';
import rehypeSlug from 'rehype-slug';
import remarkGfm from 'remark-gfm';
import { errorMessage, invoke } from '../../services/tauriBridge';
import { editorLanguage } from '../../services/editorLanguage';
import type { EditorDocument } from '../../services/editorDocument';

export type EditorParams = { file?: EditorDocument; path?: string; name?: string; preview?: boolean; location?: { line: number; column: number } };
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

const syntaxErrors = linter(view => {
  const tree = ensureSyntaxTree(view.state, view.state.doc.length, 30) ?? syntaxTree(view.state);
  const diagnostics: Diagnostic[] = [];
  tree.iterate({ enter(node) {
    if (node.type.isError) {
      diagnostics.push({ from: node.from, to: node.to, severity: 'error', message: 'Syntax error' });
    }
  } });
  return diagnostics;
});

export function EditorTab({ params, api }: IDockviewPanelProps<EditorParams>) {
  return params.file
    ? <EditorBody key={params.file.path} file={params.file} name={params.name ?? ''} location={params.location} api={api} />
    : <p className="notice">Select a file in Explorer.</p>;
}

function EditorBody({ file, name, api, location }: {
  file: EditorDocument;
  name: string;
  location?: EditorParams['location'];
  api: IDockviewPanelProps['api'];
}) {
  const snapshot = useSyncExternalStore(file.subscribe, file.getSnapshot);
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView>(null);
  const [preview, setPreview] = useState(false);
  const [linkError, setLinkError] = useState<string>();
  const previewHost = useRef<HTMLDivElement>(null);
  const markdown = /\.(md|markdown)$/i.test(name);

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
          ]),
          basicSetup, theme, syntaxHighlighting(syntaxColors), language.of([]),
          EditorView.updateListener.of(update => {
            if (update.docChanged && !update.transactions.some(transaction => transaction.annotation(sharedChange))) {
              file.edit(update.changes, update.state.doc.toString(), editor);
            }
          }),
        ],
      }),
    });
    view.current = editor;
    const unsubscribe = file.subscribeView((changes, source) => {
      if (source === editor) return;
      editor.dispatch({ changes, annotations: [sharedChange.of(true), Transaction.addToHistory.of(false)] });
    });
    const focus = api.onDidFocusChange(event => {
      if (event.isFocused && !editor.dom.parentElement?.hidden) editor.focus();
    });
    if (api.isActive) editor.focus();

    let disposed = false;
    void editorLanguage(name).then(support => {
      if (!disposed && support) editor.dispatch({ effects: language.reconfigure([support, syntaxErrors]) });
    }).catch(() => undefined);

    return () => {
      disposed = true;
      focus.dispose();
      unsubscribe();
      view.current = null;
      editor.destroy();
    };
  }, [api, file, name, snapshot.loaded]);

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
      {snapshot.diskChanged && snapshot.loaded &&
        <button disabled={snapshot.saving} onClick={() => void file.reload()}>Reload from Disk</button>}
    </div>}
    {snapshot.mixedLineEndings && <p className="notice">Mixed line endings will be normalized on save.</p>}
    {snapshot.loaded && <>
      <div className="editor-toolbar">
        <button disabled={!snapshot.dirty || snapshot.saving} onClick={() => void file.save()}>
          <Save aria-hidden="true" />{snapshot.saving ? 'Saving…' : 'Save'}
        </button>
        {markdown && <div role="group" aria-label="Markdown view">
          <button aria-pressed={!preview} onClick={() => { setPreview(false); requestAnimationFrame(() => view.current?.focus()); }}>Source</button>
          <button aria-pressed={preview} onClick={() => setPreview(true)}>Preview</button>
        </div>}
      </div>
      <div className="editor-source" ref={host} hidden={preview} />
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

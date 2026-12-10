import { useEffect, useRef, useState, type FormEvent } from 'react';
import { Search } from 'lucide-react';
import type { IDockviewPanelProps } from 'dockview-react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import type { WorkspaceEditFile } from '../../services/languageProtocol';
import { errorMessage, invoke } from '../../services/tauriBridge';
import { ContextMenu, copyText, menuAt, type ContextMenuState } from './ContextMenu';

export type SearchMatch = {
  path: string;
  relativePath: string;
  line: number;
  column: number;
  text: string;
  replacement?: { before: string; after: string } | null;
};

type SearchResult = { matches: SearchMatch[]; truncated: boolean; replacements: WorkspaceEditFile[] };

export function SearchTab({ api, params }: IDockviewPanelProps<{ openMatch: (match: SearchMatch) => void; openMatchToSide?: (match: SearchMatch) => void; applyReplacements(files: WorkspaceEditFile[]): Promise<void>; initialInclude?: string }>) {
  const labels = useDisplayLanguage();
  const input = useRef<HTMLInputElement>(null);
  const request = useRef(0);
  const [context, setContext] = useState<ContextMenuState>();
  const [query, setQuery] = useState('');
  const [replace, setReplace] = useState(false);
  const [replacement, setReplacement] = useState('');
  const [applied, setApplied] = useState(false);
  const [applying, setApplying] = useState(false);
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [wholeWord, setWholeWord] = useState(false);
  const [isRegex, setIsRegex] = useState(false);
  const [include, setInclude] = useState(params.initialInclude ?? '');
  const [exclude, setExclude] = useState('');
  const [result, setResult] = useState<SearchResult>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    const focus = api.onDidFocusChange(event => { if (event.isFocused) input.current?.focus(); });
    const paramSub = api.onDidParametersChange(() => {
      const nextInclude = api.getParameters()?.initialInclude;
      if (typeof nextInclude === 'string') {
        setInclude(nextInclude);
        input.current?.focus();
      }
    });
    if (api.isActive) input.current?.focus();
    return () => { focus.dispose(); paramSub.dispose(); request.current += 1; };
  }, [api]);

  function clearResult() {
    request.current += 1;
    setBusy(false);
    setResult(undefined);
    setError(undefined);
    setApplied(false);
  }

  async function apply() {
    if (applying || !result?.replacements.length || result.truncated) return;
    setApplying(true);
    setError(undefined);
    try {
      await params.applyReplacements(result.replacements);
      setResult(undefined);
      setApplied(true);
    } catch (error) {
      setResult(undefined);
      setError(errorMessage(error));
    } finally {
      setApplying(false);
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!query || applying) return;
    const version = ++request.current;
    setBusy(true);
    setApplied(false);
    setResult(undefined);
    setError(undefined);
    try {
      const response = await invoke<SearchResult>('search_text', {
        query,
        caseSensitive,
        wholeWord,
        isRegex,
        include: include.trim() || null,
        exclude: exclude.trim() || null,
        replacement: replace ? replacement : null,
      });
      if (version === request.current) setResult(response);
    } catch (error) {
      if (version === request.current) setError(errorMessage(error));
    } finally {
      if (version === request.current) setBusy(false);
    }
  }

  return <section className="search-panel" aria-label={labels.search}>
    <form className="search-form" onSubmit={submit}>
      <div className="search-query">
        <input ref={input} aria-label={labels.searchPlaceholder} placeholder={labels.searchPlaceholder} value={query}
          disabled={applying} onChange={event => { setQuery(event.target.value); clearResult(); }} />
        <button className="button-primary" type="submit" disabled={!query || applying}>
          <Search aria-hidden="true" />{replace ? labels.previewReplacements : labels.searchAction}
        </button>
      </div>
      <div className="search-options">
        <label><input type="checkbox" checked={caseSensitive} disabled={applying} onChange={event => { setCaseSensitive(event.target.checked); clearResult(); }} />{labels.matchCase}</label>
        <label><input type="checkbox" checked={wholeWord} disabled={applying} onChange={event => { setWholeWord(event.target.checked); clearResult(); }} />{labels.wholeWord}</label>
        <label><input type="checkbox" checked={isRegex} disabled={applying} onChange={event => { setIsRegex(event.target.checked); clearResult(); }} />{labels.regularExpression}</label>
        <label><input type="checkbox" checked={replace} disabled={applying} onChange={event => { setReplace(event.target.checked); clearResult(); }} />{labels.replaceToggle}</label>
      </div>
      <div className="search-filters">
        <input aria-label={labels.filesToInclude} placeholder={labels.filesToInclude} value={include}
          disabled={applying} onChange={event => { setInclude(event.target.value); clearResult(); }} />
        <input aria-label={labels.filesToExclude} placeholder={labels.filesToExclude} value={exclude}
          disabled={applying} onChange={event => { setExclude(event.target.value); clearResult(); }} />
      </div>
      {replace && <div className="search-query search-replacement">
        <input aria-label={labels.replaceWithPlaceholder} placeholder={labels.replaceWithPlaceholder} value={replacement} disabled={applying}
          onChange={event => { setReplacement(event.target.value); clearResult(); }} />
      </div>}
    </form>
    {applied && <p className="notice" role="status">Replacements applied to open editor buffers. Save the files to write them to disk.</p>}
    {busy && <p className="notice" role="status">{labels.searching}</p>}
    {error && <p className="notice" role="alert">{error}</p>}
    {result && <>
      <p className="notice" role="status">
        {result.truncated ? `Showing the first ${result.matches.length} matches`
          : result.matches.length ? `${result.matches.length} matches` : labels.noMatches}
      </p>
      {replace && result.truncated && <p className="notice">Narrow the search to preview all replacements before applying.</p>}
      {replace && !result.truncated && Boolean(result.replacements?.length) &&
        <button className="button-secondary search-apply" disabled={applying} onClick={() => void apply()}>
          {applying ? labels.checkingFiles : labels.applyReplacements}
        </button>}
      <div className="search-results">
        {Array.from(
          result.matches.reduce((groups, match) => {
            const list = groups.get(match.relativePath) ?? [];
            list.push(match);
            groups.set(match.relativePath, list);
            return groups;
          }, new Map<string, SearchMatch[]>()),
        ).map(([relativePath, matches]) => (
          <details className="search-file-group" open key={relativePath}>
            <summary title={relativePath}>
              <strong>{relativePath}</strong>
              <span>{matches.length}</span>
            </summary>
            <ol>
              {matches.map(match => <li key={`${match.path}:${match.line}:${match.column}`}>
                <button
                  onClick={() => params.openMatch(match)}
                  title={`${match.relativePath}:${match.line}:${match.column}`}
                  onContextMenu={event => setContext(menuAt(event, [
                    { id: 'open-match', label: labels.openFileItem, run: () => params.openMatch(match) },
                    ...(params.openMatchToSide ? [{ id: 'open-match-side', label: labels.openToSide, run: () => params.openMatchToSide?.(match) }] : []),
                    { type: 'separator', id: 'sep-copy' },
                    { id: 'copy-path-line', label: labels.copyPathWithLine, run: () => void copyText(`${match.relativePath}:${match.line}`).catch(err => setError(errorMessage(err))) },
                    { id: 'copy-content', label: labels.copyContent, run: () => void copyText(match.text).catch(err => setError(errorMessage(err))) },
                  ]))}
                >
                  <strong>{match.line}:{match.column}</strong>
                  <code>{match.text}</code>
                  {match.replacement && <code className="search-replacement-preview">
                    <del>{match.replacement.before || '∅'}</del> → <ins>{match.replacement.after || '∅'}</ins>
                  </code>}
                </button>
              </li>)}
            </ol>
          </details>
        ))}
      </div>
    </>}
    {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
  </section>;
}

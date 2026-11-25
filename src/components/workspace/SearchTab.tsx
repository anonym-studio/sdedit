import { useEffect, useRef, useState, type FormEvent } from 'react';
import { Search } from 'lucide-react';
import type { IDockviewPanelProps } from 'dockview-react';
import type { WorkspaceEditFile } from '../../services/languageProtocol';
import { errorMessage, invoke } from '../../services/tauriBridge';

export type SearchMatch = {
  path: string;
  relativePath: string;
  line: number;
  column: number;
  text: string;
  replacement?: { before: string; after: string } | null;
};

type SearchResult = { matches: SearchMatch[]; truncated: boolean; replacements: WorkspaceEditFile[] };

export function SearchTab({ api, params }: IDockviewPanelProps<{ openMatch: (match: SearchMatch) => void; applyReplacements(files: WorkspaceEditFile[]): Promise<void> }>) {
  const input = useRef<HTMLInputElement>(null);
  const request = useRef(0);
  const [query, setQuery] = useState('');
  const [replace, setReplace] = useState(false);
  const [replacement, setReplacement] = useState('');
  const [applied, setApplied] = useState(false);
  const [applying, setApplying] = useState(false);
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [isRegex, setIsRegex] = useState(false);
  const [result, setResult] = useState<SearchResult>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    const focus = api.onDidFocusChange(event => { if (event.isFocused) input.current?.focus(); });
    if (api.isActive) input.current?.focus();
    return () => { focus.dispose(); request.current += 1; };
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
      const response = await invoke<SearchResult>('search_text', { query, caseSensitive, isRegex, replacement: replace ? replacement : null });
      if (version === request.current) setResult(response);
    } catch (error) {
      if (version === request.current) setError(errorMessage(error));
    } finally {
      if (version === request.current) setBusy(false);
    }
  }

  return <section className="search-panel" aria-label="Workspace Search">
    <form className="search-form" onSubmit={submit}>
      <div className="search-query">
        <input ref={input} aria-label="Search text" placeholder="Search in files" value={query}
          disabled={applying} onChange={event => { setQuery(event.target.value); clearResult(); }} />
        <button className="button-primary" type="submit" disabled={!query || applying}>
          <Search aria-hidden="true" />{replace ? 'Preview Replacements' : 'Search'}
        </button>
      </div>
      <div className="search-options">
        <label><input type="checkbox" checked={caseSensitive} disabled={applying} onChange={event => { setCaseSensitive(event.target.checked); clearResult(); }} />Match case</label>
        <label><input type="checkbox" checked={isRegex} disabled={applying} onChange={event => { setIsRegex(event.target.checked); clearResult(); }} />Regular expression</label>
        <label><input type="checkbox" checked={replace} disabled={applying} onChange={event => { setReplace(event.target.checked); clearResult(); }} />Replace</label>
      </div>
      {replace && <div className="search-query search-replacement">
        <input aria-label="Replace with" placeholder="Replace with" value={replacement} disabled={applying}
          onChange={event => { setReplacement(event.target.value); clearResult(); }} />
      </div>}
    </form>
    {applied && <p className="notice" role="status">Replacements applied to open editor buffers. Save the files to write them to disk.</p>}
    {busy && <p className="notice" role="status">Searching…</p>}
    {error && <p className="notice" role="alert">{error}</p>}
    {result && <>
      <p className="notice" role="status">
        {result.truncated ? `Showing the first ${result.matches.length} matches`
          : result.matches.length ? `${result.matches.length} matches` : 'No matches'}
      </p>
      {replace && result.truncated && <p className="notice">Narrow the search to preview all replacements before applying.</p>}
      {replace && !result.truncated && Boolean(result.replacements?.length) &&
        <button className="button-secondary search-apply" disabled={applying} onClick={() => void apply()}>
          {applying ? 'Checking files…' : 'Apply Replacements'}
        </button>}
      <ol className="search-results">
        {result.matches.map(match => <li key={`${match.path}:${match.line}:${match.column}`}>
          <button onClick={() => params.openMatch(match)} title={match.relativePath}>
            <strong>{match.relativePath}:{match.line}:{match.column}</strong>
            <code>{match.text}</code>
            {match.replacement && <code className="search-replacement-preview">
              <del>{match.replacement.before || '∅'}</del> → <ins>{match.replacement.after || '∅'}</ins>
            </code>}
          </button>
        </li>)}
      </ol>
    </>}
  </section>;
}

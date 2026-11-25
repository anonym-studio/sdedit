import { useEffect, useRef, useState, type FormEvent } from 'react';
import { Search } from 'lucide-react';
import type { IDockviewPanelProps } from 'dockview-react';
import { errorMessage, invoke } from '../../services/tauriBridge';

export type SearchMatch = {
  path: string;
  relativePath: string;
  line: number;
  column: number;
  text: string;
};

type SearchResult = { matches: SearchMatch[]; truncated: boolean };

export function SearchTab({ api, params }: IDockviewPanelProps<{ openMatch: (match: SearchMatch) => void }>) {
  const input = useRef<HTMLInputElement>(null);
  const request = useRef(0);
  const [query, setQuery] = useState('');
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

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!query) return;
    const version = ++request.current;
    setBusy(true);
    setResult(undefined);
    setError(undefined);
    try {
      const response = await invoke<SearchResult>('search_text', { query, caseSensitive, isRegex });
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
          onChange={event => setQuery(event.target.value)} />
        <button className="button-primary" type="submit" disabled={!query}>
          <Search aria-hidden="true" />Search
        </button>
      </div>
      <div className="search-options">
        <label><input type="checkbox" checked={caseSensitive} onChange={event => setCaseSensitive(event.target.checked)} />Match case</label>
        <label><input type="checkbox" checked={isRegex} onChange={event => setIsRegex(event.target.checked)} />Regular expression</label>
      </div>
    </form>
    {busy && <p className="notice" role="status">Searching…</p>}
    {error && <p className="notice" role="alert">{error}</p>}
    {result && <>
      <p className="notice" role="status">
        {result.truncated ? `Showing the first ${result.matches.length} matches`
          : result.matches.length ? `${result.matches.length} matches` : 'No matches'}
      </p>
      <ol className="search-results">
        {result.matches.map(match => <li key={`${match.path}:${match.line}:${match.column}`}>
          <button onClick={() => params.openMatch(match)} title={match.relativePath}>
            <strong>{match.relativePath}:{match.line}:{match.column}</strong>
            <code>{match.text}</code>
          </button>
        </li>)}
      </ol>
    </>}
  </section>;
}

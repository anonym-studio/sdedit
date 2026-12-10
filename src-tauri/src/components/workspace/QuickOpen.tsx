import { useEffect, useRef, useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { parseQuickOpenQuery } from '../../services/editorMeta';
import { errorMessage, invoke } from '../../services/tauriBridge';

type Match = { name: string; path: string; relativePath: string; recent?: boolean };

export function QuickOpen({ recentFiles = [], onOpen, onClose }: {
  recentFiles?: Match[];
  onOpen(file: Match & { line?: number; column?: number }): void;
  onClose(): void;
}) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<Match[]>([]);
  const [active, setActive] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const parsed = parseQuickOpenQuery(query);

  useEffect(() => { dialog.current?.showModal(); }, []);
  useEffect(() => {
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const matches = await invoke<Match[]>('fs_find_files', { query: parsed.fileQuery });
        if (!cancelled) {
          if (!parsed.fileQuery && recentFiles.length) {
            const seen = new Set(recentFiles.map(item => item.path));
            const merged = [
              ...recentFiles.map(item => ({ ...item, recent: true })),
              ...matches.filter(item => !seen.has(item.path)),
            ];
            setResults(merged);
          } else {
            setResults(matches);
          }
          setActive(0);
        }
      } catch (error) {
        if (!cancelled) setError(errorMessage(error));
      } finally {
        if (!cancelled) setLoading(false);
      }
    }, 120);
    return () => { cancelled = true; window.clearTimeout(timer); };
  }, [parsed.fileQuery]);
  useEffect(() => {
    dialog.current?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' });
  }, [active, results]);

  const choose = (file: Match) => {
    onClose();
    onOpen({ ...file, line: parsed.line, column: parsed.column });
  };

  return <dialog className="workspace-dialog quick-open" ref={dialog} aria-label={labels.quickOpenShort}
    onCancel={event => { event.preventDefault(); onClose(); }}>
    <input autoFocus aria-label={labels.quickOpenPlaceholder} placeholder={labels.quickOpenPlaceholder}
      value={query} onChange={event => {
        setQuery(event.target.value);
        setLoading(true);
        setError(undefined);
        setActive(0);
      }} onKeyDown={event => {
        if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
          event.preventDefault();
          if (!loading && results.length) {
            const direction = event.key === 'ArrowDown' ? 1 : -1;
            setActive(index => (index + direction + results.length) % results.length);
          }
        } else if (event.key === 'Enter' && !loading && results[active]) {
          event.preventDefault();
          choose(results[active]);
        }
      }} />
    {error && <p role="alert">{error}</p>}
    {loading ? <p role="status">{labels.searching}</p> : !error && (
      results.length ? <ul>{results.map((file, index) => <li key={file.path}>
        <button aria-current={active === index ? 'true' : undefined} onClick={() => choose(file)}>
          <strong>{file.name}</strong>
          <span>{file.relativePath}</span>
          {file.recent && <em className="quick-open-badge">{labels.recentFile}</em>}
        </button>
      </li>)}</ul> : <p>{labels.noMatchingFiles}</p>
    )}
  </dialog>;
}

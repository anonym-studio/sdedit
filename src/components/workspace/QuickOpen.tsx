import { useEffect, useRef, useState } from 'react';
import { errorMessage, invoke } from '../../services/tauriBridge';

type Match = { name: string; path: string; relativePath: string };

export function QuickOpen({ onOpen, onClose }: {
  onOpen(file: Match): void;
  onClose(): void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<Match[]>([]);
  const [active, setActive] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();

  useEffect(() => { dialog.current?.showModal(); }, []);
  useEffect(() => {
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const matches = await invoke<Match[]>('fs_find_files', { query: query.trim() });
        if (!cancelled) {
          setResults(matches);
          setActive(0);
        }
      } catch (error) {
        if (!cancelled) setError(errorMessage(error));
      } finally {
        if (!cancelled) setLoading(false);
      }
    }, 120);
    return () => { cancelled = true; window.clearTimeout(timer); };
  }, [query]);
  useEffect(() => {
    dialog.current?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' });
  }, [active, results]);

  const choose = (file: Match) => {
    onClose();
    onOpen(file);
  };

  return <dialog className="workspace-dialog quick-open" ref={dialog} aria-label="Quick Open"
    onCancel={event => { event.preventDefault(); onClose(); }}>
    <input autoFocus aria-label="File name or path" placeholder="File name or path"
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
    {loading ? <p role="status">Searching…</p> : !error && (
      results.length ? <ul>{results.map((file, index) => <li key={file.path}>
        <button aria-current={active === index ? 'true' : undefined} onClick={() => choose(file)}>
          <strong>{file.name}</strong><span>{file.relativePath}</span>
        </button>
      </li>)}</ul> : <p>No matching files</p>
    )}
  </dialog>;
}

import { useEffect, useState, useSyncExternalStore } from 'react';
import { CircleAlert, TriangleAlert } from 'lucide-react';
import type { IDockviewPanelProps } from 'dockview-react';
import type { ProjectProblems, SourceLocation } from '../../services/languageProtocol';
import type { WorkspaceLanguageService } from '../../services/languageService';
import { errorMessage } from '../../services/tauriBridge';

type Props = {
  service: WorkspaceLanguageService;
  openSource(source: SourceLocation & { path: string }): void;
};

export function ProblemsTab({ api, params }: IDockviewPanelProps<Props>) {
  const { service, openSource } = params;
  const revision = useSyncExternalStore(service.subscribe, service.getRevision);
  const [visible, setVisible] = useState(api.isVisible);
  const [result, setResult] = useState<ProjectProblems>();
  const [error, setError] = useState<string>();
  const [filter, setFilter] = useState('all');

  useEffect(() => {
    setVisible(api.isVisible);
    const event = api.onDidVisibilityChange(({ isVisible }) => setVisible(isVisible));
    return () => event.dispose();
  }, [api]);

  useEffect(() => {
    if (!visible) return;
    let current = true;
    setResult(undefined);
    setError(undefined);
    const timer = window.setTimeout(() => {
      void service.problems().then(
        result => { if (current) setResult(result); },
        error => { if (current) setError(errorMessage(error)); },
      );
    }, 220);
    return () => { current = false; window.clearTimeout(timer); };
  }, [revision, service, visible]);

  const problems = result?.problems.filter(problem => filter === 'all' || problem.severity === filter);
  return <section className="search-panel problems-panel" aria-label="Workspace Problems">
    <div className="diff-toolbar">
      <label>Show <select value={filter} onChange={event => setFilter(event.target.value)}>
        <option value="all">Errors and warnings</option>
        <option value="error">Errors</option>
        <option value="warning">Warnings</option>
      </select></label>
    </div>
    {error && <p className="notice" role="alert">{error}</p>}
    {!result && !error && <p className="notice" role="status">Checking TypeScript and JavaScript…</p>}
    {result && <p className="notice" role="status">
      {problems?.length ? `${problems.length} problem${problems.length === 1 ? '' : 's'}` : 'No matching problems'}
      {result.limited && ' · Partial results'}
    </p>}
    <ol className="search-results">
      {problems?.map((problem, index) => <li key={index}>
        <button onClick={() => openSource({ ...problem, path: service.absolutePath(problem.relativePath) })}>
          {problem.severity === 'error' ? <CircleAlert aria-label="Error" /> : <TriangleAlert aria-label="Warning" />}
          <strong>{problem.relativePath}:{problem.line}:{problem.column}</strong>
          <span>{problem.message}</span>
        </button>
      </li>)}
    </ol>
  </section>;
}

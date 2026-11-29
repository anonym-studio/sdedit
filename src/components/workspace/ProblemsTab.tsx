import { useEffect, useState, useSyncExternalStore } from 'react';
import { CircleAlert, TriangleAlert } from 'lucide-react';
import type { IDockviewPanelProps } from 'dockview-react';
import type { ProjectProblems, SourceLocation } from '../../services/languageProtocol';
import type { WorkspaceLanguageService } from '../../services/languageService';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage } from '../../services/tauriBridge';

type Props = {
  service: WorkspaceLanguageService;
  openSource(source: SourceLocation & { path: string }): void;
};

export function ProblemsTab({ api, params }: IDockviewPanelProps<Props>) {
  const labels = useDisplayLanguage();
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
  return <section className="search-panel problems-panel" aria-label={labels.problems}>
    <div className="diff-toolbar">
      <label>{labels.problemsShow} <select value={filter} onChange={event => setFilter(event.target.value)}>
        <option value="all">{labels.problemsAll}</option>
        <option value="error">{labels.problemsErrors}</option>
        <option value="warning">{labels.problemsWarnings}</option>
      </select></label>
    </div>
    {error && <p className="notice" role="alert">{error}</p>}
    {!result && !error && <p className="notice" role="status">{labels.problemsChecking}</p>}
    {result && <p className="notice" role="status">
      {problems?.length
        ? (problems.length === 1 ? labels.problemCountOne : `${problems.length} ${labels.problemsCount}`)
        : labels.problemsNone}
      {result.limited && ` · ${labels.problemsPartial}`}
    </p>}
    <ol className="search-results">
      {problems?.map((problem, index) => <li key={index}>
        <button onClick={() => openSource({ ...problem, path: service.absolutePath(problem.relativePath) })}>
          {problem.severity === 'error'
            ? <CircleAlert aria-label={labels.problemsErrors} />
            : <TriangleAlert aria-label={labels.problemsWarnings} />}
          <strong>{problem.relativePath}:{problem.line}:{problem.column}</strong>
          <span>{problem.message}</span>
        </button>
      </li>)}
    </ol>
  </section>;
}

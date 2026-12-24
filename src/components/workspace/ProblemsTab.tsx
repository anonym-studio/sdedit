import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { CircleAlert, TriangleAlert } from 'lucide-react';
import type { IDockviewPanelProps } from 'dockview-react';
import type { ProjectProblem, ProjectProblems, SourceLocation } from '../../services/languageProtocol';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { formatProblems, requestSend } from '../../services/agentMessage';
import { errorMessage } from '../../services/tauriBridge';
import { ContextMenu, copyText, menuAt, selectElementContents, type ContextMenuState } from './ContextMenu';

/** TS／JS の解析と、言語サーバーの診断をまとめたもの */
export type ProblemSource = {
  subscribe(listener: () => void): () => void;
  getRevision(): number;
  problems(): Promise<ProjectProblems>;
  absolutePath(relative: string): string;
};

type Props = {
  service: ProblemSource;
  openSource(source: SourceLocation & { path: string }): void;
  openSourceToSide?(source: SourceLocation & { path: string }): void;
};

export function ProblemsTab({ api, params }: IDockviewPanelProps<Props>) {
  const labels = useDisplayLanguage();
  const { service, openSource, openSourceToSide } = params;
  const revision = useSyncExternalStore(service.subscribe, service.getRevision);
  const [visible, setVisible] = useState(api.isVisible);
  const [result, setResult] = useState<ProjectProblems>();
  const [error, setError] = useState<string>();
  const [filter, setFilter] = useState('all');
  const [context, setContext] = useState<ContextMenuState>();
  const focused = useRef<ProjectProblem>(undefined);
  const listRef = useRef<HTMLOListElement>(null);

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

  // 最後に選んだ行を送る。選んでいない場合は、表示中のすべて
  useEffect(() => {
    const onPanelAction = (event: Event) => {
      const detail = (event as CustomEvent<{ panelId?: string; action?: string }>).detail;
      if (detail?.panelId !== api.id || detail.action !== 'send-to-terminal' || !problems?.length) return;
      requestSend({ text: formatProblems(focused.current && problems.includes(focused.current) ? [focused.current] : problems) });
    };
    window.addEventListener('sdedit:panel-action', onPanelAction);
    return () => window.removeEventListener('sdedit:panel-action', onPanelAction);
  });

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
    <ol
      className="search-results"
      ref={listRef}
      onContextMenu={event => {
        const selectedText = window.getSelection()?.toString() ?? '';
        setContext(menuAt(event, [
          { id: 'copy', label: labels.copy, disabled: !selectedText, run: () => void copyText(selectedText).catch(() => undefined) },
          { id: 'select-all', label: labels.selectAll, run: () => selectElementContents(listRef.current) },
        ]));
      }}
    >
      {problems?.map((problem, index) => <li key={index}>
        <button
          onClick={() => openSource({ ...problem, path: service.absolutePath(problem.relativePath) })}
          onFocus={() => { focused.current = problem; }}
          onContextMenu={event => {
            const target = { ...problem, path: service.absolutePath(problem.relativePath) };
            setContext(menuAt(event, [
              { id: 'open-problem', label: labels.openFileItem, run: () => openSource(target) },
              ...(openSourceToSide ? [{ id: 'open-problem-side', label: labels.openToSide, run: () => openSourceToSide(target) }] : []),
              { type: 'separator', id: 'sep-copy' },
              { id: 'send-to-terminal', label: `${labels.sendToTerminal}…`, run: () => requestSend({ text: formatProblems([problem]) }) },
              { id: 'copy-path-line', label: labels.copyPathWithLine, run: () => void copyText(`${problem.relativePath}:${problem.line}`).catch(err => setError(errorMessage(err))) },
              { id: 'copy-content', label: labels.copyContent, run: () => void copyText(problem.message).catch(err => setError(errorMessage(err))) },
            ]));
          }}
        >
          {problem.severity === 'error'
            ? <CircleAlert aria-label={labels.problemsErrors} />
            : <TriangleAlert aria-label={labels.problemsWarnings} />}
          <strong>{problem.relativePath}:{problem.line}:{problem.column}</strong>
          <span>{problem.language && `${problem.language}: `}{problem.message}</span>
        </button>
      </li>)}
    </ol>
    {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
  </section>;
}

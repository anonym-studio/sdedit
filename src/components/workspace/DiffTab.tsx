import { useEffect, useMemo, useRef, useState, type FormEvent } from 'react';
import { ChevronDown, ChevronUp, GitBranch, RefreshCw } from 'lucide-react';
import type { IDockviewPanelProps } from 'dockview-react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { createReloader } from '../../services/fileRefresh';
import { errorMessage, invoke, listen } from '../../services/tauriBridge';
import { diffLines, parseSideBySideDiff, type InlineSpan } from '../../services/diffModel';

import { gitBadge, isConflict, type GitStatus } from '../../services/gitService';
import { ContextMenu, copyText, menuAt, selectElementContents, type ContextMenuState } from './ContextMenu';
import { requestComment } from './AgentDialogs';
import { HistoryView, type HistoryTarget } from './HistoryView';
import { DiffListResize } from './DiffListResize';
import { listHeightKey, parseListHeight } from '../../services/diffListSize';

type Layer = 'worktree' | 'index' | 'compare' | 'history';
type ViewStyle = 'unified' | 'split';
type SourceLocation = { path: string; relativePath: string; line: number; column: number };

function renderInlineSpans(text: string, spans?: InlineSpan[]) {
  if (!spans) return text;
  return spans.map((span, idx) =>
    span.changed ? <mark key={idx}>{span.text}</mark> : <span key={idx}>{span.text}</span>,
  );
}

export function DiffTab({ api, params }: IDockviewPanelProps<{ root: string; openSource: (location: SourceLocation) => void; history?: HistoryTarget }>) {
  const labels = useDisplayLanguage();
  const [visible, setVisible] = useState(() => api.isVisible);
  const [version, setVersion] = useState(0);
  const [layer, setLayer] = useState<Layer>(params.history ? 'history' : 'worktree');
  const [historyTarget, setHistoryTarget] = useState(params.history);
  // GH1: エディタや Explorer から、ファイルやコミットを指定して開く
  useEffect(() => {
    if (!params.history) return;
    setHistoryTarget(params.history);
    setLayer('history');
  }, [params.history?.seq]);
  const [viewStyle, setViewStyle] = useState<ViewStyle>('unified');
  const [activeHunk, setActiveHunk] = useState(0);
  const diffContainerRef = useRef<HTMLDivElement>(null);
  const [context, setContext] = useState<ContextMenuState>();
  const [status, setStatus] = useState<GitStatus>();
  const [before, setBefore] = useState<string>();
  const [after, setAfter] = useState<string>();
  const [selected, setSelected] = useState('');
  const [patch, setPatch] = useState<string>();
  const [statusError, setStatusError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [commitMessage, setCommitMessage] = useState('');
  const [commitNotice, setCommitNotice] = useState<string>();
  const [mutationError, setMutationError] = useState<string>();
  const [patchError, setPatchError] = useState<string>();
  const [gitTrusted, setGitTrusted] = useState<boolean>();
  const [listHeight, setListHeight] = useState(() => parseListHeight(localStorage.getItem(listHeightKey)));
  const pendingRefresh = useRef(false);
  const statusInFlight = useRef(false);
  const patchTargetKey = useRef<string>('');
  const files = layer === 'compare' || layer === 'history' ? undefined
    : status?.files.filter(file => layer === 'worktree' ? file.worktree !== ' ' || isConflict(file) : file.index !== ' ' && file.index !== '?' && !isConflict(file));
  const file = files?.find(candidate => candidate.path === selected) ?? files?.[0];
  const source = layer === 'compare'
    ? (after && { path: after, relativePath: after, worktree: ' ' })
    : file;
  const canCompare = layer === 'compare' && Boolean(before && after);

  useEffect(() => {
    const subscription = api.onDidVisibilityChange(({ isVisible }) => {
      setVisible(isVisible);
      if (isVisible && pendingRefresh.current) {
        pendingRefresh.current = false;
        setVersion(current => current + 1);
      }
    });
    return () => subscription.dispose();
  }, [api]);

  useEffect(() => {
    if (!visible) return;
    let cancelled = false;
    statusInFlight.current = true;
    setStatusError(undefined);
    void invoke<boolean>('git_is_enabled').then(enabled => {
      if (!cancelled) setGitTrusted(enabled);
      if (enabled && !cancelled) return invoke<GitStatus>('git_status');
    }).then(
      value => { if (!cancelled) setStatus(value); },
      error => { if (!cancelled) { setStatus(undefined); setStatusError(errorMessage(error)); } },
    ).finally(() => {
      statusInFlight.current = false;
      if (!cancelled && pendingRefresh.current) {
        pendingRefresh.current = false;
        setVersion(current => current + 1);
      }
    });
    return () => { cancelled = true; };
  }, [version, visible]);

  const root = params.root;
  useEffect(() => {
    let disposed = false;
    let timer: number | undefined;
    const scheduleRefresh = (immediate: boolean) => {
      if (disposed) return;
      if (!visible || statusInFlight.current) {
        pendingRefresh.current = true;
        return;
      }
      if (immediate) {
        window.clearTimeout(timer);
        timer = undefined;
        setVersion(current => current + 1);
        return;
      }
      if (timer !== undefined) return;
      timer = window.setTimeout(() => {
        timer = undefined;
        if (!visible || statusInFlight.current) {
          pendingRefresh.current = true;
        } else {
          setVersion(current => current + 1);
        }
      }, 150);
    };
    const gitSubscription = listen<string>('git:changed', ({ payload }) => {
      if (payload === root) scheduleRefresh(true);
    });
    const fsSubscription = listen<{ root: string }>('fs:changed', ({ payload }) => {
      if (payload.root === root) scheduleRefresh(false);
    });
    for (const subscription of [gitSubscription, fsSubscription]) void subscription.catch(() => undefined);
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      for (const subscription of [gitSubscription, fsSubscription]) {
        void subscription.then(unlisten => unlisten()).catch(() => undefined);
      }
    };
  }, [root, visible]);

  function resizeList(height?: number) {
    setListHeight(height);
    if (height === undefined) localStorage.removeItem(listHeightKey);
    else localStorage.setItem(listHeightKey, String(height));
  }

  async function enableGit() {
    setBusy(true);
    setMutationError(undefined);
    try {
      if (await invoke<boolean>('git_enable', { root })) setVersion(current => current + 1);
    } catch (error) {
      setMutationError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function changeStage(filePath: string) {
    setBusy(true);
    setMutationError(undefined);
    setCommitNotice(undefined);
    try {
      await invoke('git_set_staged', { filePath, staged: layer === 'worktree' });
    } catch (error) {
      setMutationError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function discardFile(filePath: string, isUntracked: boolean) {
    setBusy(true);
    setMutationError(undefined);
    setCommitNotice(undefined);
    try {
      await invoke<boolean>('git_discard', { filePath, untracked: isUntracked });
    } catch (error) {
      setMutationError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function submitCommit(event: FormEvent) {
    event.preventDefault();
    if (!commitMessage.trim() || busy) return;
    setBusy(true);
    setMutationError(undefined);
    setCommitNotice(undefined);
    try {
      await invoke('git_commit', { message: commitMessage });
      setCommitMessage('');
      setCommitNotice(labels.committed);
    } catch (error) {
      setMutationError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function changeStageAll(staged: boolean) {
    setBusy(true);
    setMutationError(undefined);
    setCommitNotice(undefined);
    try {
      await invoke('git_set_all_staged', { staged });
    } catch (error) {
      setMutationError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function pickComparisonFile(side: 'before' | 'after') {
    setBusy(true);
    setMutationError(undefined);
    try {
      const path = await invoke<string | null>('git_pick_comparison_file');
      if (path) (side === 'before' ? setBefore : setAfter)(path);
    } catch (error) {
      setMutationError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  const filePath = file?.path;
  const untracked = file?.worktree === '?';
  // FR2: 版が進んでも読み込み中の差分は捨てない。対象が変わった時だけ捨てる。
  const [patchReloader] = useState(() => createReloader<string>(
    value => { setPatch(value); setPatchError(undefined); },
    error => setPatchError(errorMessage(error)),
  ));
  useEffect(() => () => patchReloader.cancel(), [patchReloader]);
  useEffect(() => {
    if (!visible) return;
    const nextKey = `${layer}\0${filePath ?? ''}\0${untracked ? '1' : '0'}\0${before ?? ''}\0${after ?? ''}\0${gitTrusted ? '1' : '0'}`;
    if (patchTargetKey.current !== nextKey) {
      patchTargetKey.current = nextKey;
      setPatch(undefined);
      setPatchError(undefined);
    }
    const load = !gitTrusted ? undefined : layer === 'compare'
      ? before && after ? () => invoke<string>('git_compare_files', { before, after }) : undefined
      : filePath ? () => invoke<string>('git_diff', { filePath, staged: layer === 'index', untracked }) : undefined;
    if (load) {
      patchReloader.request(nextKey, load);
    } else {
      patchReloader.cancel();
      if (!filePath && !canCompare) setPatch(undefined);
    }
  }, [filePath, layer, untracked, before, after, version, gitTrusted, visible, canCompare, patchReloader]);

  const parsedSplit = useMemo(() => (patch ? parseSideBySideDiff(patch) : undefined), [patch]);
  const unifiedLines = useMemo(() => (patch ? diffLines(patch) : []), [patch]);
  const unifiedHunks = useMemo(
    () => unifiedLines.reduce<number[]>((acc, item, index) => (item.kind === 'hunk' ? [...acc, index] : acc), []),
    [unifiedLines],
  );
  const hunkTotal = viewStyle === 'split' ? (parsedSplit?.hunkRows.length ?? 0) : unifiedHunks.length;

  useEffect(() => {
    setActiveHunk(0);
  }, [patch, viewStyle]);

  // AI2: 差分の行へのコメント。削除した行は、今のファイルに行番号がないため対象外
  const commentItem = (target: EventTarget) => {
    const row = target instanceof Element ? target.closest<HTMLElement>('[data-source-line]') : null;
    const line = Number(row?.dataset.sourceLine);
    const relativePath = source ? source.relativePath.startsWith(root) ? source.relativePath.slice(root.length + 1) : source.relativePath : '';
    return [{
      id: 'add-comment', label: `${labels['add-comment']}…`, disabled: !row || !line || !source,
      run: () => requestComment({ relativePath: relativePath.replaceAll('\\', '/'), line, text: row?.dataset.sourceText ?? '' }),
    }, { type: 'separator' as const, id: 'sep-comment' }];
  };

  function jumpToHunk(delta: number) {
    if (hunkTotal === 0) return;
    const next = (activeHunk + delta + hunkTotal) % hunkTotal;
    setActiveHunk(next);
    const el = diffContainerRef.current?.querySelector<HTMLElement>(`[data-hunk-index="${next}"]`);
    el?.scrollIntoView({ block: 'center', behavior: 'smooth' });
  }

  if (gitTrusted === false) return <section className="diff-panel" aria-label={labels.diff}>
    <p className="notice">{labels.gitTrustPrompt}</p>
    <div className="diff-toolbar">
      <button className="button-secondary" disabled={busy} onClick={() => void enableGit()}>{labels.trustFolder}</button>
    </div>
    {mutationError && <p className="notice" role="alert">{mutationError}</p>}
  </section>;

  return <section className="diff-panel" aria-label={labels.diff}>
    <div className="diff-toolbar">
      <span className="diff-branch"><GitBranch aria-hidden="true" />{status?.branch ?? (status ? labels.detachedHead.replace('{commit}', status.commit ?? '—') : labels.diff)}</span>
      <div className="diff-layers" role="group" aria-label={labels.diff}>
        <button type="button" aria-pressed={viewStyle === 'unified'} onClick={() => setViewStyle('unified')}>{labels.unifiedDiff}</button>
        <button type="button" aria-pressed={viewStyle === 'split'} onClick={() => setViewStyle('split')}>{labels.sideBySideDiff}</button>
      </div>
      {hunkTotal > 0 && layer !== 'history' && (
        <div className="diff-hunk-nav">
          <button type="button" className="icon-button" title={labels.previousChange} aria-label={labels.previousChange} onClick={() => jumpToHunk(-1)}>
            <ChevronUp aria-hidden="true" />
          </button>
          <span className="diff-hunk-counter">{activeHunk + 1}/{hunkTotal}</span>
          <button type="button" className="icon-button" title={labels.nextChange} aria-label={labels.nextChange} onClick={() => jumpToHunk(1)}>
            <ChevronDown aria-hidden="true" />
          </button>
        </div>
      )}
      <button className="icon-button" title={labels.refreshChanges} aria-label={labels.refreshChanges} onClick={() => setVersion(current => current + 1)}>
        <RefreshCw aria-hidden="true" />
      </button>
    </div>
    {mutationError && <p className="notice" role="alert">{mutationError}</p>}
    {status?.operation && <p className="notice" role="status">{labels.gitOperation.replace('{operation}', status.operation)}</p>}
    {commitNotice && <p className="notice" role="status">{commitNotice}</p>}
    <div className="diff-toolbar">
      <div className="diff-layers" role="group" aria-label={labels.diff}>
        <button aria-pressed={layer === 'worktree'} onClick={() => setLayer('worktree')}>{labels.workingTree}</button>
        <button aria-pressed={layer === 'index'} onClick={() => setLayer('index')}>{labels.staged}</button>
        <button aria-pressed={layer === 'compare'} onClick={() => setLayer('compare')}>{labels.compareFiles}</button>
        <button aria-pressed={layer === 'history'} onClick={() => setLayer('history')}>{labels.history}</button>
      </div>
      {layer === 'compare' && <>
        <button className="button-secondary" title={before} disabled={busy} onClick={() => void pickComparisonFile('before')}>
          {before ? `${before.split(/[/\\]/).at(-1)}` : labels.chooseBefore}
        </button>
        <button className="button-secondary" title={after} disabled={busy} onClick={() => void pickComparisonFile('after')}>
          {after ? `${after.split(/[/\\]/).at(-1)}` : labels.chooseAfter}
        </button>
      </>}
      {file && layer === 'worktree' && (
        <button className="button-secondary" disabled={busy} onClick={() => void discardFile(file.path, file.worktree === '?')}>
          {labels.discardChanges}
        </button>
      )}
    </div>
    {layer === 'history' && gitTrusted && <HistoryView root={root} target={historyTarget} showAll={() => setHistoryTarget(undefined)} />}
    {layer !== 'compare' && Boolean(files?.length) && <>
      <div className="diff-list-header">
        <h2>{layer === 'worktree' ? labels.workingTree : labels.staged} <span>({files?.length})</span></h2>
        <button className="button-secondary" disabled={busy} onClick={() => void changeStageAll(layer === 'worktree')}>
          {layer === 'worktree' ? labels.stageAll : labels.unstageAll}
        </button>
      </div>
      <ul className="diff-file-list" aria-label={layer === 'worktree' ? labels.workingTree : labels.staged}
        data-sized={listHeight !== undefined} style={{ height: listHeight }}>
        {files?.map(entry => {
          const badge = gitBadge(entry);
          const active = file?.path === entry.path;
          return (
            <li key={entry.path}>
              <button
                type="button"
                className="diff-file-row"
                data-selected={active}
                onClick={() => setSelected(entry.path)}
                onContextMenu={event => {
                  const revealLabel = /Mac/.test(navigator.platform)
                    ? labels.revealInFinder
                    : /Windows/.test(navigator.userAgent)
                      ? labels.revealInExplorer
                      : labels.revealInFileManager;
                  setContext(menuAt(event, [
                    { id: 'show-diff', label: labels.showDiff, run: () => setSelected(entry.path) },
                    { id: 'open-file', label: labels.openFileItem, disabled: entry.worktree === 'D', run: () => params.openSource({ path: entry.path, relativePath: entry.relativePath, line: 1, column: 1 }) },
                    { type: 'separator', id: 'sep-git-stage' },
                    { id: 'toggle-stage', label: layer === 'worktree' ? labels.stageFile : labels.unstageFile, disabled: busy, run: () => void changeStage(entry.path) },
                    ...(layer === 'worktree' ? [{
                      id: 'discard-changes',
                      label: labels.discardChanges,
                      disabled: busy,
                      run: () => void discardFile(entry.path, entry.worktree === '?'),
                    }] : []),
                    { type: 'separator', id: 'sep-paths' },
                    { id: 'copy-path', label: labels.copyAbsolutePath, run: () => void copyText(entry.path).catch(err => setMutationError(errorMessage(err))) },
                    { id: 'copy-relative-path', label: labels.copyRelativePath, run: () => void copyText(entry.relativePath).catch(err => setMutationError(errorMessage(err))) },
                    { id: 'reveal-in-os', label: revealLabel, run: () => void invoke('fs_reveal_in_os', { path: entry.path }).catch(err => setMutationError(errorMessage(err))) },
                  ]));
                }}
              >
                <span className="git-badge" data-status={badge.mark} title={badge.label}>{badge.mark}</span>
                {isConflict(entry) && <span className="diff-conflict">{labels.conflict}</span>}
                <span className="diff-file-path" title={entry.relativePath}>{entry.relativePath}</span>
              </button>
              <button type="button" className="button-secondary diff-file-action" disabled={busy}
                aria-label={`${layer === 'worktree' ? labels.stageFile : labels.unstageFile}: ${entry.relativePath}`}
                onClick={() => void changeStage(entry.path)}>
                {layer === 'worktree' ? labels.stageFile : labels.unstageFile}
              </button>
            </li>
          );
        })}
      </ul>
      <DiffListResize height={listHeight} onResize={resizeList} />
    </>}
    {layer === 'index' && Boolean(files?.length) && (
      <form className="diff-commit-form" onSubmit={submitCommit}>
        <input
          aria-label={labels.commitMessagePlaceholder}
          placeholder={labels.commitMessagePlaceholder}
          value={commitMessage}
          disabled={busy}
          onChange={event => { setCommitMessage(event.target.value); setCommitNotice(undefined); }}
        />
        <button className="button-primary" type="submit" disabled={busy || !commitMessage.trim()}>
          {labels.commitAction}
        </button>
      </form>
    )}
    {layer !== 'compare' && statusError && <p className="notice" role="alert">{statusError}</p>}
    {layer !== 'compare' && !status && !statusError && <p className="notice" role="status">{labels.loadingGitStatus}</p>}
    {layer === 'compare' && !canCompare && <p className="notice">{labels.chooseTwoFiles}</p>}
    {(file || canCompare || (layer !== 'compare' && layer !== 'history' && status)) && <>
      {file && isConflict(file) && file.worktree !== 'D' && <p className="notice">{labels.conflictHint}{' '}
        <button className="button-secondary" onClick={() => params.openSource({ path: file.path, relativePath: file.relativePath, line: 1, column: 1 })}>{labels.openFileItem}</button>
      </p>}
      {patchError && <p className="notice" role="alert">{patchError}</p>}
      {!file && layer !== 'compare' && <p className="notice">{labels.noChanges}</p>}
      {(file || canCompare) && !patchError && patch === undefined && <p className="notice" role="status">{labels.loadingDiff}</p>}
      {(file || canCompare) && patch === '' && <p className="notice">{labels.noTextualChanges}</p>}
      {source && patch && viewStyle === 'unified' && <div
        ref={diffContainerRef}
        className="diff-lines"
        aria-label={labels.diff}
        onContextMenu={event => {
          const selectedText = window.getSelection()?.toString() ?? '';
          setContext(menuAt(event, [
            ...commentItem(event.target),
            { id: 'copy', label: labels.copy, disabled: !selectedText, run: () => void copyText(selectedText).catch(err => setMutationError(errorMessage(err))) },
            { id: 'select-all', label: labels.selectAll, run: () => selectElementContents(diffContainerRef.current) },
          ]));
        }}
      >
        {(() => {
          let hunkIdx = -1;
          return unifiedLines.map(({ text, line, kind }, index) => {
            if (kind === 'hunk') hunkIdx += 1;
            return (
              <div key={index} data-kind={kind} data-source-line={source.worktree === 'D' ? undefined : line} data-source-text={text.slice(1)} data-hunk-index={kind === 'hunk' ? hunkIdx : undefined}>
                {line !== undefined && source.worktree !== 'D'
                  ? <button title={`Open source at line ${line}`} aria-label={`Open source at line ${line}`}
                      onClick={() => params.openSource({ path: source.path, relativePath: source.relativePath, line, column: 1 })}>{line}</button>
                  : <span className="diff-line-number">{line}</span>}
                <code>{text}</code>
              </div>
            );
          });
        })()}
      </div>}
      {source && patch && viewStyle === 'split' && parsedSplit && <div
        ref={diffContainerRef}
        className="diff-side-by-side"
        aria-label={labels.sideBySideDiff}
        onContextMenu={event => {
          const selectedText = window.getSelection()?.toString() ?? '';
          setContext(menuAt(event, [
            ...commentItem(event.target),
            { id: 'copy', label: labels.copy, disabled: !selectedText, run: () => void copyText(selectedText).catch(err => setMutationError(errorMessage(err))) },
            { id: 'select-all', label: labels.selectAll, run: () => selectElementContents(diffContainerRef.current) },
          ]));
        }}
      >
        {parsedSplit.rows.map((row, index) => (
          row.left.kind === 'hunk' || row.left.kind === 'header' ? (
            <div key={index} className="diff-sbs-banner" data-kind={row.left.kind} data-hunk-index={row.hunkIndex}>
              <code>{row.left.text}</code>
            </div>
          ) : (
            <div key={index} className="diff-sbs-row">
              <div className="diff-sbs-cell" data-kind={row.left.kind}>
                <span className="diff-line-number">{row.left.line ?? ''}</span>
                <code>{renderInlineSpans(row.left.text, row.left.spans)}</code>
              </div>
              <div className="diff-sbs-cell" data-kind={row.right.kind}
                data-source-line={source.worktree === 'D' ? undefined : row.right.line} data-source-text={row.right.text}>
                {row.right.line !== undefined && source.worktree !== 'D'
                  ? <button title={`Open source at line ${row.right.line}`} aria-label={`Open source at line ${row.right.line}`}
                      onClick={() => params.openSource({ path: source.path, relativePath: source.relativePath, line: row.right.line!, column: 1 })}>{row.right.line}</button>
                  : <span className="diff-line-number">{row.right.line ?? ''}</span>}
                <code>{renderInlineSpans(row.right.text, row.right.spans)}</code>
              </div>
            </div>
          )
        ))}
      </div>}
    </>}
    {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
  </section>;
}

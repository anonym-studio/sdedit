import { useEffect, useRef, useState, type FormEvent } from 'react';
import { GitBranch, RefreshCw } from 'lucide-react';
import type { IDockviewPanelProps } from 'dockview-react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage, invoke, listen } from '../../services/tauriBridge';

import type { GitStatus } from '../../services/gitService';

type Layer = 'worktree' | 'index' | 'compare';
type SourceLocation = { path: string; relativePath: string; line: number; column: number };

function diffLines(patch: string) {
  let line: number | undefined;
  let remaining = 0;
  return patch.split('\n').map(text => {
    const hunk = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/.exec(text);
    if (hunk) {
      line = Number(hunk[1]);
      remaining = hunk[2] === undefined ? 1 : Number(hunk[2]);
      return { text, kind: 'hunk' };
    }
    if (line !== undefined && text.startsWith('-')) return { text, kind: 'removed' };
    if (line !== undefined && remaining > 0 && (text.startsWith('+') || text.startsWith(' '))) {
      remaining -= 1;
      return { text, line: line++, kind: text.startsWith('+') ? 'added' : 'context' };
    }
    return { text, kind: 'header' };
  });
}

export function DiffTab({ api, params }: IDockviewPanelProps<{ root: string; openSource: (location: SourceLocation) => void }>) {
  const labels = useDisplayLanguage();
  const [visible, setVisible] = useState(() => api.isVisible);
  const [version, setVersion] = useState(0);
  const [layer, setLayer] = useState<Layer>('worktree');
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
  const pendingRefresh = useRef(false);
  const statusInFlight = useRef(false);
  const patchTargetKey = useRef<string>('');
  const files = layer === 'compare' ? undefined : status?.files.filter(file => layer === 'worktree' ? file.worktree !== ' ' : file.index !== ' ' && file.index !== '?');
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
  useEffect(() => {
    if (!visible) return;
    let cancelled = false;
    const nextKey = `${layer}\0${filePath ?? ''}\0${untracked ? '1' : '0'}\0${before ?? ''}\0${after ?? ''}\0${gitTrusted ? '1' : '0'}`;
    if (patchTargetKey.current !== nextKey) {
      patchTargetKey.current = nextKey;
      setPatch(undefined);
    }
    setPatchError(undefined);
    const request = gitTrusted && (layer === 'compare'
      ? before && after && invoke<string>('git_compare_files', { before, after })
      : filePath && invoke<string>('git_diff', { filePath, staged: layer === 'index', untracked }));
    if (request) {
      void request.then(
        value => { if (!cancelled) setPatch(value); },
        error => { if (!cancelled) setPatchError(errorMessage(error)); },
      );
    } else if (!filePath && !canCompare) {
      setPatch(undefined);
    }
    return () => { cancelled = true; };
  }, [filePath, layer, untracked, before, after, version, gitTrusted, visible, canCompare]);

  if (gitTrusted === false) return <section className="diff-panel" aria-label="Git Changes">
    <p className="notice">Trust this folder to use Git. Git settings can run local programs.</p>
    <div className="diff-toolbar">
      <button className="button-secondary" disabled={busy} onClick={() => void enableGit()}>{labels.trustFolder}</button>
    </div>
    {mutationError && <p className="notice" role="alert">{mutationError}</p>}
  </section>;

  return <section className="diff-panel" aria-label={labels.diff}>
    <div className="diff-toolbar">
      <span className="diff-branch"><GitBranch aria-hidden="true" />{status?.branch ?? (status ? 'Detached HEAD' : labels.diff)}</span>
      <button className="icon-button" title="Refresh Changes" aria-label="Refresh Changes" onClick={() => setVersion(current => current + 1)}>
        <RefreshCw aria-hidden="true" />
      </button>
    </div>
    {mutationError && <p className="notice" role="alert">{mutationError}</p>}
    {commitNotice && <p className="notice" role="status">{commitNotice}</p>}
    <div className="diff-toolbar">
      <div className="diff-layers" role="group" aria-label="Diff source">
        <button aria-pressed={layer === 'worktree'} onClick={() => setLayer('worktree')}>{labels.workingTree}</button>
        <button aria-pressed={layer === 'index'} onClick={() => setLayer('index')}>{labels.staged}</button>
        <button aria-pressed={layer === 'compare'} onClick={() => setLayer('compare')}>{labels.compareFiles}</button>
      </div>
      {layer === 'compare' && <>
        <button className="button-secondary" title={before} disabled={busy} onClick={() => void pickComparisonFile('before')}>
          {before ? `Before · ${before.split(/[/\\]/).at(-1)}` : 'Choose Before…'}
        </button>
        <button className="button-secondary" title={after} disabled={busy} onClick={() => void pickComparisonFile('after')}>
          {after ? `After · ${after.split(/[/\\]/).at(-1)}` : 'Choose After…'}
        </button>
      </>}
      {file && <>
        <select aria-label="Changed file" value={file.path} onChange={event => setSelected(event.target.value)}>
          {files?.map(entry => <option value={entry.path} key={entry.path}>{entry.relativePath}</option>)}
        </select>
        <button className="button-secondary" disabled={busy} onClick={() => void changeStage(file.path)}>
          {layer === 'worktree' ? labels.stageFile : labels.unstageFile}
        </button>
        {layer === 'worktree' && (
          <button className="button-secondary" disabled={busy} onClick={() => void discardFile(file.path, file.worktree === '?')}>
            {labels.discardChanges}
          </button>
        )}
      </>}
    </div>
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
    {layer !== 'compare' && !status && !statusError && <p className="notice" role="status">Loading Git status…</p>}
    {layer === 'compare' && !canCompare && <p className="notice">Choose two files to compare their saved contents.</p>}
    {(file || canCompare || (layer !== 'compare' && status)) && <>
      {patchError && <p className="notice" role="alert">{patchError}</p>}
      {!file && layer !== 'compare' && <p className="notice">{labels.noChanges}</p>}
      {(file || canCompare) && !patchError && patch === undefined && <p className="notice" role="status">Loading diff…</p>}
      {(file || canCompare) && patch === '' && <p className="notice">No textual changes</p>}
      {source && patch && <div className="diff-lines" aria-label="File diff">
        {diffLines(patch).map(({ text, line, kind }, index) => <div key={index} data-kind={kind}>
          {line !== undefined && source.worktree !== 'D'
            ? <button title={`Open source at line ${line}`} aria-label={`Open source at line ${line}`}
                onClick={() => params.openSource({ path: source.path, relativePath: source.relativePath, line, column: 1 })}>{line}</button>
            : <span className="diff-line-number">{line}</span>}
          <code>{text}</code>
        </div>)}
      </div>}
    </>}
  </section>;
}

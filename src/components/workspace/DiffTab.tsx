import { useEffect, useState } from 'react';
import { GitBranch, RefreshCw } from 'lucide-react';
import type { IDockviewPanelProps } from 'dockview-react';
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

export function DiffTab({ params }: IDockviewPanelProps<{ root: string; openSource: (location: SourceLocation) => void }>) {
  const [version, setVersion] = useState(0);
  const [layer, setLayer] = useState<Layer>('worktree');
  const [status, setStatus] = useState<GitStatus>();
  const [before, setBefore] = useState<string>();
  const [after, setAfter] = useState<string>();
  const [selected, setSelected] = useState('');
  const [patch, setPatch] = useState<string>();
  const [statusError, setStatusError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [mutationError, setMutationError] = useState<string>();
  const [patchError, setPatchError] = useState<string>();
  const [gitTrusted, setGitTrusted] = useState<boolean>();
  const files = layer === 'compare' ? undefined : status?.files.filter(file => layer === 'worktree' ? file.worktree !== ' ' : file.index !== ' ' && file.index !== '?');
  const file = files?.find(candidate => candidate.path === selected) ?? files?.[0];
  const source = layer === 'compare'
    ? (after && { path: after, relativePath: after, worktree: ' ' })
    : file;
  const canCompare = layer === 'compare' && Boolean(before && after);

  useEffect(() => {
    let cancelled = false;
    setStatusError(undefined);
    void invoke<boolean>('git_is_enabled').then(enabled => {
      if (!cancelled) setGitTrusted(enabled);
      if (enabled && !cancelled) return invoke<GitStatus>('git_status');
    }).then(
      value => { if (!cancelled) setStatus(value); },
      error => { if (!cancelled) { setStatus(undefined); setStatusError(errorMessage(error)); } },
    );
    return () => { cancelled = true; };
  }, [version]);

  const root = params.root;
  useEffect(() => {
    let disposed = false;
    let timer: number | undefined;
    const gitSubscription = listen<string>('git:changed', ({ payload }) => {
      if (!disposed && payload === root) setVersion(current => current + 1);
    });
    const fsSubscription = listen<{ root: string }>('fs:changed', ({ payload }) => {
      if (disposed || payload.root !== root || timer !== undefined) return;
      timer = window.setTimeout(() => {
        timer = undefined;
        setVersion(current => current + 1);
      }, 150);
    });
    for (const subscription of [gitSubscription, fsSubscription]) void subscription.catch(() => undefined);
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      for (const subscription of [gitSubscription, fsSubscription]) {
        void subscription.then(unlisten => unlisten()).catch(() => undefined);
      }
    };
  }, [root]);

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
    try {
      await invoke('git_set_staged', { filePath, staged: layer === 'worktree' });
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
    let cancelled = false;
    setPatch(undefined);
    setPatchError(undefined);
    const request = gitTrusted && (layer === 'compare'
      ? before && after && invoke<string>('git_compare_files', { before, after })
      : filePath && invoke<string>('git_diff', { filePath, staged: layer === 'index', untracked }));
    if (request) {
      void request.then(
        value => { if (!cancelled) setPatch(value); },
        error => { if (!cancelled) setPatchError(errorMessage(error)); },
      );
    }
    return () => { cancelled = true; };
  }, [filePath, layer, untracked, before, after, version, gitTrusted]);

  if (gitTrusted === false) return <section className="diff-panel" aria-label="Git Changes">
    <p className="notice">Trust this folder to use Git. Git settings can run local programs.</p>
    <div className="diff-toolbar">
      <button className="button-secondary" disabled={busy} onClick={() => void enableGit()}>Trust Folder…</button>
    </div>
    {mutationError && <p className="notice" role="alert">{mutationError}</p>}
  </section>;

  return <section className="diff-panel" aria-label="Git Changes">
    <div className="diff-toolbar">
      <span className="diff-branch"><GitBranch aria-hidden="true" />{status?.branch ?? (status ? 'Detached HEAD' : 'Git Changes')}</span>
      <button className="icon-button" title="Refresh Changes" aria-label="Refresh Changes" onClick={() => setVersion(current => current + 1)}>
        <RefreshCw aria-hidden="true" />
      </button>
    </div>
    {mutationError && <p className="notice" role="alert">{mutationError}</p>}
    <div className="diff-toolbar">
      <div className="diff-layers" role="group" aria-label="Diff source">
        <button aria-pressed={layer === 'worktree'} onClick={() => setLayer('worktree')}>Working Tree</button>
        <button aria-pressed={layer === 'index'} onClick={() => setLayer('index')}>Staged</button>
        <button aria-pressed={layer === 'compare'} onClick={() => setLayer('compare')}>Compare Files</button>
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
          {layer === 'worktree' ? 'Stage File' : 'Unstage File'}
        </button>
      </>}
    </div>
    {layer !== 'compare' && statusError && <p className="notice" role="alert">{statusError}</p>}
    {layer !== 'compare' && !status && !statusError && <p className="notice" role="status">Loading Git status…</p>}
    {layer === 'compare' && !canCompare && <p className="notice">Choose two files to compare their saved contents.</p>}
    {(file || canCompare || (layer !== 'compare' && status)) && <>
      {patchError && <p className="notice" role="alert">{patchError}</p>}
      {!file && layer !== 'compare' && <p className="notice">No changes</p>}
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

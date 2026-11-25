import { useEffect, useState } from 'react';
import { GitBranch, RefreshCw } from 'lucide-react';
import type { IDockviewPanelProps } from 'dockview-react';
import { errorMessage, invoke } from '../../services/tauriBridge';

type GitFile = { path: string; relativePath: string; index: string; worktree: string };
type GitStatus = { branch: string | null; files: GitFile[] };
type Layer = 'worktree' | 'index';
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

export function DiffTab({ params }: IDockviewPanelProps<{ openSource: (location: SourceLocation) => void }>) {
  const [version, setVersion] = useState(0);
  const [layer, setLayer] = useState<Layer>('worktree');
  const [status, setStatus] = useState<GitStatus>();
  const [selected, setSelected] = useState('');
  const [patch, setPatch] = useState<string>();
  const [statusError, setStatusError] = useState<string>();
  const [patchError, setPatchError] = useState<string>();
  const files = status?.files.filter(file => layer === 'worktree' ? file.worktree !== ' ' : file.index !== ' ' && file.index !== '?');
  const file = files?.find(candidate => candidate.path === selected) ?? files?.[0];

  useEffect(() => {
    let cancelled = false;
    setStatusError(undefined);
    void invoke<GitStatus>('git_status').then(
      value => { if (!cancelled) setStatus(value); },
      error => { if (!cancelled) { setStatus(undefined); setStatusError(errorMessage(error)); } },
    );
    return () => { cancelled = true; };
  }, [version]);

  const filePath = file?.path;
  const untracked = file?.worktree === '?';
  useEffect(() => {
    let cancelled = false;
    setPatch(undefined);
    setPatchError(undefined);
    if (filePath) {
      void invoke<string>('git_diff', { filePath, staged: layer === 'index', untracked }).then(
        value => { if (!cancelled) setPatch(value); },
        error => { if (!cancelled) setPatchError(errorMessage(error)); },
      );
    }
    return () => { cancelled = true; };
  }, [filePath, layer, untracked, version]);

  return <section className="diff-panel" aria-label="Git Changes">
    <div className="diff-toolbar">
      <span className="diff-branch"><GitBranch aria-hidden="true" />{status?.branch ?? (status ? 'Detached HEAD' : 'Git Changes')}</span>
      <button className="icon-button" title="Refresh Changes" aria-label="Refresh Changes" onClick={() => setVersion(current => current + 1)}>
        <RefreshCw aria-hidden="true" />
      </button>
    </div>
    {statusError && <p className="notice" role="alert">{statusError}</p>}
    {!status && !statusError && <p className="notice" role="status">Loading Git status…</p>}
    {status && <>
      <div className="diff-toolbar">
        <div className="diff-layers" role="group" aria-label="Diff source">
          <button aria-pressed={layer === 'worktree'} onClick={() => setLayer('worktree')}>Working Tree</button>
          <button aria-pressed={layer === 'index'} onClick={() => setLayer('index')}>Staged</button>
        </div>
        {file && <select aria-label="Changed file" value={file.path} onChange={event => setSelected(event.target.value)}>
          {files?.map(entry => <option value={entry.path} key={entry.path}>{entry.relativePath}</option>)}
        </select>}
      </div>
      {patchError && <p className="notice" role="alert">{patchError}</p>}
      {!file && <p className="notice">No changes</p>}
      {file && !patchError && patch === undefined && <p className="notice" role="status">Loading diff…</p>}
      {file && patch === '' && <p className="notice">No textual changes</p>}
      {file && patch && <div className="diff-lines" aria-label="File diff">
        {diffLines(patch).map(({ text, line, kind }, index) => <div key={index} data-kind={kind}>
          {line !== undefined && file.worktree !== 'D'
            ? <button title={`Open source at line ${line}`} aria-label={`Open source at line ${line}`}
                onClick={() => params.openSource({ path: file.path, relativePath: file.relativePath, line, column: 1 })}>{line}</button>
            : <span className="diff-line-number">{line}</span>}
          <code>{text}</code>
        </div>)}
      </div>}
    </>}
  </section>;
}

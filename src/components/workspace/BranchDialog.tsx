import { useEffect, useRef, useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import type { GitBranches } from '../../services/gitService';
import { errorMessage, invoke } from '../../services/tauriBridge';
import type { WorkspaceOutput } from '../../services/workspaceOutput';

type Operation = 'fetch' | 'pull' | 'push';

/** GB1、GS1: ブランチの切り替えと作成、遠隔との同期。確認が必要な操作は、Rust のコマンドが確認する */
export function BranchDialog({ output, openChanges, onClose }: { output: WorkspaceOutput; openChanges(): void; onClose(): void }) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const [branches, setBranches] = useState<GitBranches>();
  const [query, setQuery] = useState('');
  const [busy, setBusy] = useState<Operation | 'branch'>();
  const [notice, setNotice] = useState<string>();
  const [error, setError] = useState<string>();
  const name = query.trim();
  const shown = branches?.names.filter(branch => branch.toLowerCase().includes(name.toLowerCase())) ?? [];
  const syncing = busy !== undefined && busy !== 'branch';

  const load = () => invoke<GitBranches>('git_branches').then(setBranches, error => setError(errorMessage(error)));
  useEffect(() => {
    dialog.current?.showModal();
    void load();
  }, []);

  function close() {
    if (syncing) void invoke('git_cancel_sync').catch(() => undefined);
    else if (!busy) onClose();
  }

  async function change(command: 'git_switch_branch' | 'git_create_branch', branch: string) {
    if (busy) return;
    setBusy('branch');
    setError(undefined);
    setNotice(undefined);
    try {
      if (await invoke<boolean | null>(command, { name: branch }) !== false) onClose();
    } catch (error) {
      setError(errorMessage(error));
    } finally {
      setBusy(undefined);
    }
  }

  async function sync(operation: Operation) {
    setBusy(operation);
    setError(undefined);
    setNotice(undefined);
    const log = (text: string) => output.append('git', 'Git', `[${new Date().toLocaleTimeString()}] ${operation}\n${text}\n`);
    try {
      const result = await invoke<string | null>('git_sync', { operation });
      if (result !== null) {
        log(result || 'OK');
        setNotice(result ? `${labels.gitSyncDone}\n${result}` : labels.gitSyncDone);
      }
    } catch (error) {
      const message = errorMessage(error);
      log(message);
      setError(operation === 'pull' ? `${message}\n\n${labels.gitPullHint}` : message);
    } finally {
      setBusy(undefined);
      void load();
    }
  }

  return <dialog className="workspace-dialog branch-dialog" ref={dialog} aria-label={labels['git-branches']}
    onCancel={event => { event.preventDefault(); close(); }}>
    <form onSubmit={event => {
      event.preventDefault();
      const target = branches?.names.find(branch => branch === name) ?? (shown.length === 1 ? shown[0] : undefined);
      if (target && target !== branches?.current) void change('git_switch_branch', target);
    }}>
      <label>{labels.branchFilter}
        <input autoFocus value={query} spellCheck={false} disabled={Boolean(busy)} onChange={event => { setQuery(event.target.value); setError(undefined); }} />
      </label>
      {branches && !branches.current && <p className="settings-status">{labels.detachedHead.replace('{commit}', branches.commit ?? '—')}</p>}
      <ul className="branch-list">
        {shown.map(branch => <li key={branch}>
          <button type="button" aria-current={branch === branches?.current} disabled={Boolean(busy) || branch === branches?.current}
            onClick={() => void change('git_switch_branch', branch)}>
            <span>{branch}</span>{branch === branches?.current && <small>{labels.currentBranch}</small>}
          </button>
        </li>)}
        {name && branches && !branches.names.includes(name) && <li>
          <button type="button" disabled={Boolean(busy)} onClick={() => void change('git_create_branch', name)}>{labels.createBranch.replace('{name}', name)}</button>
        </li>}
      </ul>
      <p className="settings-status">
        {branches?.upstream ? `${labels.upstream}: ${branches.upstream}${branches.track ? ` (${branches.track})` : ''}` : branches && labels.noUpstream}
      </p>
      {syncing && <p role="status">{labels.gitSyncing.replace('{operation}', busy)}</p>}
      {notice && <p className="git-message" role="status">{notice}</p>}
      {error && <p className="git-message" role="alert">{error}</p>}
      <div className="dialog-actions">
        <button type="button" disabled={Boolean(busy)} onClick={() => { onClose(); openChanges(); }}>{labels.diff}</button>
        {(['fetch', 'pull', 'push'] as const).map(operation => <button type="button" key={operation} title={labels[`git-${operation}-hint`]}
          disabled={Boolean(busy)} onClick={() => void sync(operation)}>{operation}</button>)}
        <button type="button" disabled={busy === 'branch'} onClick={close}>{syncing ? labels.cancel : labels.close}</button>
      </div>
    </form>
  </dialog>;
}

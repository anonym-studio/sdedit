import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { getGitOperation, runGitOperation, setGitOperation, subscribeGitOperation } from '../../services/gitOperation';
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
  const { busy, notice, error } = useSyncExternalStore(subscribeGitOperation, getGitOperation);
  const name = query.trim();
  const shown = branches?.names.filter(branch => branch.toLowerCase().includes(name.toLowerCase())) ?? [];

  useEffect(() => { dialog.current?.showModal(); }, []);
  useEffect(() => {
    if (busy) return;
    invoke<GitBranches>('git_branches').then(setBranches, error => setGitOperation({ error: errorMessage(error) }));
  }, [busy]);

  const log = (operation: string, text: string) =>
    output.append('git', 'Git', `[${new Date().toLocaleTimeString()}] ${operation}\n${text}\n`);

  /** 実行中に閉じた場合は、裏で続ける。結果は、開き直した時と Output に表示する */
  function close() {
    if (!busy) setGitOperation({});
    onClose();
  }

  function cancel() {
    void invoke('git_cancel_sync').catch(() => undefined);
    if (busy === 'pull') setGitOperation({ busy, notice: labels.gitPullCancelling });
  }

  async function change(command: 'git_switch_branch' | 'git_create_branch', branch: string) {
    let changed = false;
    await runGitOperation('branch', async () => {
      changed = await invoke<boolean | null>(command, { name: branch }) !== false;
      return undefined;
    }, error => {
      const message = errorMessage(error);
      log(branch, message);
      // 途中で止まった場合は、一部のファイルだけが変わっていることがある
      return /^(Cancelled|Git command timed out)\./.test(message) ? `${message}\n\n${labels.branchInterrupted}` : message;
    });
    if (changed) onClose();
  }

  async function sync(operation: 'fetch' | 'pull' | 'push') {
    await runGitOperation(operation, async () => {
      const result = await invoke<string | null>('git_sync', { operation });
      if (result === null) return undefined;
      log(operation, result || 'OK');
      return result ? `${labels.gitSyncDone}\n${result}` : labels.gitSyncDone;
    }, error => {
      const message = errorMessage(error);
      log(operation, message);
      return operation === 'pull' && message !== 'Cancelled.' ? `${message}\n\n${labels.gitPullHint}` : message;
    });
  }

  return <dialog className="workspace-dialog branch-dialog" ref={dialog} aria-label={labels['git-branches']}
    onCancel={event => { event.preventDefault(); close(); }}>
    <form onSubmit={event => {
      event.preventDefault();
      const target = branches?.names.find(branch => branch === name) ?? (shown.length === 1 ? shown[0] : undefined);
      if (target && target !== branches?.current) void change('git_switch_branch', target);
    }}>
      <label>{labels.branchFilter}
        <input autoFocus value={query} spellCheck={false} disabled={Boolean(busy)} onChange={event => { setQuery(event.target.value); setGitOperation({}); }} />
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
      {busy && <p role="status">{busy === 'branch' ? labels.branchSwitching : labels.gitSyncing.replace('{operation}', busy)}</p>}
      {notice && <p className="git-message" role="status">{notice}</p>}
      {error && <p className="git-message" role="alert">{error}</p>}
      <div className="dialog-actions">
        <button type="button" disabled={Boolean(busy)} onClick={() => { close(); openChanges(); }}>{labels.diff}</button>
        {(['fetch', 'pull', 'push'] as const).map(operation => <button type="button" key={operation} title={labels[`git-${operation}-hint`]}
          disabled={Boolean(busy)} onClick={() => void sync(operation)}>{operation}</button>)}
        {busy && <button type="button" onClick={cancel}>{labels.gitStop}</button>}
        <button type="button" title={busy && labels.gitContinueHint} onClick={close}>{labels.close}</button>
      </div>
    </form>
  </dialog>;
}

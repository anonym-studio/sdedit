import { useEffect, useRef, useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import type { CommitDetails, GitCommit, GitCommitFile } from '../../services/gitService';
import { errorMessage, invoke, listen } from '../../services/tauriBridge';
import { diffLines } from '../../services/diffModel';

export type HistoryTarget = { path?: string; relativePath?: string; hash?: string; seq: number };

/** GH1: コミットの一覧と、選んだコミットの変更。読み取りだけを行う */
export function HistoryView({ root, target, showAll }: { root: string; target?: HistoryTarget; showAll(): void }) {
  const labels = useDisplayLanguage();
  const { path } = target ?? {};
  const [commits, setCommits] = useState<GitCommit[]>();
  const [hasMore, setHasMore] = useState(false);
  const [version, setVersion] = useState(0);
  const [selected, setSelected] = useState(target?.hash);
  const [details, setDetails] = useState<CommitDetails>();
  const [file, setFile] = useState<GitCommitFile>();
  const [patch, setPatch] = useState<string | null>();
  const [error, setError] = useState<string>();
  const request = useRef(0);

  useEffect(() => { setSelected(target?.hash); }, [target?.seq]);

  useEffect(() => {
    const subscription = listen<string>('git:changed', ({ payload }) => { if (payload === root) setVersion(current => current + 1); });
    void subscription.catch(() => undefined);
    return () => { void subscription.then(stop => stop()).catch(() => undefined); };
  }, [root]);

  async function load(skip: number) {
    const current = ++request.current;
    setError(undefined);
    try {
      const page = await invoke<{ commits: GitCommit[]; hasMore: boolean }>('git_log', { filePath: path ?? null, skip });
      if (request.current !== current) return;
      setCommits(previous => skip ? [...previous ?? [], ...page.commits] : page.commits);
      setHasMore(page.hasMore);
    } catch (error) {
      if (request.current === current) setError(errorMessage(error));
    }
  }
  useEffect(() => { void load(0); }, [path, version]);
  useEffect(() => () => { request.current += 1; }, []);

  useEffect(() => {
    setDetails(undefined);
    setFile(undefined);
    if (!selected) return;
    let cancelled = false;
    void invoke<CommitDetails>('git_commit_details', { hash: selected }).then(value => {
      if (cancelled) return;
      setDetails(value);
      // ファイルの履歴では、そのコミットでの名前のファイルを選ぶ
      const wanted = commits?.find(commit => commit.hash === selected)?.relativePath ?? target?.relativePath?.replaceAll('\\', '/');
      setFile(value.files.find(entry => entry.relativePath === wanted) ?? (value.files.length === 1 ? value.files[0] : undefined));
    }, error => { if (!cancelled) setError(errorMessage(error)); });
    return () => { cancelled = true; };
  }, [selected]);

  useEffect(() => {
    setPatch(undefined);
    if (!file || !details) return;
    let cancelled = false;
    void invoke<string | null>('git_commit_patch', { hash: details.commit.hash, relativePath: file.relativePath, oldPath: file.oldPath })
      .then(value => { if (!cancelled) setPatch(value); }, error => { if (!cancelled) setError(errorMessage(error)); });
    return () => { cancelled = true; };
  }, [file, details]);

  return <div className="history-view">
    {path && <div className="diff-toolbar">
      <span>{labels.fileHistoryOf.replace('{path}', target?.relativePath ?? path)}</span>
      <button className="button-secondary" onClick={showAll}>{labels.showAllHistory}</button>
    </div>}
    {error && <p className="notice" role="alert">{error}</p>}
    {!commits && !error && <p className="notice" role="status">{labels.loading}</p>}
    {commits?.length === 0 && <p className="notice">{labels.noCommits}</p>}
    <ol className="history-list" aria-label={labels.history}>
      {commits?.map(commit => <li key={commit.hash}>
        <button data-selected={commit.hash === selected} title={commit.date} onClick={() => setSelected(commit.hash)}>
          <code>{commit.shortHash}</code><strong>{commit.subject}</strong>
          <span>{commit.author}</span><time dateTime={commit.date}>{new Date(commit.date).toLocaleDateString()}</time>
        </button>
      </li>)}
      {hasMore && <li><button onClick={() => void load(commits?.length ?? 0)}>{labels.loadMore}</button></li>}
    </ol>
    {selected && !details && !error && <p className="notice" role="status">{labels.loading}</p>}
    {details && <section className="history-commit" aria-label={details.commit.shortHash}>
      <p><code>{details.commit.shortHash}</code> {details.commit.author}, {new Date(details.commit.date).toLocaleString()}</p>
      <pre className="history-message">{details.message}</pre>
      {details.truncated && <p className="notice">{labels.commitTruncated}</p>}
      <ul className="history-files">
        {details.files.map(entry => <li key={entry.relativePath}>
          <button data-selected={entry === file} onClick={() => setFile(entry)}>
            <span className="git-badge" data-status={entry.status}>{entry.status}</span>
            <span>{entry.oldPath ? `${entry.oldPath} → ` : ''}{entry.relativePath}</span>
          </button>
        </li>)}
      </ul>
      {file && patch === undefined && !error && <p className="notice" role="status">{labels.loadingDiff}</p>}
      {file && patch === null && <p className="notice">{labels.patchTooLarge}</p>}
      {file && patch === '' && <p className="notice">{labels.noTextualChanges}</p>}
      {patch && <div className="diff-lines history-patch" aria-label={file?.relativePath}>
        {diffLines(patch).map(({ text, line, kind }, index) => <div key={index} data-kind={kind}>
          <span className="diff-line-number">{line}</span><code>{text}</code>
        </div>)}
      </div>}
    </section>}
  </div>;
}

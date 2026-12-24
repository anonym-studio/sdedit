import { useEffect, useState, useSyncExternalStore } from 'react';
import type { IDockviewPanelProps } from 'dockview-react';
import { commentMoved, type CommentStore } from '../../services/agentComments';
import { formatComments, requestSend } from '../../services/agentMessage';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage, invoke, listen } from '../../services/tauriBridge';
import { requestComment } from './AgentDialogs';

/** AI2: フォルダーのコメントの一覧。編集、削除、まとめて送る */
export function CommentsTab({ api, params }: IDockviewPanelProps<{
  root: string;
  store: CommentStore;
  absolutePath(relative: string): string;
  /** 開いているファイルの、未保存の変更を含む内容 */
  openContent(path: string): string | undefined;
  openSource(source: { path: string; relativePath: string; line: number; column: number }): void;
}>) {
  const labels = useDisplayLanguage();
  const { root, store, absolutePath, openContent, openSource } = params;
  const comments = useSyncExternalStore(store.subscribe, store.getSnapshot);
  const [visible, setVisible] = useState(api.isVisible);
  const [version, setVersion] = useState(0);
  const [moved, setMoved] = useState(new Set<string>());
  const [excluded, setExcluded] = useState(new Set<string>());
  const [error, setError] = useState<string>();
  const chosen = comments.filter(comment => !comment.sent && !excluded.has(comment.id));

  useEffect(() => {
    const event = api.onDidVisibilityChange(({ isVisible }) => setVisible(isVisible));
    return () => event.dispose();
  }, [api]);

  useEffect(() => {
    if (!visible) return;
    const subscription = listen<{ root: string }>('fs:changed', ({ payload }) => {
      if (payload.root === root) setVersion(current => current + 1);
    });
    void subscription.catch(() => undefined);
    return () => { void subscription.then(stop => stop()).catch(() => undefined); };
  }, [root, visible]);

  useEffect(() => {
    if (!visible) return;
    let cancelled = false;
    const paths = [...new Set(comments.map(comment => comment.relativePath))];
    void Promise.all(paths.map(async relative => {
      const path = absolutePath(relative);
      const content = openContent(path) ?? await invoke<{ content: string }>('fs_read_file', { path })
        .then(file => file.content.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n'), () => undefined);
      return [relative, content] as const;
    })).then(entries => {
      if (cancelled) return;
      const contents = new Map(entries);
      setMoved(new Set(comments.filter(comment => commentMoved(comment, contents.get(comment.relativePath))).map(comment => comment.id)));
    });
    return () => { cancelled = true; };
  }, [comments, visible, version]);

  return <section className="search-panel comments-panel" aria-label={labels.comments}>
    <div className="diff-toolbar">
      <span>{labels.commentCount.replace('{count}', String(comments.length))}</span>
      <button className="button-primary" disabled={!chosen.length}
        onClick={() => requestSend({ text: formatComments(chosen), comments: chosen.map(comment => comment.id) })}>
        {labels.sendComments.replace('{count}', String(chosen.length))}
      </button>
    </div>
    {error && <p className="notice" role="alert">{error}</p>}
    {!comments.length && <p className="notice">{labels.commentsEmpty}</p>}
    <ol className="comment-list">
      {comments.map(comment => <li key={comment.id} className="comment-row" data-sent={comment.sent}>
        <input type="checkbox" aria-label={labels.commentInclude} disabled={comment.sent} checked={!comment.sent && !excluded.has(comment.id)}
          onChange={event => {
            const next = new Set(excluded);
            if (event.target.checked) next.delete(comment.id);
            else next.add(comment.id);
            setExcluded(next);
          }} />
        <div>
          <button className="comment-source" onClick={() => openSource({ path: absolutePath(comment.relativePath), relativePath: comment.relativePath, line: comment.line, column: 1 })}>
            <strong>{comment.relativePath}:{comment.line}</strong>
            <span>{comment.text.trim()}</span>
          </button>
          <p>{comment.body}</p>
          {comment.sent && <p className="settings-status">{labels.commentSent}</p>}
          {moved.has(comment.id) && <p className="settings-status" role="status">{labels.commentMoved}</p>}
        </div>
        <button className="button-secondary" onClick={() => requestComment(comment)}>{labels.editComment}</button>
        <button className="button-secondary" onClick={() => {
          try { store.remove(comment.id); } catch (error) { setError(errorMessage(error)); }
        }}>{labels.deleteComment}</button>
      </li>)}
    </ol>
  </section>;
}

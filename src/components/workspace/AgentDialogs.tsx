import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { CommentStore } from '../../services/agentComments';
import { sendProblem, sendTargets, sendToTerminal, type SendRequest } from '../../services/agentMessage';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage } from '../../services/tauriBridge';
import type { TerminalStatusStore } from '../../services/terminalStatus';
import { copyText } from './ContextMenu';

/** AI1: 送る内容と宛先を確認する。ここで承認した場合だけ、端末に入力する */
export function SendDialog({ request, statuses, onSent, onClose }: {
  request: SendRequest;
  statuses: TerminalStatusStore;
  onSent(panelId: string): void;
  onClose(): void;
}) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const titles = useSyncExternalStore(statuses.subscribe, statuses.getSnapshot);
  const [text, setText] = useState(request.text);
  const [selected, setSelected] = useState(() => sendTargets()[0]?.sessionId ?? '');
  const [message, setMessage] = useState<string>();
  const targets = sendTargets();
  const target = targets.find(item => item.sessionId === selected);
  const problem = targets.length ? sendProblem(selected, text) : 'none';

  useEffect(() => { dialog.current?.showModal(); }, []);

  return <dialog className="workspace-dialog send-dialog" ref={dialog} aria-label={labels.sendToTerminal}
    onCancel={event => { event.preventDefault(); onClose(); }}>
    <form onSubmit={event => {
      event.preventDefault();
      const failed = sendToTerminal(selected, text);
      if (failed) setMessage(labels[`send-${failed}`]);
      else if (target) onSent(target.panelId);
    }}>
      <h2>{labels.sendToTerminal}</h2>
      <label>{labels.sendTarget}
        <select value={selected} onChange={event => setSelected(event.target.value)}>
          {!target && <option value={selected}>—</option>}
          {targets.map(({ sessionId, panelId }) => <option key={sessionId} value={sessionId}>{titles.get(panelId)?.title ?? 'Terminal'}</option>)}
        </select>
      </label>
      <label>{labels.sendContent}
        <textarea rows={12} spellCheck={false} value={text} onChange={event => { setText(event.target.value); setMessage(undefined); }} />
      </label>
      <p className="settings-status">
        {labels.sendSize.replace('{lines}', String(text.trimEnd().split('\n').length)).replace('{characters}', String(text.trimEnd().length))}
      </p>
      <p className="settings-status">{request.fromTerminal ? labels.sendTerminalSecrets : labels.sendSecrets}</p>
      <p className="settings-status">{labels.sendNoEnter}</p>
      {(message || problem) && <p role="alert">{message ?? labels[`send-${problem!}`]}</p>}
      <div className="dialog-actions">
        <button type="button" onClick={onClose}>{labels.cancel}</button>
        <button type="button" onClick={() => void copyText(text).then(() => setMessage(labels.copied), error => setMessage(errorMessage(error)))}>{labels.copy}</button>
        <button type="submit" className="button-primary" disabled={Boolean(problem)}>{labels.sendAction}</button>
      </div>
    </form>
  </dialog>;
}

export type CommentDraft = { id?: string; relativePath: string; line: number; text: string; body?: string };

export const commentRequestEvent = 'sdedit:comment';
export function requestComment(draft: CommentDraft) {
  window.dispatchEvent(new CustomEvent<CommentDraft>(commentRequestEvent, { detail: draft }));
}

export function CommentDialog({ draft, store, onClose }: { draft: CommentDraft; store: CommentStore; onClose(): void }) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const [body, setBody] = useState(draft.body ?? '');
  const [error, setError] = useState<string>();

  useEffect(() => { dialog.current?.showModal(); }, []);

  return <dialog className="workspace-dialog send-dialog" ref={dialog} aria-label={labels['add-comment']}
    onCancel={event => { event.preventDefault(); onClose(); }}>
    <form onSubmit={event => {
      event.preventDefault();
      if (!body.trim()) return;
      try {
        if (draft.id) store.edit(draft.id, body);
        else store.add({ relativePath: draft.relativePath, line: draft.line, text: draft.text, body });
        onClose();
      } catch (error) {
        setError(errorMessage(error));
      }
    }}>
      <h2>{draft.relativePath}:{draft.line}</h2>
      <pre className="comment-quote">{draft.text.trim()}</pre>
      <label>{labels.commentBody}
        <textarea autoFocus rows={5} value={body} onChange={event => setBody(event.target.value)}
          onKeyDown={event => {
            if (event.key === 'Enter' && (event.metaKey || event.ctrlKey) && !event.nativeEvent.isComposing) event.currentTarget.form?.requestSubmit();
          }} />
      </label>
      {error && <p role="alert">{error}</p>}
      <div className="dialog-actions">
        <button type="button" onClick={onClose}>{labels.cancel}</button>
        <button type="submit" className="button-primary" disabled={!body.trim()}>{labels.save}</button>
      </div>
    </form>
  </dialog>;
}

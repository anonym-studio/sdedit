import { useEffect, useRef, useState, type FormEvent } from 'react';
import type { EditorDocument } from '../../services/editorDocument';
import type { WorkspaceLanguageService } from '../../services/languageService';
import type { RenamePlan } from '../../services/languageProtocol';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage } from '../../services/tauriBridge';

export function RenameSymbol({ file, target, service, apply, onClose }: {
  file: EditorDocument;
  target: { position: number; content: string };
  service: WorkspaceLanguageService;
  apply(plan: RenamePlan, revision: number): Promise<void>;
  onClose(): void;
}) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const [name, setName] = useState('');
  const [preview, setPreview] = useState<{ plan: RenamePlan; revision: number }>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  useEffect(() => { dialog.current?.showModal(); }, []);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (busy || !name.trim()) return;
    setBusy(true);
    setError(undefined);
    try {
      if (preview) {
        await apply(preview.plan, preview.revision);
        onClose();
        return;
      }
      if (file.getSnapshot().content !== target.content) {
        throw new Error(labels.renameSourceChanged);
      }
      const revision = service.getRevision();
      const plan = await service.request(file, target.content, 'rename', { position: target.position, name: name.trim() });
      if (revision !== service.getRevision()) throw new Error(labels.renameProjectChanged);
      if (plan.error || !plan.files.length) throw new Error(plan.error ?? labels.renameNoEdits);
      setPreview({ plan, revision });
    } catch (error) {
      setError(errorMessage(error));
      setPreview(undefined);
    } finally {
      setBusy(false);
    }
  }

  return <dialog className="workspace-dialog rename-dialog" ref={dialog} aria-label={labels.renameSymbol}
    onCancel={event => { event.preventDefault(); if (!busy) onClose(); }}>
    <form onSubmit={submit}>
      <label>{labels.newSymbolName}<input autoFocus required value={name} disabled={busy} onChange={event => {
        setName(event.target.value);
        setPreview(undefined);
      }} /></label>
      {error && <p role="alert">{error}</p>}
      {preview && <ol className="rename-preview">
        {preview.plan.files.map(file => <li key={file.relativePath}>
          <strong>{file.relativePath}</strong>
          <ul>{file.edits.map((edit, index) => <li key={index}>
            <del>{file.expected.slice(edit.from, edit.to)}</del> → <ins>{edit.insert}</ins>
          </li>)}</ul>
        </li>)}
      </ol>}
      <div className="dialog-actions">
        <button type="button" onClick={onClose} disabled={busy}>{labels.cancel}</button>
        <button type="submit" className="button-primary" disabled={busy || !name.trim()}>
          {preview ? labels.applyRename : labels.previewRename}
        </button>
      </div>
    </form>
  </dialog>;
}

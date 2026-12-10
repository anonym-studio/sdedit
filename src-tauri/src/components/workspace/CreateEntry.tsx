import { useEffect, useRef, useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage, invoke } from '../../services/tauriBridge';

export type EntryKind = 'file' | 'folder';

export function CreateEntry({ parent, kind, renameFrom, onCreate, onClose }: {
  parent: string;
  kind: EntryKind;
  renameFrom?: { path: string; name: string };
  onCreate(entry: { name: string; path: string }): void;
  onClose(): void;
}) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const [name, setName] = useState(renameFrom?.name ?? '');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const title = renameFrom ? labels.rename : kind === 'file' ? labels.newFile : labels.newFolder;
  useEffect(() => { dialog.current?.showModal(); }, []);

  async function create() {
    if (busy) return;
    const cleanName = name.trim();
    if (!cleanName || /^\.{1,2}$/.test(cleanName) || /[/\\]/.test(cleanName)) {
      setError(labels.invalidEntryName);
      return;
    }
    const path = parent + (parent.endsWith('/') || parent.endsWith('\\') ? '' : parent.includes('\\') ? '\\' : '/') + cleanName;
    setBusy(true);
    setError(undefined);
    try {
      if (renameFrom) {
        if (path !== renameFrom.path) await invoke('fs_rename', { from: renameFrom.path, to: path });
      } else if (kind === 'file') {
        await invoke('fs_write_file', { path, content: '', expectedRevision: null });
      } else {
        await invoke('fs_create_dir', { path });
      }
      onCreate({ name: cleanName, path });
    } catch (error) {
      const message = errorMessage(error);
      setError(message === 'conflict' ? labels.entryAlreadyExists : message);
      setBusy(false);
    }
  }

  return <dialog className="workspace-dialog" ref={dialog} aria-label={title}
    onCancel={event => { event.preventDefault(); if (!busy) onClose(); }}>
    <form onSubmit={event => { event.preventDefault(); void create(); }}>
      <label>{title}<input autoFocus required value={name} disabled={busy}
        onChange={event => setName(event.target.value)} /></label>
      {error && <p role="alert">{error}</p>}
      <div className="dialog-actions">
        <button type="button" onClick={onClose} disabled={busy}>{labels.cancel}</button>
        <button className="button-primary" type="submit" disabled={busy}>{renameFrom ? labels.rename : labels.create}</button>
      </div>
    </form>
  </dialog>;
}

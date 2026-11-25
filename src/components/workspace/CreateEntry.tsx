import { useEffect, useRef, useState } from 'react';
import { errorMessage, invoke } from '../../services/tauriBridge';

export type EntryKind = 'file' | 'folder';

export function CreateEntry({ parent, kind, onCreate, onClose }: {
  parent: string;
  kind: EntryKind;
  onCreate(entry: { name: string; path: string }): void;
  onClose(): void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const title = kind === 'file' ? 'New File' : 'New Folder';
  useEffect(() => { dialog.current?.showModal(); }, []);

  async function create() {
    if (busy) return;
    const cleanName = name.trim();
    if (!cleanName || /^\.{1,2}$/.test(cleanName) || /[/\\]/.test(cleanName)) {
      setError('Enter a single file or folder name.');
      return;
    }
    const path = parent + (parent.endsWith('/') || parent.endsWith('\\') ? '' : parent.includes('\\') ? '\\' : '/') + cleanName;
    setBusy(true);
    setError(undefined);
    try {
      if (kind === 'file') {
        await invoke('fs_write_file', { path, content: '', expectedRevision: null });
      } else {
        await invoke('fs_create_dir', { path });
      }
      onCreate({ name: cleanName, path });
    } catch (error) {
      const message = errorMessage(error);
      setError(message === 'conflict' ? 'A file or folder with that name already exists.' : message);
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
        <button type="button" onClick={onClose} disabled={busy}>Cancel</button>
        <button className="button-primary" type="submit" disabled={busy}>Create</button>
      </div>
    </form>
  </dialog>;
}

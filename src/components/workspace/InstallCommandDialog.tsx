import { useEffect, useRef, useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage, invoke } from '../../services/tauriBridge';

type Target = { id: 'user' | 'system'; path: string; state: 'available' | 'installed' | 'outdated' | 'occupied'; existingContent: string | null };
type Info = { targets: Target[]; content: string };

export function InstallCommandDialog({ onClose }: { onClose(): void }) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const [info, setInfo] = useState<Info>();
  const [targetId, setTargetId] = useState<Target['id']>('user');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const [message, setMessage] = useState<string>();

  async function refresh() {
    setInfo(await invoke<Info>('sdedit_command_info'));
  }

  useEffect(() => {
    dialog.current?.showModal();
    void refresh().catch(err => setError(errorMessage(err)));
  }, []);

  const selected = info?.targets.find(target => target.id === targetId);
  async function change(operation: 'install' | 'uninstall') {
    if (!selected || busy) return;
    setBusy(true);
    setError(undefined);
    setMessage(undefined);
    try {
      await invoke(operation === 'install' ? 'sdedit_command_install' : 'sdedit_command_uninstall', { targetId });
      await refresh();
      setMessage(operation === 'install' ? labels.commandInstalled : labels.commandRemoved);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <dialog className="workspace-dialog skill-install-dialog" ref={dialog} aria-label={labels.commandInstallTitle}
      onCancel={event => { event.preventDefault(); if (!busy) onClose(); }}>
      <div className="skill-install-body">
        <h2>{labels.commandInstallTitle}</h2>
        <p className="settings-status">{labels.commandInstallDesc}</p>
        {error && <p className="settings-status" role="alert">{error}</p>}
        {message && <p className="settings-status" role="status">{message}</p>}
        {!info && !error && <p className="settings-status">{labels.loading}</p>}
        {info && <>
          <label>
            <span>{labels.commandInstallDestination}</span>
            <select value={targetId} disabled={busy} onChange={event => { setTargetId(event.target.value as Target['id']); setMessage(undefined); }}>
              {info.targets.map(target => <option key={target.id} value={target.id}>
                {target.id === 'user' ? labels.commandUserLocation : labels.commandSystemLocation} · {target.path}
              </option>)}
            </select>
          </label>
          {selected && <p className="settings-status"><strong>{labels.skillInstallPath}:</strong> <code>{selected.path}</code> · {
            selected.state === 'installed' ? labels.commandStateInstalled : selected.state === 'outdated' ? labels.commandStateOutdated : selected.state === 'occupied' ? labels.commandStateOccupied : labels.commandStateAvailable
          }</p>}
          <p className="settings-status">{selected?.id === 'user' ? labels.commandUserHint : labels.commandSystemHint}</p>
          {selected?.state === 'outdated' && selected.existingContent &&
            <label className="settings-json-field"><span>{labels.commandExistingPreview}</span><pre className="agent-hooks-diff">{selected.existingContent}</pre></label>}
          <label className="settings-json-field"><span>{labels.commandInstallPreview}</span><pre className="agent-hooks-diff">{info.content}</pre></label>
        </>}
        <div className="dialog-actions">
          <button type="button" onClick={onClose} disabled={busy}>{labels.close}</button>
          {(selected?.state === 'installed' || selected?.state === 'outdated') && <button type="button" disabled={busy} onClick={() => void change('uninstall')}>{labels.commandRemoveAction}</button>}
          {selected?.state === 'available' && <button type="button" className="button-primary" disabled={busy} onClick={() => void change('install')}>{labels.commandInstallAction}</button>}
        </div>
      </div>
    </dialog>
  );
}

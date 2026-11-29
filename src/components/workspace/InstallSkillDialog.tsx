// A3: アプリからエージェント用スキル（wsctl-terminals）を確認・インストールするダイアログ
import { useEffect, useRef, useState } from 'react';
import { formatLineDiffPreview } from '../../services/agentHooks';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { getSettings } from '../../services/settings';
import { errorMessage, invoke } from '../../services/tauriBridge';

type SkillInstallState = 'not_installed' | 'up_to_date' | 'outdated' | 'modified';

type SkillTargetInfo = {
  id: string;
  scope: 'workspace' | 'user';
  labelEn: string;
  labelJa: string;
  targetPath: string;
  state: SkillInstallState;
  existingContent: string | null;
  bundledContent: string;
  reloadHintEn: string;
  reloadHintJa: string;
};

export function InstallSkillDialog({ onClose }: { onClose(): void }) {
  const labels = useDisplayLanguage();
  const isJa = getSettings().language === 'ja';
  const dialog = useRef<HTMLDialogElement>(null);
  const [targets, setTargets] = useState<SkillTargetInfo[]>([]);
  const [selectedId, setSelectedId] = useState<string>('');
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const [installedHint, setInstalledHint] = useState<string>();

  useEffect(() => {
    dialog.current?.showModal();
    if (!window.__TAURI__) {
      setLoading(false);
      return;
    }
    void invoke<SkillTargetInfo[]>('agent_skill_status')
      .then(list => {
        setTargets(list);
        if (list.length) setSelectedId(list[0].id);
      })
      .catch(err => setError(errorMessage(err)))
      .finally(() => setLoading(false));
  }, []);

  const selected = targets.find(item => item.id === selectedId) ?? targets[0];

  const stateLabel = (state: SkillInstallState) => {
    switch (state) {
      case 'not_installed': return labels.skillStateNotInstalled;
      case 'up_to_date': return labels.skillStateUpToDate;
      case 'outdated': return labels.skillStateOutdated;
      case 'modified': return labels.skillStateModified;
    }
  };

  async function installSelected() {
    if (!selected || busy) return;
    setBusy(true);
    setError(undefined);
    setInstalledHint(undefined);
    try {
      const updated = await invoke<SkillTargetInfo | null>('agent_skill_install', { targetId: selected.id });
      if (updated) {
        setTargets(prev => prev.map(item => (item.id === updated.id ? updated : item)));
        setInstalledHint(isJa ? updated.reloadHintJa : updated.reloadHintEn);
      }
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  const previewText = selected
    ? (selected.existingContent !== null
      ? formatLineDiffPreview(selected.existingContent, selected.bundledContent)
      : selected.bundledContent)
    : '';

  return (
    <dialog
      className="workspace-dialog skill-install-dialog"
      ref={dialog}
      aria-label={labels['install-agent-skill']}
      onCancel={event => { event.preventDefault(); if (!busy) onClose(); }}
    >
      <div className="skill-install-body">
        <h2>{labels['install-agent-skill']}</h2>
        <p className="settings-status">{labels.skillInstallDesc}</p>
        {loading && <p className="settings-status">{labels.loading}</p>}
        {error && <p className="settings-status" role="alert">{error}</p>}
        {installedHint && <p className="settings-status" role="status">{labels.skillInstalledNotice} {installedHint}</p>}
        {!loading && targets.length > 0 && selected && (
          <>
            <label>
              <span>{labels.skillInstallTarget}</span>
              <select
                value={selected.id}
                disabled={busy}
                onChange={event => {
                  setSelectedId(event.target.value);
                  setError(undefined);
                  setInstalledHint(undefined);
                }}
              >
                {targets.map(item => (
                  <option key={item.id} value={item.id}>
                    {isJa ? item.labelJa : item.labelEn} [{stateLabel(item.state)}]
                  </option>
                ))}
              </select>
            </label>
            <p className="settings-status">
              <strong>{labels.skillInstallPath}:</strong> <code>{selected.targetPath}</code> ({stateLabel(selected.state)})
            </p>
            <label className="settings-json-field">
              <span>{selected.existingContent !== null ? labels.agentHooksDiffPreview : labels.skillInstallPreview}</span>
              <pre className="agent-hooks-diff">{previewText}</pre>
            </label>
          </>
        )}
        <div className="dialog-actions">
          <button type="button" onClick={onClose} disabled={busy}>{labels.close}</button>
          {selected && (
            <button
              type="button"
              className="button-primary"
              disabled={busy || selected.state === 'up_to_date'}
              onClick={() => void installSelected()}
            >
              {selected.state === 'up_to_date' ? labels.skillStateUpToDate : labels.skillInstallAction}
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}

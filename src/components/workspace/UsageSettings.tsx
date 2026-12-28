import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { buildStatusLinePreview } from '../../services/agentHooks';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { usageMinutes, type UsageSettings as Settings } from '../../services/settings';
import {
  formatTime, getUsage, subscribeUsage, takeRequestedUsageSettings, usageAgentNames, usageAgents, usageSectionEvent, usageStateLabel, type UsageAgent,
} from '../../services/usage';
import { errorMessage } from '../../services/tauriBridge';
import { copyText } from './ContextMenu';

/** US0: 設定画面の、エージェントごとの使用量の区画 */
export function UsageSettings({ value, language, onChange }: {
  value: Settings;
  language: 'en' | 'ja';
  onChange(next: Settings): void;
}) {
  const labels = useDisplayLanguage();
  const usage = useSyncExternalStore(subscribeUsage, getUsage);
  const container = useRef<HTMLFieldSetElement>(null);

  useEffect(() => {
    const show = () => {
      const agent = takeRequestedUsageSettings();
      if (agent) container.current?.querySelector(`[data-agent="${agent}"]`)?.scrollIntoView({ block: 'start' });
    };
    show();
    window.addEventListener(usageSectionEvent, show);
    return () => window.removeEventListener(usageSectionEvent, show);
  }, []);

  const update = (agent: UsageAgent, patch: Partial<Settings['antigravity']>) =>
    onChange({ ...value, [agent]: { ...value[agent], ...patch } });

  return <fieldset ref={container} className="settings-group">
    <legend>{labels.usageSection}</legend>
    <p className="settings-status">{labels.usageNotice}</p>
    {usageAgents.map(agent => {
      const { enabled, statusBar, terminal } = value[agent];
      const current = usage.find(item => item.agent === agent);
      return <div key={agent} className="usage-settings" data-agent={agent} role="group" aria-label={usageAgentNames[agent]}>
        <h4>{usageAgentNames[agent]}</h4>
        <p className="settings-status">{labels[`usage-about-${agent}`]}</p>
        <label className="settings-checkbox">
          <input type="checkbox" checked={enabled} onChange={event => update(agent, { enabled: event.target.checked })} />
          <span>{labels.usageCollect}</span>
        </label>
        <label className="settings-checkbox">
          <input type="checkbox" disabled={!enabled} checked={statusBar} onChange={event => update(agent, { statusBar: event.target.checked })} />
          <span>{labels.usageInStatusBar}</span>
        </label>
        <label className="settings-checkbox">
          <input type="checkbox" disabled={!enabled} checked={terminal} onChange={event => update(agent, { terminal: event.target.checked })} />
          <span>{labels.usageInTerminal}</span>
        </label>
        {agent === 'codex' && <label>
          <span>{labels.usageCodexPath}</span>
          <input disabled={!enabled} value={value.codex.path} placeholder={labels.usageCodexDefault}
            onChange={event => update(agent, { path: event.target.value })} />
        </label>}
        {agent === 'antigravity' && <div className="settings-grid">
          <label>
            <span>{labels.languageServerPath}</span>
            <input disabled={!enabled} value={value.antigravity.path} placeholder={labels.languageServerDetect}
              onChange={event => update(agent, { path: event.target.value })} />
          </label>
          <label>
            <span>{labels.usageInterval}</span>
            <select disabled={!enabled} value={value.antigravity.minutes} onChange={event => update(agent, { minutes: Number(event.target.value) })}>
              {usageMinutes.map(minutes => <option key={minutes} value={minutes}>
                {minutes ? labels.usageEveryMinutes.replace('{minutes}', String(minutes)) : labels.usageManual}
              </option>)}
            </select>
          </label>
        </div>}
        {agent === 'claude' && <StatusLineSetup disabled={!enabled} />}
        {current && <p className="settings-status">
          {labels.usageState}: {usageStateLabel(current, labels)}
          {current.observedAt !== null && ` · ${labels.usageObserved.replace('{time}', formatTime(current.observedAt, language))}`}
        </p>}
      </div>;
    })}
  </fieldset>;
}

/** US1: `~/.claude/settings.json` の変更後の内容を示す。ファイルは読み書きしない */
function StatusLineSetup({ disabled }: { disabled: boolean }) {
  const labels = useDisplayLanguage();
  const [existing, setExisting] = useState('');
  const [copied, setCopied] = useState(false);
  const [copyError, setCopyError] = useState<string>();
  const preview = buildStatusLinePreview(existing, /Win/.test(navigator.platform));
  return <details className="usage-statusline">
    <summary>{labels.usageStatusLine}</summary>
    <p className="settings-status">{labels.usageStatusLineHelp}</p>
    <textarea rows={4} spellCheck={false} disabled={disabled} aria-label={labels.usageStatusLineExisting} placeholder={labels.usageStatusLineExisting}
      value={existing} onChange={event => { setExisting(event.target.value); setCopied(false); setCopyError(undefined); }} />
    {!preview.ok ? <p className="settings-status" role="alert">{preview.error}</p>
      : preview.merged === existing ? <p className="settings-status" role="status">{labels.usageStatusLineDone}</p>
        : <>
          <pre className="agent-hooks-diff" aria-label={labels.agentHooksDiffPreview}>{preview.diff}</pre>
          {copyError && <p className="settings-status" role="alert">{copyError}</p>}
          <div className="dialog-actions">
            {copied && <span className="settings-status" role="status">{labels.agentHooksCopied}</span>}
            <button type="button" className="button-secondary" disabled={disabled}
              onClick={() => void copyText(preview.merged).then(
                () => { setCopied(true); setCopyError(undefined); }, error => { setCopied(false); setCopyError(errorMessage(error)); })}>{labels.agentHooksCopySnippet}</button>
          </div>
        </>}
  </details>;
}

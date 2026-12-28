import { useEffect, useState, useSyncExternalStore } from 'react';
import type { IDockviewPanelProps } from 'dockview-react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { getSettings, subscribeSettings } from '../../services/settings';
import { invoke } from '../../services/tauriBridge';
import {
  enableUsage, formatPercent, formatRemaining, formatTime, getUsage, requestUsageSettings, subscribeUsage, usageAgentNames, usageLevel,
  usageStateLabel, windowExpired, windowName, type AgentUsage, type UsageWindow,
} from '../../services/usage';

/** US4: エージェントごとの利用枠 */
export function UsageTab({ params }: IDockviewPanelProps<{ openSettings(): void }>) {
  const labels = useDisplayLanguage();
  const { usage: settings, language } = useSyncExternalStore(subscribeSettings, getSettings);
  const usage = useSyncExternalStore(subscribeUsage, getUsage);
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  function row(window: UsageWindow, index: number) {
    const name = windowName(window, labels);
    if (windowExpired(window, now)) {
      return <li key={index} className="usage-window">
        <span>{name}</span>
        <span className="usage-reset">{labels.usageResetDone}</span>
      </li>;
    }
    return <li key={index} className="usage-window">
      <span>{name}</span>
      <progress max={100} value={Math.min(100, window.usedPercent)} aria-label={name} data-level={usageLevel(window.usedPercent)} />
      <strong>{formatPercent(window.usedPercent)}</strong>
      <span className="usage-reset">{window.resetsAt === null ? labels.usageNoReset : labels.usageResets
        .replace('{remaining}', formatRemaining(window.resetsAt, now))
        .replace('{time}', formatTime(window.resetsAt, language))}</span>
    </li>;
  }

  function section(value: AgentUsage) {
    const { agent } = value;
    const { enabled } = settings[agent];
    return <section key={agent} className="usage-agent" aria-label={usageAgentNames[agent]}>
      <header>
        <h3>{usageAgentNames[agent]}</h3>
        {enabled && <span className="settings-status">
          {usageStateLabel(value, labels)}
          {value.observedAt !== null && ` · ${labels.usageObserved.replace('{time}', formatTime(value.observedAt, language))}`}
        </span>}
        <button type="button" className="button-secondary" onClick={() => { params.openSettings(); requestUsageSettings(agent); }}>{labels.settings}</button>
      </header>
      {enabled ? <>
        {value.groups.map((group, index) => <div key={index}>
          {group.name && <h4>{group.name}</h4>}
          <ul>{group.windows.map(row)}</ul>
        </div>)}
        {agent === 'claude' && <p className="settings-status">{value.state === 'waiting' ? labels.usageClaudeWaiting : labels.usageClaudeUpdates}</p>}
      </> : <>
        <p className="settings-status">{labels[`usage-about-${agent}`]}</p>
        <button type="button" className="button-primary" onClick={() => enableUsage(agent)}>{labels.usageEnable}</button>
      </>}
    </section>;
  }

  return <section className="search-panel usage-panel" aria-label={labels.usage}>
    <div className="diff-toolbar">
      <span>{labels.usageNotice}</span>
      <button className="button-secondary" disabled={!settings.codex.enabled && !settings.antigravity.enabled}
        onClick={() => { setNow(Date.now()); void invoke('usage_refresh').catch(() => undefined); }}>{labels.usageRefresh}</button>
    </div>
    <div className="usage-agents">{usage.map(section)}</div>
  </section>;
}

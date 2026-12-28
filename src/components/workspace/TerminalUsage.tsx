import { useEffect, useState, useSyncExternalStore } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { getSettings, subscribeSettings } from '../../services/settings';
import {
  formatPercent, formatRemaining, formatTime, getUsage, leadingGroup, subscribeUsage, usageAgentNames, usageLevel, windowExpired, windowName,
  type UsageAgent,
} from '../../services/usage';

/** US6: 端末で動いているエージェントの、枠ごとの使用率とリセットまでの時間 */
export function TerminalUsage({ agent }: { agent: UsageAgent }) {
  const labels = useDisplayLanguage();
  const { usage: settings, language } = useSyncExternalStore(subscribeSettings, getSettings);
  const usage = useSyncExternalStore(subscribeUsage, getUsage).find(value => value.agent === agent);
  const [now, setNow] = useState(() => Date.now());
  const group = usage && settings[agent].enabled && settings[agent].terminal ? leadingGroup(usage, now) : undefined;
  const active = group !== undefined;

  useEffect(() => {
    if (!active) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, [active, usage]);

  if (!usage || !group) return null;
  const items = group.windows.map(value => {
    const name = windowName(value, labels);
    if (windowExpired(value, now)) return { name, percent: '—', level: 'normal', remaining: undefined, detail: `${name}: ${labels.usageResetDone}` };
    const percent = formatPercent(value.usedPercent);
    const remaining = value.resetsAt === null ? undefined : formatRemaining(value.resetsAt, now);
    const reset = remaining === undefined ? labels.usageNoReset
      : labels.usageResets.replace('{remaining}', remaining).replace('{time}', formatTime(value.resetsAt!, language));
    return { name, percent, level: usageLevel(value.usedPercent), remaining, detail: `${name}: ${percent} · ${reset}` };
  });
  const title = [
    [usageAgentNames[agent], group.name].filter(Boolean).join(' · '),
    ...items.map(item => item.detail),
    usage.observedAt !== null && labels.usageObserved.replace('{time}', formatTime(usage.observedAt, language)),
  ].filter(Boolean).join('\n');
  return <span className="terminal-usage" role="img" title={title} aria-label={title}>
    {items.map((item, index) => <span key={index}>
      {item.name} <strong data-level={item.level}>{item.percent}</strong>{item.remaining && ` ↻ ${item.remaining}`}
    </span>)}
  </span>;
}

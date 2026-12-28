// AG-16: エージェントの使用量。値は各 CLI が出した使用率で、収集はバックエンドにある
import { getSettings, subscribeSettings, updateSettings } from './settings';
import { invoke, listen } from './tauriBridge';

export const usageAgents = ['claude', 'codex', 'antigravity'] as const;
export type UsageAgent = (typeof usageAgents)[number];
export const usageAgentNames: Record<UsageAgent, string> = { claude: 'Claude Code', codex: 'Codex CLI', antigravity: 'Antigravity CLI' };
export const usageAgentShortNames: Record<UsageAgent, string> = { claude: 'Claude', codex: 'Codex', antigravity: 'AGY' };

export type UsageWindow = { minutes: number | null; label: string | null; usedPercent: number; resetsAt: number | null };
export type AgentUsage = {
  agent: UsageAgent;
  state: 'off' | 'waiting' | 'ok' | 'notFound' | 'failed';
  observedAt: number | null;
  groups: { name: string | null; windows: UsageWindow[] }[];
  error: 'signedOut' | 'timedOut' | 'unreadable' | 'failed' | null;
};

let snapshot: AgentUsage[] = usageAgents.map(agent => ({ agent, state: 'off', observedAt: null, groups: [], error: null }));
const listeners = new Set<() => void>();

export const getUsage = () => snapshot;

export function subscribeUsage(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

function receive(values: AgentUsage[]) {
  snapshot = values;
  for (const listener of listeners) listener();
}

/** 設定をバックエンドに伝え、値の変化を受け取る */
export function connectUsage() {
  let sent = '';
  let events = 0;
  const configure = () => {
    const settings = getSettings().usage;
    if (JSON.stringify(settings) === sent) return;
    sent = JSON.stringify(settings);
    void invoke('usage_configure', { settings }).catch(() => undefined);
  };
  const subscription = listen<AgentUsage[]>('usage:changed', ({ payload }) => { events += 1; receive(payload); });
  void subscription.then(async () => {
    configure();
    const before = events;
    const values = await invoke<AgentUsage[]>('usage_snapshot');
    // 待つ間に届いたイベントの方が新しい
    if (events === before) receive(values);
  }).catch(() => undefined);
  const stop = subscribeSettings(configure);
  return () => {
    stop();
    void subscription.then(unlisten => unlisten()).catch(() => undefined);
  };
}

export function enableUsage(agent: UsageAgent) {
  const { usage } = getSettings();
  updateSettings({ usage: { ...usage, [agent]: { ...usage[agent], enabled: true } } });
}

/** リセットの時刻を過ぎた枠の割合は、次の応答まで分からない。0% とは推定しない */
export function windowExpired(window: UsageWindow, now: number) {
  return window.resetsAt !== null && window.resetsAt * 1000 <= now;
}

export function highestWindow(usage: AgentUsage, now: number) {
  return usage.groups
    .flatMap(group => group.windows.map(window => ({ group: group.name, window })))
    .filter(({ window }) => !windowExpired(window, now))
    .reduce<{ group: string | null; window: UsageWindow } | undefined>(
      (best, next) => !best || next.window.usedPercent > best.window.usedPercent ? next : best, undefined);
}

/** 最も使用率の高い枠があるグループ。すべてリセット済みなら先頭を返す */
export function leadingGroup(usage: AgentUsage, now: number) {
  const highest = highestWindow(usage, now)?.window;
  return usage.groups.find(group => highest && group.windows.includes(highest)) ?? usage.groups[0];
}

const usageProcesses: Record<string, UsageAgent> = { claude: 'claude', codex: 'codex', agy: 'antigravity' };
/** 端末の前面のプロセス名から、エージェントを判定する */
export function usageAgentForProcess(process: string | null): UsageAgent | undefined {
  const name = process?.toLowerCase().replace(/\.exe$/, '') ?? '';
  return Object.hasOwn(usageProcesses, name) ? usageProcesses[name] : undefined;
}

export function usageLevel(percent: number) {
  return percent >= 90 ? 'high' : percent >= 70 ? 'warning' : 'normal';
}

/** 100% に達していない値を 100% と表示しないように、切り捨てる */
export const formatPercent = (percent: number) => `${Math.floor(percent + 1e-6)}%`;

export function formatRemaining(resetsAt: number, now: number) {
  const minutes = Math.max(1, Math.ceil((resetsAt * 1000 - now) / 60_000));
  const days = Math.floor(minutes / 1440);
  const hours = Math.floor(minutes / 60) % 24;
  if (days) return `${days}d ${hours}h`;
  return hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
}

export function formatTime(seconds: number, language: 'en' | 'ja') {
  return new Intl.DateTimeFormat(language, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }).format(seconds * 1000);
}

type UsageLabels = Record<'usageFiveHours' | 'usageWeek' | 'usageWindow', string>;
export function windowName(window: UsageWindow, labels: UsageLabels) {
  if (window.minutes === 300) return labels.usageFiveHours;
  if (window.minutes === 10_080) return labels.usageWeek;
  if (window.label) return window.label;
  return window.minutes ? `${window.minutes}m` : labels.usageWindow;
}

type StateLabels = Record<'usageWaiting' | 'usageOk' | 'usageOff' | 'usageNotFound' | 'usageSignedOut' | 'usageTimedOut' | 'usageUnreadable' | 'usageFailed', string>;
export function usageStateLabel({ state, error }: AgentUsage, labels: StateLabels) {
  if (state === 'failed') {
    return error === 'signedOut' ? labels.usageSignedOut : error === 'timedOut' ? labels.usageTimedOut
      : error === 'unreadable' ? labels.usageUnreadable : labels.usageFailed;
  }
  return { off: labels.usageOff, waiting: labels.usageWaiting, ok: labels.usageOk, notFound: labels.usageNotFound }[state];
}

// 設定画面を、指定したエージェントの区画を表示した状態で開く
let requestedSection: UsageAgent | undefined;
export const usageSectionEvent = 'sdedit:usage-settings';
export function requestUsageSettings(agent: UsageAgent) {
  requestedSection = agent;
  window.dispatchEvent(new CustomEvent(usageSectionEvent));
}
export function takeRequestedUsageSettings() {
  const section = requestedSection;
  requestedSection = undefined;
  return section;
}

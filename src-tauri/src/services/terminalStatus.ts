// AG-01 / AG-02 / AG-15: 端末ごとの状態（待機・実行中・入力待ち・完了・異常）と判定根拠を保持し、待ち時間順で並べ替える

export type TerminalLifecycleState = 'idle' | 'running' | 'waiting' | 'completed' | 'error';

export type TerminalStatusEntry = {
  panelId: string;
  sessionId: string;
  title: string;
  state: TerminalLifecycleState;
  reason: string;
  updatedAt: number;
};

const statePriority: Record<TerminalLifecycleState, number> = {
  waiting: 0,
  error: 1,
  running: 2,
  completed: 3,
  idle: 4,
};

/** 前面のプロセス。`shell` は、起動したシェルがプロンプト側にあること（macOS／Linux） */
export type TerminalForeground = { shell: boolean; group: number };

export type TerminalActivity = {
  /** 判定できないシェルは、合図を受けるまで状態がない */
  state?: TerminalLifecycleState;
  reason: string;
  foreground?: TerminalForeground;
  /** この時刻まで前面がシェルのままなら「待機」にする */
  idleAt?: number;
  /** 入力待ちを通知した時に前面にいたプログラム */
  waitingFor?: { group: number; since: number };
};

export type TerminalActivityEvent =
  | { type: 'input'; now: number }
  | { type: 'foreground'; foreground: TerminalForeground; now: number }
  | { type: 'signal'; state: 'waiting' | 'completed' | 'error'; reason: string; now: number }
  | { type: 'tick'; now: number };

const idleDelay = 1000;
const waitingProgramDuration = 2000;

export function initialActivity(state: TerminalLifecycleState | undefined, reason: string): TerminalActivity {
  return { state, reason };
}

/** シェルのプロンプトで鳴ったベル（補完の候補がない場合など）は、合図として扱わない */
export function ignoresBell(activity: TerminalActivity) {
  return activity.foreground?.shell === true;
}

export function advanceActivity(activity: TerminalActivity, event: TerminalActivityEvent): TerminalActivity {
  const { state, foreground } = activity;
  switch (event.type) {
    case 'input':
      if (!state) return activity;
      return {
        state: 'running', reason: 'Input submitted', foreground,
        idleAt: foreground?.shell ? event.now + idleDelay : undefined,
      };
    case 'signal':
      return {
        state: event.state, reason: event.reason, foreground,
        waitingFor: event.state === 'waiting' && foreground && !foreground.shell
          ? { group: foreground.group, since: event.now } : undefined,
      };
    case 'tick':
      if (state !== 'running' || activity.idleAt === undefined || event.now < activity.idleAt) return activity;
      return { state: 'idle', reason: 'Shell prompt', foreground };
    case 'foreground': {
      const next = event.foreground;
      if (foreground && foreground.shell === next.shell && foreground.group === next.group) return activity;
      const moved = { ...activity, foreground: next };
      if (state === 'running') return { ...moved, idleAt: next.shell ? event.now + idleDelay : undefined };
      if (state === 'idle' && !next.shell) return { state: 'running', reason: 'Program running', foreground: next };
      if (state !== 'waiting') return moved;
      const asked = activity.waitingFor;
      if (!asked) return next.shell ? moved : { ...moved, waitingFor: { group: next.group, since: event.now } };
      if (asked.group === next.group) return moved;
      // 通知したプログラムがしばらく動いてから終了した場合は、対話を終えたものとする
      if (next.shell && event.now - asked.since >= waitingProgramDuration) {
        return { state: 'idle', reason: 'Shell prompt', foreground: next };
      }
      return { ...moved, waitingFor: undefined };
    }
  }
}

export function sortTerminalStatuses(entries: Iterable<TerminalStatusEntry>): TerminalStatusEntry[] {
  return [...entries].sort((a, b) => {
    const prioDiff = statePriority[a.state] - statePriority[b.state];
    if (prioDiff !== 0) return prioDiff;
    // 同じ状態内では待ち時間が長い（updatedAt が古い）順
    return a.updatedAt - b.updatedAt;
  });
}

export class TerminalStatusStore {
  private entries = new Map<string, TerminalStatusEntry>();
  private listeners = new Set<() => void>();

  getSnapshot = () => this.entries;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  private emit() {
    this.entries = new Map(this.entries);
    for (const listener of this.listeners) listener();
  }

  upsert(entry: Omit<TerminalStatusEntry, 'updatedAt'> & { updatedAt?: number }) {
    const existing = this.entries.get(entry.panelId);
    const updatedAt = entry.updatedAt
      ?? (existing && existing.state === entry.state && existing.reason === entry.reason
        ? existing.updatedAt
        : Date.now());
    this.entries.set(entry.panelId, { ...entry, updatedAt });
    this.emit();
  }

  updateTitle(panelId: string, title: string) {
    const existing = this.entries.get(panelId);
    if (!existing || existing.title === title) return;
    this.entries.set(panelId, { ...existing, title });
    this.emit();
  }

  remove(panelId: string) {
    if (!this.entries.delete(panelId)) return;
    this.emit();
  }

  listSorted(): TerminalStatusEntry[] {
    return sortTerminalStatuses(this.entries.values());
  }

  nextWaiting(currentPanelId?: string): TerminalStatusEntry | undefined {
    const candidates = this.listSorted().filter(entry => entry.state === 'waiting' || entry.state === 'error');
    if (!candidates.length) return undefined;
    if (!currentPanelId) return candidates[0];
    const index = candidates.findIndex(entry => entry.panelId === currentPanelId);
    if (index === -1) return candidates[0];
    return candidates[(index + 1) % candidates.length];
  }
}

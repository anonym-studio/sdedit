// AG-01 / AG-02: 端末ごとの状態（実行中・入力待ち・完了・異常）と判定根拠を保持し、待ち時間順で並べ替える

export type TerminalLifecycleState = 'running' | 'waiting' | 'completed' | 'error';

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
};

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

export type Attention = { kind: 'notice' | 'completed' | 'error'; message: string };

export class TerminalAttention {
  private entries = new Map<string, Attention>();
  private listeners = new Set<() => void>();

  getSnapshot = () => this.entries;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  set(panel: string, attention?: Attention) {
    if (!attention && !this.entries.has(panel)) return;
    this.entries = new Map(this.entries);
    if (attention) this.entries.set(panel, attention);
    else this.entries.delete(panel);
    for (const listener of this.listeners) listener();
  }
}

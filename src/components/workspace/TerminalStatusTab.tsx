import { useEffect, useState, useSyncExternalStore } from 'react';
import type { IDockviewPanelProps } from 'dockview-react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { sortTerminalStatuses, type TerminalLifecycleState, type TerminalStatusStore } from '../../services/terminalStatus';
import { ContextMenu, copyText, menuAt, type ContextMenuState } from './ContextMenu';

function formatElapsed(updatedAt: number, now: number) {
  const sec = Math.max(0, Math.floor((now - updatedAt) / 1000));
  if (sec < 60) return `${sec}s`;
  const min = Math.floor(sec / 60);
  if (min < 60) return `${min}m`;
  return `${Math.floor(min / 60)}h ${min % 60}m`;
}

export function TerminalStatusTab({ params }: IDockviewPanelProps<{
  statuses: TerminalStatusStore;
  focusTerminal(panelId: string): void;
}>) {
  const labels = useDisplayLanguage();
  const snapshot = useSyncExternalStore(params.statuses.subscribe, params.statuses.getSnapshot);
  const [now, setNow] = useState(() => Date.now());
  const [context, setContext] = useState<ContextMenuState>();

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 5000);
    return () => window.clearInterval(timer);
  }, []);

  const entries = sortTerminalStatuses(snapshot.values());
  const stateLabel: Record<TerminalLifecycleState, string> = {
    idle: labels.terminalStateIdle,
    running: labels.terminalStateRunning,
    waiting: labels.terminalStateWaiting,
    completed: labels.terminalStateCompleted,
    error: labels.terminalStateError,
  };

  return (
    <section className="search-panel terminal-status-panel" aria-label={labels['terminal-status']}>
      <p className="notice" role="status">
        {entries.length ? labels.terminalStatusHint : labels.noActiveTerminals}
      </p>
      <ol className="search-results">
        {entries.map(entry => (
          <li key={entry.panelId}>
            <button
              type="button"
              onClick={() => params.focusTerminal(entry.panelId)}
              onContextMenu={event => setContext(menuAt(event, [
                { id: 'go-to-terminal', label: labels.goToTerminal, run: () => params.focusTerminal(entry.panelId) },
                { id: 'copy-terminal-id', label: labels.copyTerminalId, disabled: !entry.sessionId, run: () => void copyText(entry.sessionId).catch(() => undefined) },
                { id: 'rename-terminal', label: labels.renameTerminal, run: () => {
                  params.focusTerminal(entry.panelId);
                  requestAnimationFrame(() => {
                    window.dispatchEvent(new CustomEvent('sdedit:panel-action', { detail: { panelId: entry.panelId, action: 'rename-terminal' } }));
                  });
                } },
              ]))}
            >
              <span className="terminal-state-badge" data-state={entry.state}>
                {stateLabel[entry.state]}
              </span>
              <strong>{entry.title}</strong>
              <span>{entry.reason} · {formatElapsed(entry.updatedAt, now)}</span>
            </button>
          </li>
        ))}
      </ol>
      {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
    </section>
  );
}

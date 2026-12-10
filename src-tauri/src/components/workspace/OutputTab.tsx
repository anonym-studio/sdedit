import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { IDockviewPanelProps } from 'dockview-react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import type { WorkspaceOutput } from '../../services/workspaceOutput';
import { ContextMenu, copyText, menuAt, selectElementContents, type ContextMenuState } from './ContextMenu';

export function OutputTab({ api, params }: IDockviewPanelProps<{ output: WorkspaceOutput }>) {
  const labels = useDisplayLanguage();
  const channels = useSyncExternalStore(params.output.subscribe, params.output.getSnapshot);
  const viewport = useRef<HTMLPreElement>(null);
  const [context, setContext] = useState<ContextMenuState>();
  const [selected, setSelected] = useState('system');
  const [filter, setFilter] = useState('');
  const [follow, setFollow] = useState(true);
  const [capture, setCapture] = useState(false);
  const channel = channels.find(channel => channel.id === selected) ?? channels[0];
  const text = channel?.text ?? '';
  const term = filter.toLowerCase();
  const lines = term ? text.split('\n').filter(line => line.toLowerCase().includes(term)).join('\n') : text;

  useEffect(() => {
    if (!capture) return;
    let stop: (() => void) | undefined;
    function update(visible: boolean) {
      if (visible) stop ??= params.output.captureTerminalOutput();
      else {
        stop?.();
        stop = undefined;
      }
    }
    const subscription = api.onDidVisibilityChange(({ isVisible }) => update(isVisible));
    update(api.isVisible);
    return () => {
      subscription.dispose();
      stop?.();
    };
  }, [api, capture, params.output]);

  useLayoutEffect(() => {
    if (follow && viewport.current) viewport.current.scrollTop = viewport.current.scrollHeight;
  }, [follow, lines]);

  return <section className="search-panel output-panel" aria-label={labels.output}>
    <div className="diff-toolbar output-toolbar">
      <select aria-label={labels.outputChannel} value={channel?.id ?? ''} onChange={event => setSelected(event.target.value)}>
        {!channels.length && <option value="" disabled>{labels.noChannels}</option>}
        {channels.map(entry => <option key={entry.id} value={entry.id}>{entry.title}</option>)}
      </select>
      <input placeholder={labels.filterOutput} aria-label={labels.filterOutput} value={filter} onChange={event => setFilter(event.target.value)} />
      <label><input type="checkbox" checked={follow} onChange={event => setFollow(event.target.checked)} /> {labels.followOutput}</label>
      <label><input type="checkbox" checked={capture} onChange={event => setCapture(event.target.checked)} /> {labels.captureTerminalOutput}</label>
    </div>
    <pre
      className="output-content"
      tabIndex={0}
      ref={viewport}
      onContextMenu={event => {
        const selectedText = window.getSelection()?.toString() ?? '';
        setContext(menuAt(event, [
          { id: 'copy', label: labels.copy, disabled: !selectedText, run: () => void copyText(selectedText).catch(() => undefined) },
          { id: 'select-all', label: labels.selectAll, run: () => selectElementContents(viewport.current) },
        ]));
      }}
    >
      {lines || (filter ? labels.noMatchingLines : labels.noOutputYet)}
    </pre>
    {context && <ContextMenu menu={context} dismiss={() => setContext(undefined)} />}
  </section>;
}

import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { IDockviewPanelProps } from 'dockview-react';
import type { WorkspaceOutput } from '../../services/workspaceOutput';

export function OutputTab({ api, params }: IDockviewPanelProps<{ output: WorkspaceOutput }>) {
  const channels = useSyncExternalStore(params.output.subscribe, params.output.getSnapshot);
  const viewport = useRef<HTMLPreElement>(null);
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

  return <section className="search-panel output-panel" aria-label="Workspace Output">
    <div className="diff-toolbar output-toolbar">
      <select aria-label="Output channel" value={channel?.id ?? ''} onChange={event => setSelected(event.target.value)}>
        {!channels.length && <option value="" disabled>No channels</option>}
        {channels.map(entry => <option key={entry.id} value={entry.id}>{entry.title}</option>)}
      </select>
      <input placeholder="Filter output" aria-label="Filter output" value={filter} onChange={event => setFilter(event.target.value)} />
      <label><input type="checkbox" checked={follow} onChange={event => setFollow(event.target.checked)} /> Follow</label>
      <label><input type="checkbox" checked={capture} onChange={event => setCapture(event.target.checked)} /> Capture Terminal Output</label>
    </div>
    <pre className="output-content" tabIndex={0} ref={viewport}>{lines || (filter ? 'No matching lines' : 'No output yet')}</pre>
  </section>;
}

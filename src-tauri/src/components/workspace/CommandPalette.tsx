import { useDisplayLanguage } from '../../services/displayLanguage';
import { useEffect, useRef, useState } from 'react';

export type PaletteCommand = { id: string; label: string; shortcut?: string };

export function CommandPalette({ commands, onClose, onRun }: {
  commands: readonly PaletteCommand[];
  onClose(): void;
  onRun(id: string): void;
}) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const words = query.toLowerCase().trim().split(/\s+/);
  const results = commands.filter(command => words.every(word => command.label.toLowerCase().includes(word)));
  const selected = Math.min(active, results.length - 1);

  useEffect(() => { dialog.current?.showModal(); }, []);
  useEffect(() => {
    dialog.current?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' });
  }, [selected, query]);

  function choose(id: string) {
    dialog.current?.close();
    onClose();
    onRun(id);
  }

  return <dialog className="workspace-dialog quick-open" ref={dialog} aria-label={labels.palette}
    onCancel={event => { event.preventDefault(); onClose(); }}>
    <input autoFocus aria-label={labels.searchCommands} placeholder={labels.searchCommands} value={query}
      onChange={event => { setQuery(event.target.value); setActive(0); }}
      onKeyDown={event => {
        if (event.nativeEvent.isComposing || !results.length) return;
        if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
          event.preventDefault();
          const offset = event.key === 'ArrowDown' ? 1 : -1;
          setActive((selected + offset + results.length) % results.length);
        } else if (event.key === 'Enter') {
          event.preventDefault();
          choose(results[selected].id);
        }
      }} />
    {results.length ? <ul>{results.map((command, index) => <li key={command.id}>
      <button aria-current={selected === index ? 'true' : undefined} onClick={() => choose(command.id)}>
        <strong>{command.label}</strong>
        {command.shortcut && <kbd>{command.shortcut}</kbd>}
      </button>
    </li>)}</ul> : <p role="status">{labels.noCommands}</p>}
  </dialog>;
}

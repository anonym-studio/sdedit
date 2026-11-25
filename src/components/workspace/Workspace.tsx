import { useEffect, useImperativeHandle, useRef, useState, type Ref } from 'react';
import {
  DockviewReact, themeAbyss, type DockviewApi, type DockviewReadyEvent,
  type IDockviewPanelProps,
} from 'dockview-react';
import 'dockview-react/dist/styles/dockview.css';
import { TerminalTab } from './TerminalTab';
import { errorMessage, invoke } from '../../services/tauriBridge';

type File = { name: string; path: string };
type Preview = { text: string } | { error: string };
type Direction = 'left' | 'right' | 'above' | 'below';

export type WorkspaceHandle = { openFile(file: File): void };

function EditorPreview({ params }: IDockviewPanelProps<{ path?: string }>) {
  const path = params.path;
  const [preview, setPreview] = useState<Preview>();
  useEffect(() => {
    if (!path) return;
    let cancelled = false;
    invoke<string>('preview_file', { path }).then(
      text => { if (!cancelled) setPreview({ text }); },
      error => { if (!cancelled) setPreview({ error: errorMessage(error) }); },
    );
    return () => { cancelled = true; };
  }, [path]);

  if (!path) return <p className="notice">Select a file in Explorer.</p>;
  if (!preview) return <p className="notice" role="status">Loading…</p>;
  if ('error' in preview) return <p className="notice" role="alert">{preview.error}</p>;
  return <pre className="file-preview" tabIndex={0}>{preview.text}</pre>;
}

const components = {
  editor: EditorPreview,
  terminal: TerminalTab,
  settings: () => <p className="notice">Workspace settings are coming in a later step.</p>,
};

const titles = { editor: 'Editor', terminal: 'Terminal', settings: 'Settings' };

const splitKeys: Partial<Record<string, Direction>> = {
  ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'above', ArrowDown: 'below',
};

export function Workspace({ ref, root, toggleSidebar }: {
  ref: Ref<WorkspaceHandle>;
  root?: string;
  toggleSidebar?: () => void;
}) {
  const [api, setApi] = useState<DockviewApi>();
  const [hasPanel, setHasPanel] = useState(false);
  const [maximized, setMaximized] = useState(false);
  const nextId = useRef(0);

  function onReady(event: DockviewReadyEvent) {
    setApi(event.api);
  }

  useEffect(() => {
    if (!api) return;
    const active = api.onDidActivePanelChange(panel => setHasPanel(Boolean(panel)));
    const zoom = api.onDidMaximizedGroupChange(() => setMaximized(api.hasMaximizedGroup()));
    return () => {
      active.dispose();
      zoom.dispose();
    };
  }, [api]);

  function addTab(kind: keyof typeof components) {
    const terminal = kind === 'terminal';
    api?.addPanel({
      id: String(++nextId.current), component: kind, title: titles[kind],
      params: terminal ? { cwd: root } : undefined,
      renderer: terminal ? 'always' : undefined,
    });
    if (terminal) api?.focus();
  }

  useImperativeHandle(ref, () => ({
    openFile(file) {
      if (!api) return;
      const active = api.activePanel;
      const existing = api.panels.find(panel => panel.group === api.activeGroup && panel.params?.path === file.path);
      if (existing) {
        existing.api.setActive();
        return;
      }
      api.addPanel({
        id: String(++nextId.current), component: 'editor', title: file.name, params: { path: file.path },
        position: active ? { referencePanel: active.id, direction: 'within' } : undefined,
      });
    },
  }), [api]);

  function split(direction: Direction) {
    const panel = api?.activePanel;
    if (!api || !panel) return;
    if (api.hasMaximizedGroup()) api.exitMaximizedGroup();
    api.addPanel({
      id: String(++nextId.current), component: panel.view.contentComponent,
      title: panel.view.contentComponent === 'terminal' ? titles.terminal : panel.title, params: panel.params,
      renderer: panel.view.contentComponent === 'terminal' ? 'always' : undefined,
      position: { referencePanel: panel.id, direction },
    });
    api.focus();
  }

  function toggleMaximize() {
    if (!api?.activePanel) return;
    if (api.hasMaximizedGroup()) api.exitMaximizedGroup();
    else api.maximizeGroup(api.activePanel);
  }

  useEffect(() => {
    function keydown(event: KeyboardEvent) {
      if (event.defaultPrevented || event.isComposing) return;
      const mac = /Mac/.test(navigator.platform);
      const command = mac ? event.metaKey : event.ctrlKey;
      const direction = splitKeys[event.key];
      if (!command && event.altKey && event.shiftKey && direction && api?.activePanel) {
        event.preventDefault();
        event.stopPropagation();
        split(direction);
      } else if (!command && event.altKey && !event.shiftKey && api?.activePanel &&
        (event.key === 'PageUp' || event.key === 'PageDown')) {
        event.preventDefault();
        event.stopPropagation();
        if (api.hasMaximizedGroup()) api.exitMaximizedGroup();
        if (event.key === 'PageUp') api.activatePrevious();
        else api.activateNext();
      } else if (command && !event.altKey && event.shiftKey && event.code === 'KeyZ' && api?.activePanel) {
        event.preventDefault();
        event.stopPropagation();
        toggleMaximize();
      } else if (command && !event.altKey && !event.shiftKey && event.code === 'KeyB' && toggleSidebar &&
        (mac || !(event.target instanceof Element && event.target.closest('.terminal-host')))) {
        event.preventDefault();
        event.stopPropagation();
        toggleSidebar();
      }
    }
    window.addEventListener('keydown', keydown, true);
    return () => window.removeEventListener('keydown', keydown, true);
  });

  return (
    <main>
      <div className="workspace-actions" role="group" aria-label="Workspace actions">
        {root && <button disabled={!api} onClick={() => addTab('terminal')}>New Terminal</button>}
        {root && <button disabled={!api} onClick={() => addTab('editor')}>New Editor</button>}
        <button disabled={!api} onClick={() => addTab('settings')}>Settings</button>
        <select aria-label="Split pane" disabled={!hasPanel} value="" onChange={event => split(event.target.value as Direction)}>
          <option value="" disabled>Split Pane</option>
          <option value="left">Left</option>
          <option value="right">Right</option>
          <option value="above">Up</option>
          <option value="below">Down</option>
        </select>
        <button disabled={!hasPanel} onClick={toggleMaximize}>{maximized ? 'Restore Pane' : 'Maximize Pane'}</button>
      </div>
      <div className="dock-area">
        <DockviewReact components={components} onReady={onReady} theme={themeAbyss} dndStrategy="pointer" />
        {!hasPanel && (
          <section className="empty">
            <h1>{root ? 'No file open' : 'Open a workspace'}</h1>
            <p>{root ? 'Select a file in Explorer.' : 'Choose a folder to browse its files.'}</p>
            {!window.__TAURI__ && <p>Run the desktop app to open local files.</p>}
          </section>
        )}
      </div>
    </main>
  );
}

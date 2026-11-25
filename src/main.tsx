import { useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Workspace, type WorkspaceHandle } from './components/workspace/Workspace';
import { SidebarResize } from './components/workspace/SidebarResize';
import { errorMessage, invoke } from './services/tauriBridge';
import { quotePaths, workspacePathsType } from './services/terminalPaste';
import './style.css';

type FileNode = { name: string; path: string; isDirectory: boolean };
type DirectoryState = { nodes: FileNode[] } | { error: string } | 'loading';

function FileTree({ path, directories, expanded, toggle, open, selected, select }: {
  path: string;
  directories: Record<string, DirectoryState>;
  expanded: Set<string>;
  toggle: (path: string) => void;
  open: (file: FileNode) => void;
  selected: Set<string>;
  select: (path: string, additive: boolean) => void;
}) {
  const directory = directories[path];
  if (!directory || directory === 'loading') return <p role="status">Loading…</p>;
  if ('error' in directory) return <p role="alert">{directory.error}</p>;
  if (!directory.nodes.length) return <p>Empty folder</p>;

  return (
    <ul>
      {directory.nodes.map(file => (
        <li key={file.path}>
          <button
            title={file.path}
            aria-expanded={file.isDirectory ? expanded.has(file.path) : undefined}
            data-selected={selected.has(file.path)}
            draggable
            onDragStart={event => {
              const paths = selected.has(file.path) ? [...selected] : [file.path];
              event.dataTransfer.effectAllowed = 'copy';
              event.dataTransfer.setData(workspacePathsType, JSON.stringify(paths));
              event.dataTransfer.setData('text/plain', quotePaths(paths));
            }}
            onClick={event => {
              const additive = event.ctrlKey || event.metaKey || event.shiftKey;
              select(file.path, additive);
              if (!additive) {
                if (file.isDirectory) toggle(file.path);
                else open(file);
              }
            }}
          >
            <span aria-hidden="true">{file.isDirectory ? (expanded.has(file.path) ? '▾' : '▸') : '·'}</span>
            {file.name}
          </button>
          {file.isDirectory && expanded.has(file.path) && (
            <FileTree {...{ path: file.path, directories, expanded, toggle, open, selected, select }} />
          )}
        </li>
      ))}
    </ul>
  );
}

function App() {
  const [root, setRoot] = useState<string>();
  const [error, setError] = useState<string>();
  const [choosing, setChoosing] = useState(false);
  const [sidebar, setSidebar] = useState(true);
  const [directories, setDirectories] = useState<Record<string, DirectoryState>>({});
  const [expanded, setExpanded] = useState(new Set<string>());
  const [selected, setSelected] = useState(new Set<string>());
  const [sidebarWidth, setSidebarWidth] = useState(240);
  const [workspaceVersion, setWorkspaceVersion] = useState(0);
  const workspace = useRef<WorkspaceHandle>(null);
  const generation = useRef(0);

  async function readDirectory(path: string) {
    const requestGeneration = generation.current;
    setDirectories(previous => ({ ...previous, [path]: 'loading' }));
    let result: DirectoryState;
    try {
      result = { nodes: await invoke<FileNode[]>('fs_read_dir', { path, showHidden: false }) };
    } catch (error) {
      result = { error: errorMessage(error) };
    }
    if (requestGeneration === generation.current) {
      setDirectories(previous => ({ ...previous, [path]: result }));
    }
  }

  async function chooseFolder() {
    setChoosing(true);
    setError(undefined);
    try {
      const path = await invoke<string | null>('open_workspace');
      if (path === null) return;
      generation.current += 1;
      setRoot(path);
      setSidebar(true);
      setDirectories({});
      setExpanded(new Set());
      setSelected(new Set());
      setWorkspaceVersion(version => version + 1);
      void readDirectory(path);
    } catch (error) {
      setError(errorMessage(error));
    } finally {
      setChoosing(false);
    }
  }

  function toggleDirectory(path: string) {
    const next = new Set(expanded);
    if (next.has(path)) {
      next.delete(path);
    } else {
      next.add(path);
      if (!directories[path] || (directories[path] !== 'loading' && 'error' in directories[path])) {
        void readDirectory(path);
      }
    }
    setExpanded(next);
  }

  const rootName = root?.split(/[/\\]/).filter(Boolean).at(-1) ?? root;
  return (
    <>
      <header>
        <strong>sdedit</strong>
        {root && <button aria-pressed={sidebar} onClick={() => setSidebar(value => !value)}>Explorer</button>}
        <button onClick={chooseFolder} disabled={choosing || !window.__TAURI__}>Open Folder…</button>
      </header>
      {error && <p className="notice" role="alert">{error}</p>}
      <div className="workspace">
        {root && sidebar && (
          <aside id="explorer" aria-label="Explorer" style={{ width: sidebarWidth }}
            onCopy={event => {
              if (!selected.size || window.getSelection()?.toString()) return;
              event.clipboardData.setData('text/plain', quotePaths([...selected]));
              event.preventDefault();
            }}>
            <h2 title={root}>{rootName}</h2>
            <FileTree path={root} directories={directories} expanded={expanded}
              toggle={toggleDirectory} open={file => workspace.current?.openFile(file)}
              selected={selected} select={(path, additive) => setSelected(previous => {
                if (!additive) return new Set([path]);
                const next = new Set(previous);
                if (!next.delete(path)) next.add(path);
                return next;
              })} />
          </aside>
        )}
        {root && sidebar && <SidebarResize width={sidebarWidth} onResize={setSidebarWidth} />}
        <Workspace key={workspaceVersion} ref={workspace} root={root}
          toggleSidebar={root ? () => setSidebar(value => !value) : undefined} />
      </div>
    </>
  );
}

createRoot(document.getElementById('root')!).render(<App />);

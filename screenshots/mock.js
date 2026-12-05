// This file is injected by Playwright before the app loads. It is never imported by src/.
(() => {
  const root = '/sample-project';
  const japanese = JSON.parse(localStorage.getItem('sdedit.settings') ?? '{}').language === 'ja';
  const readme = japanese
    ? '# 見本のプロジェクト\n\nsdedit の画面例に使う小さなワークスペースです。\n\n- 端末の横でファイルを開く\n- 1つのウィンドウで変更を確認する\n- 複数の端末を並べて表示する\n\n## コマンド\n\n| コマンド | 内容 |\n| --- | --- |\n| `npm test` | テストを実行する |\n| `npm run build` | 配布用にビルドする |\n\n```ts\nexport const limit = 10\n```\n'
    : '# Sample project\n\nA small workspace for the sdedit screenshots.\n\n- Open files beside a terminal\n- Review changes in one window\n- Keep several terminal sessions visible\n\n## Commands\n\n| Command | Description |\n| --- | --- |\n| `npm test` | Run the tests |\n| `npm run build` | Build for distribution |\n\n```ts\nexport const limit = 10\n```\n';
  // Screens that show Git use ?git. The others keep the folder untrusted.
  const git = new URLSearchParams(window.location.search).has('git');
  const gitFiles = [['src/counter.ts', ' ', 'M'], ['src/example.json', ' ', 'M'], ['src/notes.ts', '?', '?'], ['README.md', 'M', ' ']]
    .map(([relativePath, index, worktree]) => ({ path: `${root}/${relativePath}`, relativePath, index, worktree }));
  const diff = ['diff --git a/src/counter.ts b/src/counter.ts', '--- a/src/counter.ts', '+++ b/src/counter.ts', '@@ -4,8 +4,8 @@',
    ' export function countWords(note: Note): number {', '-  return note.body.split(\' \').length', '+  return note.body.split(/\\s+/).filter(Boolean).length', ' }', ' ',
    ' export function summary(notes: Note[]): string {', '-  let total = 0', '-  for (const note of notes) total += countWords(note)', '+  const total = notes.reduce((sum, note) => sum + countWords(note), 0)', '   return `${notes.length} notes, ${total} words`', ' }', ''].join('\n');
  const counter = `${japanese ? '// メモの単語数を数える見本' : '// Sample: count the words in a note'}
export type Note = { title: string; body: string }

export function countWords(note: Note): number {
  return note.body.split(/\\s+/).filter(Boolean).length
}

export function summary(notes: Note[]): string {
  const total = notes.reduce((sum, note) => sum + countWords(note), 0)
  return \`\${notes.length} notes, \${total} words\`
}

export const limit: number = 'ten'
`.replaceAll('\\`', '`').replaceAll('\\${', '${');
  const files = {
    [`${root}/src/counter.ts`]: counter,
    [`${root}/README.md`]: readme,
    [`${root}/src/example.json`]: '{\n  "name": "sample-project",\n  "tasks": ["build", "test"],\n  "ready": true\n}\n',
  };
  const callbacks = new Map();
  const listeners = new Map();
  const calls = [];
  const unknown = [];
  let nextId = 1;
  let terminals = 0;
  // Invented output, one block per terminal in the order they are created.
  const outputs = [
    'sample-project % npm test\r\n\u001b[32m✓\u001b[0m counter counts words\r\n\u001b[32m✓\u001b[0m summary adds the notes\r\n12 tests passed\r\nsample-project % ',
    'sample-project % git status --short\r\n \u001b[31mM\u001b[0m src/counter.ts\r\n\u001b[33m??\u001b[0m src/notes.ts\r\nsample-project % ',
    'sample-project % npm run build\r\nvite building for production...\r\n\u001b[32m✓\u001b[0m built in 1.2s\r\nsample-project % ',
  ];
  let initialOpen = !new URLSearchParams(window.location.search).has('welcome');
  const runCallback = (id, value) => callbacks.get(id)?.(value);
  const emit = (event, payload) => {
    for (const id of listeners.get(event) ?? []) runCallback(id, { event, id, payload });
  };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
    transformCallback(callback, once = false) {
      const id = nextId++;
      callbacks.set(id, value => { if (once) callbacks.delete(id); callback?.(value); });
      return id;
    },
    unregisterCallback(id) { callbacks.delete(id); },
    runCallback,
    async invoke(command, args = {}) {
      calls.push(command);
      if (command === 'plugin:event|listen') {
        const ids = listeners.get(args.event) ?? [];
        ids.push(args.handler);
        listeners.set(args.event, ids);
        return args.handler;
      }
      if (command === 'plugin:event|unlisten') {
        const ids = listeners.get(args.event) ?? [];
        listeners.set(args.event, ids.filter(id => id !== args.eventId));
        return null;
      }
      if (command === 'plugin:event|emit') { emit(args.event, args.payload); return null; }
      switch (command) {
        case 'take_open_requests':
          if (!initialOpen) return [];
          initialOpen = false;
          return [{ folder: root, files: [`${root}/README.md`, `${root}/src/counter.ts`].map(path => ({ path, line: null, column: null })), missing: [] }];
        case 'open_workspace_path': return root;
        case 'fs_read_dir':
          if (args.path === root) return [
            { name: 'README.md', path: `${root}/README.md`, isDirectory: false },
            { name: 'src', path: `${root}/src`, isDirectory: true },
          ];
          if (args.path === `${root}/src`) return ['counter.ts', 'example.json'].map(name => ({ name, path: `${root}/src/${name}`, isDirectory: false }));
          return [];
        case 'fs_read_file':
          if (!(args.path in files)) throw new Error(`Unknown sample file: ${args.path}`);
          return { content: files[args.path], revision: 'sample-revision', readOnly: false, truncated: false, totalBytes: files[args.path].length };
        case 'git_is_enabled': return git;
        case 'git_diff': return diff;
        case 'git_head_content': return null;
        case 'git_list_trusted': return [];
        case 'pty_create': {
          const channel = args.events?.id;
          if (channel) setTimeout(() => {
            const bytes = new TextEncoder().encode(outputs[terminals++ % outputs.length]);
            runCallback(channel, { index: 0, message: Array.from(bytes) });
          }, 250);
          return root;
        }
        case 'pty_foreground': return { shell: true, group: 1 };
        case 'pty_metadata': return { cwd: root, process: 'zsh', gitBranch: 'main', gitWorktree: null, ports: [] };
        case 'fs_find_files': return [];
        case 'language_project': return { files: [{ path: 'src/counter.ts', content: counter }], truncated: false };
        case 'git_status': return { branch: 'main', files: git ? gitFiles : [] };
        case 'get_app_info': return { version: '0.1.4', debug: false, os: 'macos', arch: 'aarch64', logPath: '/sample-project/sdedit.log' };
        case 'set_display_language': case 'set_terminal_control_enabled': case 'set_recent_folders':
        case 'set_menu_state': case 'set_terminal_title': case 'set_terminal_status':
        case 'pty_resize': case 'pty_ack_output': case 'pty_write': case 'pty_kill':
        case 'exit_workspace': case 'allow_external_file': case 'release_external_file':
          return null;
        default:
          unknown.push(command);
          throw new Error(`Screenshot mock has no response for ${command}`);
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI__ = { core: { invoke: (command, args) => window.__TAURI_INTERNALS__.invoke(command, args) } };
  window.__screenshotMock = { emit, calls, unknown };
})();

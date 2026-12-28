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
  const commits = [['Limit the number of notes', '9f2c41d'], ['Count words separated by any space', '51be07a'], ['Add the counter', '0c83e5b']]
    .map(([subject, shortHash], index) => ({ hash: shortHash.padEnd(40, '0'), shortHash, subject, author: 'Sample Author', date: `2025-11-${30 - index}T10:00:00+09:00`, relativePath: null }));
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
  // Invented values. Screens that show agent usage use ?usage.
  const showUsage = new URLSearchParams(window.location.search).has('usage');
  const inHours = hours => Math.floor(Date.now() / 1000 + hours * 3600);
  const usageWindow = (minutes, usedPercent, resetsAt) => ({ minutes, label: null, usedPercent, resetsAt });
  const usage = ['claude', 'codex', 'antigravity'].map(agent => ({ agent, state: 'off', observedAt: null, groups: [], error: null }));
  if (showUsage) {
    Object.assign(usage[0], { state: 'ok', observedAt: inHours(-0.05), groups: [{ name: null, windows: [usageWindow(300, 72, inHours(1.6)), usageWindow(10080, 31, inHours(80))] }] });
    Object.assign(usage[1], { state: 'ok', observedAt: inHours(-3), groups: [{ name: null, windows: [usageWindow(300, 44, inHours(-1)), usageWindow(10080, 12, inHours(50))] }] });
    Object.assign(usage[2], { state: 'ok', observedAt: inHours(-0.1), groups: [
      { name: 'Model group A', windows: [usageWindow(300, 93.4, inHours(0.4)), usageWindow(10080, 40, inHours(100))] },
      { name: 'Model group B', windows: [usageWindow(300, 0, null), usageWindow(10080, 5, inHours(100))] }] });
  }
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
        case 'pty_metadata': return { cwd: root, process: showUsage ? 'claude' : 'zsh', gitBranch: 'main', gitWorktree: null, ports: [] };
        case 'fs_find_files': return [];
        case 'language_project': return { files: [{ path: 'src/counter.ts', content: counter }], truncated: false };
        case 'git_status': return { branch: 'main', commit: null, operation: null, files: git ? gitFiles : [] };
        case 'git_branches': return { current: 'main', commit: commits[0].shortHash, names: ['main', 'feature/summary', 'fix/empty-note'], upstream: 'origin/main', track: 'ahead 1' };
        case 'git_log': return { commits, hasMore: false };
        case 'git_commit_details': return { commit: commits.find(commit => commit.hash === args.hash), message: commits.find(commit => commit.hash === args.hash).subject,
          files: [{ status: 'M', relativePath: 'src/counter.ts', oldPath: null }, { status: 'A', relativePath: 'README.md', oldPath: null }], truncated: false };
        case 'git_commit_patch': return diff;
        case 'git_blame': return {
          commits: [...commits.map(({ hash, shortHash, author, subject }, index) => ({ hash, shortHash, author, time: 1_764_500_000 - index * 86_400, summary: subject, uncommitted: false })),
            { hash: '0'.repeat(40), shortHash: '00000000', author: 'Not Committed Yet', time: 1_764_600_000, summary: '', uncommitted: true }],
          lines: [2, 2, 2, 1, 3, 1, 1, 2, 3, 2, 2, 2, 0],
        };
        case 'lsp_statuses': case 'lsp_list_trusted': return [];
        case 'lsp_configure': return null;
        case 'usage_configure': case 'usage_refresh': return null;
        case 'usage_snapshot': return usage;
        case 'get_app_info': return { version: '0.1.4', debug: false, os: 'macos', arch: 'aarch64', logPath: '/sample-project/sdedit.log' };
        case 'set_restore_windows': case 'set_display_language': case 'set_terminal_control_enabled': case 'set_recent_folders':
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

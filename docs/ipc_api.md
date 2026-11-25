# データモデル・IPC・プラグインAPI仕様書

## 1. コアデータモデル（TypeScript インターフェイス）

### 1.1 タブ・ペイン・エージェント状態

```typescript
export type TabKind =
  | 'terminal'
  | 'editor'
  | 'diff'
  | 'problems'
  | 'output'
  | 'search'
  | 'settings'
  | 'plugin'; // 将来のプラグイン独自タブ用

export type AgentActivityState =
  | 'idle'            // プロンプト待機中
  | 'running'         // コマンド／エージェント処理実行中
  | 'needs_attention' // ユーザー承認・入力待ち（要確認ハイライト対象）
  | 'completed'       // タスク完了通知あり（未読状態）
  | 'error';          // 異常終了・エラー検知

export interface TerminalMetadata {
  sessionId: string;
  shell: string;
  cwd: string;
  activeProcess?: string;      // 例: "claude", "codex", "vite"
  gitBranch?: string;
  listeningPorts?: number[];    // 例: [3000, 5173]
  agentState: AgentActivityState;
  attentionMessage?: string;   // 例: "Permission requested: bash command"
  unreadAttention: boolean;
}

export interface EditorMetadata {
  filePath: string;
  language: string;
  isDirty: boolean;
  isTransient: boolean;        // シングルクリックで開いた仮タブか
  viewMode: 'source' | 'markdown_preview'; // Markdown以外はsourceのみ
  diskStatus: 'current' | 'conflict' | 'missing';
  cursorPosition?: { line: number; column: number };
}

export interface TabItem {
  id: string;
  kind: TabKind;
  title: string;
  isPinned: boolean;
  terminal?: TerminalMetadata;
  editor?: EditorMetadata;
  diff?: { basePath: string; targetPath: string; staged?: boolean };
  pluginViewId?: string;
}
```

`isTransient` はタブの仮開き状態を、`isPinned` はピン留め状態を表す。ピン留め時は仮開きを解除する。表示切り替えは両方の値を維持する。`viewMode` はタブが開いている間の表示状態で、復元時は `source` から始める。

### 1.2 ワークスペース永続化スキーマ（Phase 2）

レイアウトはプロジェクトルートをキーとしてアプリのユーザーデータ領域に保存する。復元時は `initialCwd` で新規シェルを起動する。

```typescript
export interface PersistedWorkspaceState {
  version: 1;
  rootPath: string;
  sidebarVisible: boolean;
  sidebarWidth: number;
  dockviewLayout: unknown; // DockviewのシリアライズJSON構造
  tabs: Array<{
    id: string;
    kind: TabKind;
    title: string;
    isPinned: boolean;
    filePath?: string;     // editor用
    initialCwd?: string;   // terminal復元用
  }>;
}
```

---

## 2. Tauri IPC コマンド＆イベント仕様

### 2.1 Frontend -> Rust (`invoke`)

| コマンド名 | 引数 | 戻り値 | 説明 |
| :--- | :--- | :--- | :--- |
| `pty_create` | `{ cwd, sessionId, cols, rows, events }` | `void` | ワークスペース内のディレクトリで新規PTYを起動。呼び出し側で一意のセッションIDと出力用のTauri Channelを用意する |
| `pty_write` | `{ sessionId, data }` | `void` | PTY標準入力へキー入力・文字列を送信 |
| `pty_resize` | `{ sessionId, cols, rows }` | `void` | PTYウィンドウサイズ変更（OSごとのPTY実装で反映） |
| `pty_metadata` | `{ sessionId }` | `{ cwd: string \| null, process: string \| null }` | シェルのCWDとフォアグラウンドプロセス名を取得（macOS・Linux） |
| `pty_kill` | `{ sessionId }` | `void` | PTYセッションの終了 |
| `fs_read_dir` | `{ path, showHidden }` | `FileNode[]` | ディレクトリ配下のファイル一覧取得 |
| `fs_read_file` | `{ path }` | `{ content, revision }` | テキストファイル内容の取得 |
| `fs_write_file` | `{ path, content, expectedRevision }` | `{ revision }` | 基準リビジョンが一致する場合に保存。未作成のパスを明示的に作成するときは `expectedRevision: null` を指定 |
| `fs_create_dir` | `{ path }` | `void` | ディレクトリを新規作成 |
| `fs_rename` | `{ from, to }` | `void` | ファイルまたはディレクトリを移動。既存の移動先は保持 |
| `fs_remove` | `{ path }` | `void` | 確認済みのファイルまたはディレクトリを削除 |
| `search_text` | `{ rootPath, query, isRegex, caseSensitive }` | `SearchMatch[]` | プロジェクト横断全文検索 |
| `git_status` | `{ rootPath }` | `{ branch: string \| null, files: GitFileStatus[] }` | 変更ファイル一覧・ブランチ情報取得 |
| `git_diff` | `{ rootPath, filePath, staged }` | `string` | Unified Diffテキスト取得 |

`revision` はファイル内容に基づく不透明な文字列とする。リビジョン不一致は `conflict`、対象が欠落した読み込みは `not_found` として返す。アプリ内の同一パスへの書き込みは直列化する。保存は同じディレクトリの一時ファイルからの置き換えで行い、書き込み途中の内容を公開しない。置き換え直前にリビジョンを再照合する。この照合と置き換えの間の外部書き込みには競合検出の限界がある。ファイル系IPCはワークスペースルート内を対象とし、Rust側でシンボリックリンクを含む実際の解決先を検証する。

### 2.2 Rust -> Frontend (`listen` Events)

| イベント名 | ペイロード | 説明 |
| :--- | :--- | :--- |
| `pty:meta:{sessionId}` | `Partial<TerminalMetadata>` | CWD・プロセス名・ポート・Attention状態変化 |
| `fs:changed` | `{ paths: string[], kind: 'create'\|'modify'\|'remove' }` | ワークスペース内のファイル変更通知 |
| `control:action` | `ControlActionPayload` | 外部CLIソケット経由で受信したUI操作指示 |

### 2.3 PTY 出力チャネル

`pty_create` の `events` に `Channel<PtyEvent>` を渡す。呼び出し前に受信ハンドラーを登録する。出力はバイト列として送り、チャンクをまたぐUTF-8文字は受信側でデコードする。

```ts
type PtyEvent =
  | { type: 'output'; data: number[] }
  | { type: 'exit'; exitCode: number | null };
```

`exit` は最終出力の後に送る。セッションIDが無効または終了済みの場合、書き込み、リサイズ、メタデータ取得は `{ code: 'session_ended' }` を返す。終了済みセッションの再終了は成功扱いとする。

IPCの失敗は `{ code, params? }` で返し、UIがコードに対応する翻訳を表示する。ファイル読み込みでは `unsupported_encoding` と `unsupported_file_type` を区別する。開いていたファイルの削除は `missing`、未保存変更のあるファイルのディスク上での更新は `conflict` として扱う。

### 2.3 外部CLI制御アクション（Phase 2、`ControlActionPayload`）

```typescript
export type ControlActionPayload =
  | {
      type: 'split_terminal';
      targetPaneId?: string;
      direction: 'left' | 'right' | 'top' | 'bottom';
      cwd?: string;
      command?: string;
      title?: string;
    }
  | {
      type: 'send_text';
      targetSessionId: string;
      text: string;
      execute?: boolean; // trueの場合末尾に改行を付与
    }
  | {
      type: 'open_file';
      filePath: string;
      line?: number;
      column?: number;
      targetPaneId?: string;
    }
  | {
      type: 'notify_agent_state';
      sessionId: string;
      state: AgentActivityState;
      message?: string;
    };
```

---

## 3. 将来拡張用プラグインシステム・インターフェイス設計

初期段階（Phase 1-2）ではコア機能自体もこのインターフェイスの一部を利用して実装し、Phase 3 の外部モジュール読み込みに備えて境界を定義する。

```typescript
export type PluginPermission =
  | 'workspace:read'
  | 'workspace:write'
  | 'terminal:spawn'
  | 'terminal:write'
  | 'ui:register_tab'
  | 'ui:register_command';

export interface PluginManifest {
  id: string;
  name: string;
  version: string;
  permissions: PluginPermission[];
}

export interface WorkspacePlugin {
  manifest: PluginManifest;
  activate(ctx: PluginContext): void | Promise<void>;
  deactivate?(): void | Promise<void>;
}

export interface PluginContext {
  // 1. イベント購読フック
  events: {
    onAgentStateChange: (
      cb: (e: { sessionId: string; state: AgentActivityState; message?: string }) => void
    ) => Disposable;
    onFileSaved: (cb: (e: { filePath: string }) => void) => Disposable;
    onWorkspaceOpen: (cb: (e: { rootPath: string }) => void) => Disposable;
  };

  // 2. UI拡張ポイント（Contribution Points）
  ui: {
    registerTabRenderer: (
      viewId: string,
      renderer: (props: { tabId: string; params?: Record<string, unknown> }) => unknown
    ) => Disposable;
    registerCommand: (
      commandId: string,
      title: string,
      handler: () => void | Promise<void>
    ) => Disposable;
  };

  // 3. 権限スコープ付きホストAPI
  api: {
    openTab: (tab: Omit<TabItem, 'id'>) => Promise<string>;
    splitTerminal: (opts: { direction: 'right' | 'bottom'; command?: string; title?: string }) => Promise<string>;
    sendToTerminal: (sessionId: string, text: string) => Promise<void>;
    appendOutput: (channel: string, line: string) => void;
    reportProblems: (source: string, items: ProblemItem[]) => void;
  };
}

export interface Disposable {
  dispose(): void;
}

export interface ProblemItem {
  filePath: string;
  line: number;
  column: number;
  severity: 'error' | 'warning' | 'info';
  message: string;
  code?: string;
}
```

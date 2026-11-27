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

レイアウトはプロジェクトルートをキーとして、アプリの WebView のローカルストレージに保存する。復元時は `initialCwd` で新規シェルを起動し、作業ディレクトリが使えないときはワークスペースのルートを使用する。保存対象はペイン配置、タブの種類と開いているファイルのパス、ターミナルの開始ディレクトリ、Explorer の幅と表示状態。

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
| `pty_create` | `{ cwd, sessionId, cols, rows, events, fallbackToRoot?, launch?, shell? }` | `string` | ワークスペース内のディレクトリで新規 PTY を起動し、実際の開始ディレクトリを返す。復元時は `fallbackToRoot: true` を指定できる。`launch: { program, args }` を指定すると実行ファイルに引数を直接渡す。`launch` 未指定時に `shell` を指定すると設定シェルとして起動し（Unix ではログインシェル、Windows の PowerShell 系では CWD 通知付き）、両方未指定ならシステムの既定シェルを起動する。呼び出し側で一意のセッションIDと出力用のTauri Channelを用意する |
| `pty_write` | `{ sessionId, data }` | `void` | PTY標準入力へキー入力・文字列を送信 |
| `pty_resize` | `{ sessionId, cols, rows }` | `void` | PTYウィンドウサイズ変更（OSごとのPTY実装で反映） |
| `pty_metadata` | `{ sessionId, includeDetails?, reportedCwd? }` | `{ cwd, process, gitBranch, gitWorktree, ports }` | macOS・Linux のシェル CWD とフォアグラウンドプロセス。詳細指定時は Git ブランチ・Worktree と、端末配下の待ち受け TCP ポートも取得する。Windows では起動したプロセスの実行ファイル名と、詳細指定時にそのプロセス配下の待ち受け TCP ポートを取得する。Windows の `reportedCwd` は OSC 9;9 または OSC 7 の通知に基づき、実在するワークスペース内のディレクトリに解決できた場合に CWD と詳細の Git 情報に使用する。取得できない値は `null` |
| `pty_kill` | `{ sessionId }` | `void` | PTYセッションの終了 |
| `pty_ack_output` | `{ sessionId, bytes }` | `void` | xterm.js の書き込み完了後に処理済みバイト数を通知する |
| `open_workspace` | `{}` | `string \| null` | フォルダー選択ダイアログを開く。切り替え確定時に旧ルートの PTY を終了し、監視対象を更新する。取り消し時は `null` |
| `open_workspace_path` | `{ path }` | `string \| null` | 指定パスの既存ディレクトリをワークスペースとして開く（最近のフォルダー一覧等から使用）。切り替え時に旧ルートの PTY を終了し、監視対象を更新する |
| `exit_workspace` | `{}` | `void` | フロントエンドで未保存バッファを確認した後、実行中のターミナルを確認して終了 |
| `confirm_terminal_paste` | `{ preview }` | `boolean` | 改行を含む入力のプレビューを表示し、承認時に true を返す |
| `confirm_terminal_close` | `{ sessionId }` | `boolean` | 実行中の端末を閉じる場合に確認を表示する。終了済みの端末は true を返す |
| `normalize_terminal_drop_paths` | `{ paths }` | `string[]` | Windows のドロップパスを、解決先が同じ場合に通常形式へ変換する |
| `fs_read_dir` | `{ path, showHidden }` | `FileNode[]` | ディレクトリ配下のファイル一覧取得 |
| `fs_read_file` | `{ path }` | `{ content, revision }` | テキストファイル内容の取得 |
| `fs_read_image` | `{ path }` | `{ mime, dataUrl, bytes }` | ワークスペース内の画像ファイル（PNG/JPEG/GIF/WebP/BMP/ICO/AVIF/SVG、最大 10 MiB）を Base64 Data URL として取得 |
| `fs_write_file` | `{ path, content, expectedRevision }` | `{ revision }` | 基準リビジョンが一致する場合に保存。未作成のパスを明示的に作成するときは `expectedRevision: null` を指定 |
| `fs_find_files` | `{ query }` | `{ name, path, relativePath }[]` | 名前または相対パスに一致するファイルを最大100件取得。除外設定を尊重 |
| `confirm_document_close` | `{ name }` | `save \| discard \| cancel` | 未保存の変更を閉じる前に確認 |
| `confirm_document_reload` | `{ name }` | `boolean` | 未保存内容を破棄して再読み込みする前に確認 |
| `pick_document_copy` | `{ path }` | `string \| null` | 別名保存先を選択する。書き込みは `fs_write_file` の新規作成を使用 |
| `confirm_document_replace` | `{ path, recreate }` | `boolean` | ディスク版の上書き、または削除済みファイルの再作成を確認 |
| `notify_terminal_background` | `{ kind }` | `void` | ウィンドウが非アクティブなときに端末の OS 通知を送る。種類は `notice`、`completed`、`error` |
| `resolve_terminal_file` | `{ cwd, path }` | `string` | ターミナルの絶対パスまたは CWD 相対パスを解決し、ワークスペース内の既存の通常ファイルのパスを返す |
| `open_http_url` | `{ url }` | `void` | Markdown やターミナルの HTTP(S) リンクを既定ブラウザーで開く |
| `fs_create_dir` | `{ path }` | `void` | ディレクトリを新規作成 |
| `fs_rename` | `{ from, to }` | `void` | ファイルまたはディレクトリを移動。既存の移動先は保持 |
| `fs_copy` | `{ path }` | `string` | ワークスペース内のファイルまたはディレクトリを同階層へ重複しない名前（`<name> copy` 等）で複製し、新しいパスを返す |
| `fs_reveal_in_os` | `{ path }` | `void` | ワークスペース内の実在するファイルまたはディレクトリを OS のファイルマネージャー（macOS: `open -R`、Windows: `explorer.exe /select,`、Linux: 親ディレクトリを開く）で表示する |
| `fs_remove` | `{ path, dirtyFiles? }` | `boolean` | ファイルまたはディレクトリの完全削除をネイティブダイアログで確認する。未保存タブがある場合は `dirtyFiles` を確認文へ表示する。取り消し時は false |
| `language_project` | `{}` | `{ files: { path, content }[], truncated: boolean }` | 現在のワークスペースから言語解析用のソースと設定を取得。パスはルート相対。ソースと設定は最大4,000件・合計16 MiB。ワークスペース内の `node_modules` にある型定義と設定は別枠で最大8,000件・合計32 MiB。各ファイル1 MiBまで |
| `search_text` | `{ query, isRegex, caseSensitive, wholeWord?, include?, exclude?, replacement? }` | `{ matches: SearchMatch[], truncated: boolean, replacements: WorkspaceEditFile[] }` | 現在のワークスペース内の保存済み UTF-8 ファイル（1 MiB 以下）を除外設定および任意の単語単位・対象/除外 glob パターンに従って検索。最大500件。置換プレビューの編集データは最大8 MiB |
| `git_is_enabled` | `{}` | `boolean` | アクティブなフォルダーで Git が許可されているかを返す |
| `git_enable` | `{ root }` | `boolean` | アクティブなフォルダーの Git 設定を信頼するかネイティブダイアログで確認する。許可はフォルダーを開き直すまで有効 |
| `git_status` | `{}` | `{ branch: string \| null, files: GitFileStatus[] }` | 変更ファイル一覧・ブランチ情報取得 |
| `git_diff` | `{ filePath, staged, untracked }` | `string` | 対象ファイルの Unified Diff を取得。未追跡の作業ツリー差分は `untracked: true` を指定 |
| `git_set_staged` | `{ filePath, staged }` | `void` | 変更ファイルをステージする。 `staged: false` で解除し、作業ファイルを保持する |
| `git_commit` | `{ message }` | `void` | 信頼済みワークスペースでステージ済みの変更を指定メッセージでコミットする |
| `git_discard` | `{ filePath, untracked }` | `boolean` | ネイティブダイアログで確認した上で、未ステージの変更を破棄（または未追跡ファイルを削除）する。取り消し時は `false` |
| `git_pick_comparison_file` | `{}` | `string \| null` | 現在のワークスペースから比較対象を選択する |
| `git_compare_files` | `{ before, after }` | `string` | 選んだ2ファイルの保存済み内容を Unified Diff で返す |

`GitFileStatus` は `{ path, relativePath, index, worktree }`。ステータスは Git porcelain v1 の各1文字。Git コマンドは現在のワークスペースを基準に実行する。

`SearchMatch` は `{ path, relativePath, line, column, text, replacement }`。置換モードでは `replacement` に変更前後の表示用テキストが入る。置換計画の `WorkspaceEditFile` は `{ relativePath, expected, edits: { from, to, insert }[] }`。正規表現の置換文字列では `$1` などのキャプチャー参照が使え、`from`・`to` は BOM と改行を正規化したファイル内容に対する0始まりの UTF-16 オフセット。行と列は1始まりで、列は UTF-16 コード単位。

テキストファイルの読み書きは UTF-8（最大 1 MiB）を対象とする。`content` には BOM と改行を含め、IPC では変換せずに扱う。

`revision` はファイル内容に基づく不透明な文字列とする。リビジョン不一致は `conflict`、対象が欠落した読み込みは `not_found` として返す。アプリ内の同一パスへの書き込みは直列化する。保存は同じディレクトリの一時ファイルからの置き換えで行い、書き込み途中の内容を公開しない。置き換え直前にリビジョンを再照合する。この照合と置き換えの間の外部書き込みには競合検出の限界がある。ファイル系IPCはワークスペースルート内を対象とし、Rust側でシンボリックリンクを含む実際の解決先を検証する。

### 2.2 Rust -> Frontend (`listen` Events)

| イベント名 | ペイロード | 説明 |
| :--- | :--- | :--- |
| `workspace:close-requested` | `null` | ウィンドウを閉じる操作やアプリ終了操作で未保存バッファの確認を要求 |
| `fs:changed` | `{ root: string, paths: string[], kind: 'create'\|'modify'\|'remove'\|'rescan' }` | UI はパスを約120 ms 単位で集約する。監視エラーや再走査要求では `rescan` とルートパスを送り、開いているファイルと展開済みフォルダーを再同期する |
| `git:changed` | `string` | アプリのステージ操作、または `.git` 状態ファイル（`HEAD` / `index` / `refs` 等、リンク済み Worktree を含む）の変更を検知したワークスペースのルートパス |
| `control:terminal-notify` | `{ pane, kind, message }` | 対象端末の Attention 通知を要求する |
| `control:terminal-send` | `{ pane, text }` | 対象端末へ1行の文字列をペーストする。改行や制御文字は受け付けない |
| `control:action` | `{ action: "open", root, pane, path, line, column }` または `{ action: "split", root, pane, direction, cwd, launch }` | ローカルソケットが受理したファイル表示または端末の分割要求。行・列は1始まり。ファイル表示に `pane` がある場合は呼び出し元の隣のエディタ領域を使う |

### 2.3 PTY 出力チャネル

`pty_create` の `events` に `Channel<PtyEvent>` を渡す。呼び出し前に受信ハンドラーを登録する。出力は Tauri の生バイナリ応答として同じチャネルへ送り、チャンクをまたぐUTF-8文字は受信側でデコードする。直前送信から 8 ms 以上空いた出力は即座に送り、連続出力時のみ最大約8 ms または64 KiB 単位にまとめる。

```ts
type PtyEvent =
  | ArrayBuffer
  | { type: 'exit'; exitCode: number | null };
```

各セッションの未確認出力は最大256 KiB。上限に達するとフロントエンドからの `pty_ack_output` または明示的な終了（タブを閉じる・フォルダー切り替え・アプリ終了）まで待機する。待機時間切れでプロセスを終了させない。

`exit` は最終出力の後に送る。セッションIDが無効または終了済みの場合、書き込み、リサイズ、メタデータ取得は `{ code: 'session_ended' }` を返す。終了済みセッションの再終了は成功扱いとする。

IPCの失敗は `{ code, params? }` で返し、UIがコードに対応する翻訳を表示する。ファイル読み込みでは `unsupported_encoding` と `unsupported_file_type` を区別する。開いていたファイルの削除は `missing`、未保存変更のあるファイルのディスク上での更新は `conflict` として扱う。

### 2.4 外部CLI制御アクション（Phase 2、`control:action`）

```typescript
export type ControlActionPayload =
  | {
      action: 'open';
      root: string;
      pane?: string;
      path: string;
      line?: number;
      column?: number;
    }
  | {
      action: 'split';
      root: string;
      pane?: string;
      direction: 'left' | 'right' | 'above' | 'below';
      cwd?: string;
      launch?: { program: string; args: string[] };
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

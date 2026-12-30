# データモデル・IPC・プラグイン境界仕様書

> 本書は `v0.1.x`（Tauri）の IPC です。`v0.2.0` は画面とロジックを同じプロセスで呼ぶため、IPC はありません。`wsctl` との通信の形式は `cli/src/lib.rs`、構成は [アーキテクチャ](architecture.md) を参照してください。

型の正はソースです。本書は画面と Rust の間の契約を示します。型を変更した場合は、本書も更新します。

## 1. 主なデータモデル

### 1.1 タブと端末

タブの種類は `terminal`、`terminals`、`editor`、`diff`、`problems`、`output`、`search`、`settings` です。タブの状態は Dockview のパネルのパラメーターに持ち、仮開き（`preview`）とピン留め（`pinned`）を区別します。ピン留めすると仮開きは解除されます。

```typescript
// pty_metadata の戻り値
type PtyMetadata = {
  cwd: string | null;
  process: string | null;
  gitBranch: string | null;
  gitWorktree: string | null;
  ports: number[] | null;
};

// 端末の未読の通知（src/services/terminalAttention.ts）。対象を表示すると消える
type Attention = { kind: 'notice' | 'completed' | 'error'; message: string };

// 端末の永続的な状態（src/services/terminalStatus.ts）。対象を表示しても残り、判定の根拠を保持する（AG-01）
type TerminalStatusEntry = {
  panelId: string;
  sessionId: string;
  title: string;
  state: 'idle' | 'running' | 'waiting' | 'completed' | 'error';
  reason: string;
  updatedAt: number;
};
```

### 1.2 エディタの文書

`src/services/editorDocument.ts` の `EditorDocument` が、ファイルごとの内容、未保存、保存中、改行の混在、ディスクの変更と欠落を保持します。同じファイルを開くビューは1つの文書を共有します。Markdown の表示（Source／Split／Preview）はビューの状態で、保存しません。

### 1.3 ワークスペースの保存

配置は WebView のローカルストレージに、版 2 キー `sdedit.workspace.v2:<ルートパス>` でタブグループ（`worksets`）ごとに保存します（`src/services/workspaceState.ts`）。版 2 がない場合は従来の版 1 キー `sdedit.workspace.v1:<ルートパス>` を 1 グループとして読み込み、版 1 データは残します。破損したグループがある場合はそのグループだけを初期化し、他のグループは復元します。復元時は `initialCwd` で新しいシェルを起動し、使えない場合はワークスペースのルートを使います。

```typescript
type SavedWorkset = {
  id: string;
  name: string;
  dockviewLayout: unknown; // Dockview の直列化。パネルの params は保存しない
  tabs: Array<{
    id: string;
    kind: string;
    title: string;
    isPinned: boolean;
    filePath?: string;     // editor
    isUntitled?: boolean;  // editor
    initialCwd?: string;   // terminal
    customTitle?: string;  // terminal
    terminalColor?: string;// terminal
  }>;
};

type SavedWorkspaceV2 = {
  version: 2;
  rootPath: string;
  sidebarVisible: boolean;
  sidebarWidth: number;
  activeWorksetId: string;
  worksets: SavedWorkset[];
};
```

設定は `sdedit.settings`（型は `src/services/settings.ts` の `Settings`）、最近のフォルダーは `sdedit.recentWorkspaces` に保存します。

---

## 2. Tauri IPC コマンド＆イベント仕様

### 2.1 Frontend -> Rust (`invoke`)

ワークスペース、端末、ファイルの許可、`wsctl` の受け口はウィンドウごとに持ちます。コマンドは、呼び出したウィンドウの状態だけを扱います。画面が渡すフォルダー名や ID では、別のウィンドウの状態に触れません。

| コマンド名 | 引数 | 戻り値 | 説明 |
| :--- | :--- | :--- | :--- |
| `pty_create` | `{ cwd, sessionId, cols, rows, events, fallbackToRoot?, launch?, shell? }` | `string` | ワークスペース内のディレクトリで新規 PTY を起動し、実際の開始ディレクトリを返す。復元時は `fallbackToRoot: true` を指定できる。`launch: { program, args }` を指定すると実行ファイルに引数を直接渡す。`launch` 未指定時に `shell` を指定すると設定シェルとして起動し（Unix ではログインシェル、Windows の PowerShell 系では CWD 通知付き）、両方未指定ならシステムの既定シェルを起動する。呼び出し側で一意のセッションIDと出力用のTauri Channelを用意する |
| `pty_write` | `{ sessionId, data }` | `void` | PTY標準入力へキー入力・文字列を送信 |
| `pty_resize` | `{ sessionId, cols, rows }` | `void` | PTYウィンドウサイズ変更（OSごとのPTY実装で反映） |
| `pty_metadata` | `{ sessionId, includeDetails?, reportedCwd? }` | `{ cwd, process, gitBranch, gitWorktree, ports }` | macOS・Linux のシェル CWD とフォアグラウンドプロセス。詳細指定時は Git ブランチ・Worktree と、端末配下の待ち受け TCP ポートも取得する。Windows では起動したプロセスの実行ファイル名と、詳細指定時にそのプロセス配下の待ち受け TCP ポートを取得する。Windows の `reportedCwd` は OSC 9;9 または OSC 7 の通知に基づき、実在するワークスペース内のディレクトリに解決できた場合に CWD と詳細の Git 情報に使用する。取得できない値は `null` |
| `pty_kill` | `{ sessionId }` | `void` | PTYセッションの終了（Enter 送信許可とタブ名登録も解除） |
| `pty_send_enter` | `{ sessionId }` | `void` | 受け側端末の Enter 送信許可を Rust 側で再確認した上で CR（`\r`）を書き込む（AG-05） |
| `pty_ack_output` | `{ sessionId, bytes }` | `void` | xterm.js の書き込み完了後に処理済みバイト数を通知する |
| `open_workspace` | `{}` | `string \| null` | フォルダー選択ダイアログを開く。切り替え確定時に旧ルートの PTY を終了し、監視対象を更新する。取り消し時は `null` |
| `open_workspace_path` | `{ path }` | `string \| null` | 指定パスの既存ディレクトリをワークスペースとして開く（最近のフォルダー一覧等から使用）。切り替え時に旧ルートの PTY を終了し、監視対象を更新する |
| `get_app_info` | `{}` | `{ version, debug, os, arch, logPath }` | アプリのバージョン・OS・アーキテクチャ・エラーログ保存先を返す。`debug` はデバッグビルドで `true`（リポジトリの版は公開前から次の版になるため、デバッグビルドを区別する。AB1） |
| `sdedit_command_info` | `{}` | `{ targets: { id, path, state, existingContent }[], content }` | macOS の `sdedit` 起動コマンドの候補（`user`: `~/.local/bin/sdedit`、`system`: `/usr/local/bin/sdedit`）、状態（`available` / `installed` / `outdated` / `occupied`）、書き込むシェルスクリプトを返す。`outdated` は別の場所の sdedit を参照する同形式のコマンドで、既存内容も返す（CL4） |
| `sdedit_command_install` | `{ targetId }` | `void` | macOS の固定の候補へ、画面で内容を示した起動コマンドを新規作成する。既存ファイルは上書きしない。シェルの設定は変更しない（CL4） |
| `sdedit_command_uninstall` | `{ targetId }` | `void` | 現在のアプリまたは別の場所の sdedit を参照する、アプリ生成形式の起動コマンドだけを削除する。変更されたファイルは削除しない（CL4） |
| `log_client_error` | `{ source, message }` | `string` | 画面の未捕捉例外をサニタイズしてアプリログファイルへ追記（1 MiB でローテーション）し、ログパスを返す |
| `reveal_error_log` | `{}` | `void` | アプリのエラーログファイル（未作成時はログディレクトリを作成してその場所）を OS のファイルマネージャーで表示する（MN1） |
| `set_display_language` | `{ language }` | `void` | 表示言語（`en` / `ja`）を Rust 側へ反映し、ネイティブメニューと確認ダイアログの文言を切り替える（ST-03） |
| `set_recent_folders` | `{ folders }` | `void` | 最近開いたフォルダー一覧（最大8件）を Rust 側へ反映し、ネイティブメニューの「最近開いたフォルダー」子メニューを更新する（MN1） |
| `set_menu_state` | `{ state }` | `void` | フォルダー・アクティブタブ・言語機能・トグル設定（エクスプローラー、ステータスバー、折り返し、空白、インデントガイド）の状態を Rust 側へ同期し、変化時にネイティブメニューの有効／無効とチェック表示を更新する（MN2） |
| `set_terminal_control_enabled` | `{ enabled }` | `void` | `wsctl` による端末間操作（`list` / `split` / `send`）の有効・無効を切り替える（AG-05） |
| `set_terminal_allow_enter` | `{ sessionId, allow }` | `void` | 指定端末タブへの `wsctl send --enter` 許可を切り替える（保存せず、終了・再起動で解除）（AG-05） |
| `set_terminal_title` | `{ sessionId, title, isCustom }` | `void` | タブ名と利用者が付けた名前かどうかを Rust 側へ同期する。`list` はどちらも表示し、`send --to` は利用者が付けた名前だけを対象にする（C1） |
| `pty_foreground` | `{ sessionId }` | `{ shell: boolean, group: number } \| null` | 端末の現在の前面のプロセス。`shell` は起動したシェルがプロンプト側にあること。シェルとして起動した macOS／Linux の端末以外は `null`（AG-15） |
| `set_terminal_status` | `{ sessionId, state }` | `void` | `wsctl list` / `status` / `wait` 用の端末状態（`idle` / `running` / `waiting` / `completed` / `error`）を Rust 側へ同期する（判定根拠は送らない）（A1） |
| `take_open_requests` | `{}` | `OpenRequest[]` | コマンドラインで指定され、まだ受け取っていない要求を取り出す。起動時の指定と、起動中に渡された指定の両方（RL-12、RL-17）。`OpenRequest` は `{ folder: string \| null, files: { path, line: number \| null, column: number \| null, create: boolean }[], missing: string[] }` で、パスは呼び出し側のディレクトリを基準に解決済み。`create` は親ディレクトリがあり、ファイルがまだないことを示す（CL5）。取り出したファイルは、許可の候補になる |
| `allow_external_file` | `{ path }` | `void` | コマンドラインで指定されたファイル（候補）を、開いているフォルダーの外でも読み書きできるようにする。候補にないパスは拒否する。フォルダーを切り替えると、すべて取り消す（CL3） |
| `release_external_file` | `{ path }` | `void` | フォルダー外のファイルのタブがすべて閉じた時に、許可を取り消す（CL3） |
| `exit_workspace` | `{}` | `void` | フロントエンドで未保存バッファを確認した後、このウィンドウの実行中の端末を確認して閉じる。最後のウィンドウか、アプリの終了の確認中の場合はアプリを終了する（終了の確認中は、すべてのウィンドウの承諾を待つ） |
| `cancel_window_close` | `{}` | `void` | 画面の確認で閉じるのをやめたことを知らせ、アプリの終了を取りやめる |
| `new_window` | `{}` | `void` | スタート画面のウィンドウを開く |
| `open_folder_in_new_window` | `{}` | `void` | フォルダーを選び、そのフォルダーのウィンドウ、スタート画面のウィンドウ、新しいウィンドウの順で開く |
| `set_restore_windows` | `{ enabled }` | `void` | 起動時に前回のウィンドウを開き直す設定を反映する |
| `open_dropped_paths` | `{}` | `void` | OS がこのウィンドウに直前にドロップしたパスを、コマンドラインの指定と同じように開く。パスは Rust 側が保持し、画面からは受け取らない |
| `confirm_terminal_paste` | `{ preview }` | `boolean` | 改行を含む入力のプレビューを表示し、承認時に true を返す |
| `confirm_terminal_close` | `{ sessionId }` | `boolean` | 実行中の端末を閉じる場合に確認を表示する。終了済みの端末は true を返す |
| `confirm_workset_close` | `{ name, tabCount, pinnedCount }` | `boolean` | タブがあるタブグループを閉じる前に確認を表示する（ピン留め件数を含む）（TG1） |
| `normalize_terminal_drop_paths` | `{ paths }` | `string[]` | Windows のドロップパスを、解決先が同じ場合に通常形式へ変換する |
| `fs_read_dir` | `{ path, showHidden }` | `FileNode[]` | ディレクトリ配下のファイル一覧取得 |
| `fs_read_file` | `{ path }` | `{ content, revision, readOnly, totalBytes, truncated }` | テキストファイル内容の取得。`fs_read_file`、`fs_read_image`、`fs_write_file` の対象は、ワークスペース内と、`allow_external_file` で許可したファイル（CL3）。1 MiB を超える UTF-8 ファイルは先頭 1 MiB までを `readOnly: true, truncated: true` で返す |
| `fs_read_image` | `{ path }` | `{ mime, dataUrl, bytes }` | ワークスペース内の画像ファイル（PNG/JPEG/GIF/WebP/BMP/ICO/AVIF/SVG、最大 10 MiB）を Base64 Data URL として取得 |
| `fs_write_file` | `{ path, content, expectedRevision }` | `{ revision }` | 基準リビジョンが一致する場合に保存。未作成のパスを明示的に作成するときは `expectedRevision: null` を指定 |
| `fs_find_files` | `{ query }` | `{ name, path, relativePath }[]` | 名前または相対パスに一致するファイルを最大100件取得。除外設定を尊重 |
| `confirm_document_close` | `{ name }` | `save \| discard \| cancel` | 未保存の変更を閉じる前に確認 |
| `confirm_document_reload` | `{ name }` | `boolean` | 未保存内容を破棄して再読み込みする前に確認 |
| `pick_document_copy` | `{ path, defaultName? }` | `string \| null` | 別名保存先を選択する。`defaultName` 省略時は `<ファイル名>.copy` を提案する。書き込みは `fs_write_file` の新規作成を使用 |
| `confirm_document_replace` | `{ path, recreate }` | `boolean` | ディスク版の上書き、または削除済みファイルの再作成を確認 |
| `notify_terminal_background` | `{ kind }` | `void` | ウィンドウが非アクティブなときに端末の OS 通知を送る。種類は `notice`、`completed`、`error` |
| `resolve_terminal_file` | `{ cwd, path }` | `string` | ターミナルの絶対パスまたは CWD 相対パスを解決し、ワークスペース内の既存の通常ファイルのパスを返す |
| `open_http_url` | `{ url }` | `void` | Markdown やターミナルの HTTP(S) リンクを既定ブラウザーで開く |
| `fs_create_dir` | `{ path }` | `void` | ディレクトリを新規作成 |
| `fs_rename` | `{ from, to }` | `void` | ファイルまたはディレクトリを移動。既存の移動先は保持 |
| `fs_copy` | `{ path }` | `string` | ワークスペース内のファイルまたはディレクトリを同階層へ重複しない名前（`<name> copy` 等）で複製し、新しいパスを返す |
| `fs_copy_to` | `{ source, targetDir }` | `string` | ワークスペース内のファイルまたはディレクトリを指定ディレクトリ配下へコピーする（同名衝突時は `<name> copy` 等に回避、自身の配下へのコピーは拒否）（E8） |
| `fs_reveal_in_os` | `{ path }` | `void` | ワークスペース内の実在するファイルまたはディレクトリを OS のファイルマネージャー（macOS: `open -R`、Windows: `explorer.exe /select,`、Linux: 親ディレクトリを開く）で表示する |
| `fs_remove` | `{ path, dirtyFiles? }` | `boolean` | ファイルまたはディレクトリをごみ箱へ移動する（ネイティブダイアログで確認、未保存タブがある場合は `dirtyFiles` を警告表示）。ごみ箱へ移動できない環境では確認のうえ完全削除にフォールバックする。取り消し時は false |
| `fs_remove_many` | `{ paths, dirtyFiles? }` | `{ removed: string[], failed: string[] }` | 複数の項目を、件数と対象を示す1回の確認の後にごみ箱へ移動する。1件でもワークスペース外なら何も削除しない。移動できない項目は、確認のうえ完全削除する |
| `language_project` | `{}` | `{ files: { path, content }[], truncated: boolean }` | 現在のワークスペースから言語解析用のソースと設定を取得。パスはルート相対。ソースと設定は最大4,000件・合計16 MiB（各ファイル1 MiBまで）。ワークスペース内の `node_modules` にある型定義（`.d.ts` / `.d.mts` / `.d.cts`）は各ファイル4 MiBまで、設定は1 MiBまで、別枠で最大8,000件・合計32 MiB |
| `search_text` | `{ query, isRegex, caseSensitive, wholeWord?, include?, exclude?, replacement? }` | `{ matches: SearchMatch[], truncated: boolean, replacements: WorkspaceEditFile[] }` | 現在のワークスペース内の保存済み UTF-8 ファイル（1 MiB 以下）を除外設定および任意の単語単位・対象/除外 glob パターンに従って検索。最大500件。置換プレビューの編集データは最大8 MiB |
| `agent_skill_status` | `{}` | `SkillTargetInfo[]` | 同梱スキル（`wsctl-terminals`）のインストール先候補（ワークスペース 2 種・利用者全体 3 種）の状態（`not_installed` / `up_to_date` / `outdated` / `modified`）・既存内容・反映案内を返す（A3） |
| `agent_skill_install` | `{ targetId }` | `SkillTargetInfo \| null` | 指定識別子の固定パスへ同梱スキルをインストールする。ネイティブ確認ダイアログで確認し（利用者変更済み時は上書き警告）、途中・対象のシンボリックリンクを拒否したうえで一時ファイルから原子置換する。取り消し時は `null`（A3） |
| `git_is_enabled` | `{}` | `boolean` | アクティブなフォルダーで Git が許可されているかを返す（永続化された信頼済みフォルダーと照合） |
| `git_enable` | `{ root }` | `boolean` | アクティブなフォルダーの Git 設定を信頼するかネイティブダイアログで確認し、承認時に永続化する |
| `git_list_trusted` | `{}` | `string[]` | 永続化されている信頼済みフォルダーの一覧を返す |
| `git_revoke_trust` | `{ path }` | `string[]` | 指定フォルダーの信頼を取り消し、残りの信頼済みフォルダー一覧を返す |
| `git_status` | `{}` | `{ branch: string \| null, commit: string \| null, operation: 'merge' \| 'rebase' \| 'cherry-pick' \| 'revert' \| null, files: GitFileStatus[] }` | 変更ファイル一覧とブランチの情報。`commit` はブランチにいない場合の短いコミット名、`operation` は途中の操作（GB1、GC1） |
| `git_diff` | `{ filePath, staged, untracked }` | `string` | 対象ファイルの Unified Diff を取得。未追跡の作業ツリー差分は `untracked: true` を指定 |
| `git_head_content` | `{ filePath }` | `string \| null` | 信頼済みワークスペースで `HEAD` 時点のファイル内容（UTF-8・1 MiB 以下）を返す。未追跡・初回コミット前・バイナリは `null`（E7） |
| `git_set_staged` | `{ filePath, staged }` | `void` | 変更ファイルをステージする。 `staged: false` で解除し、作業ファイルを保持する |
| `git_set_all_staged` | `{ staged }` | `void` | 現在のワークスペース配下（`.`）の変更ファイルを一括でステージまたはステージ解除する（外側のファイルは対象外）（E1）。`git_set_staged` と `git_set_all_staged` は、未マージのファイルに競合の記号が残っている場合、ステージする前にネイティブダイアログで確認する。取り消した場合は何もしない（GC1） |
| `git_commit` | `{ message }` | `void` | 信頼済みワークスペースでステージ済みの変更を指定メッセージでコミットする |
| `git_discard` | `{ filePath, untracked }` | `boolean` | ネイティブダイアログで確認した上で、未ステージの変更を破棄（または未追跡ファイルを削除）する。取り消し時は `false` |
| `git_pick_comparison_file` | `{}` | `string \| null` | 現在のワークスペースから比較対象を選択する |
| `git_compare_files` | `{ before, after }` | `string` | 選んだ2ファイルの保存済み内容を Unified Diff で返す |
| `git_branches` | `{}` | `{ current, commit, names: string[], upstream, track }` | ローカルブランチを最近コミットした順に返す。`track` は最後に fetch した時点の上流との差（`ahead 1, behind 2` の形）（GB1） |
| `git_create_branch` | `{ name }` | `void` | 現在の HEAD からブランチを作成して切り替える。名前は `git check-ref-format` で検証する（GB1） |
| `git_switch_branch` | `{ name }` | `boolean` | 一覧にあるローカルブランチへ切り替える。未コミットの変更（未追跡を含む）がある場合はネイティブダイアログで確認し、取り消し時は `false`。変更が上書きされる場合は Git のエラーを返し、何も変えない。時間制限は30分。`git_cancel_sync` で中止でき、その場合は一部のファイルだけが変わることがある（GB1） |
| `git_sync` | `{ operation: 'fetch' \| 'pull' \| 'push' }` | `string \| null` | Git の出力を返す。`pull` は fetch の後に `merge --ff-only` を行い、`push` は現在のブランチを同じ名前へ送り、強制しない。上流がない場合と、ローカルのブランチを追跡している場合は、確認のうえ設定し、取り消し時は `null`。`pushRemote` などで送り先の URL が設定されている場合は、そこへ送り、別のリモートへは送らない。ネットワークの部分の時間制限は120秒。`pull` のファイルの更新は、途中で止めない。ブランチの切り替えと合わせて、同じウィンドウで同時に1つだけ実行し、フォルダーを切り替えると、ネットワークの部分を中止する。出力とエラーの URL の認証部分は伏せる（GS1） |
| `git_cancel_sync` | `{}` | `void` | 実行中の `git_sync` のネットワークの部分、またはブランチの切り替えを、起動した ssh などと一緒に終了する（GB1、GS1） |
| `git_log` | `{ filePath: string \| null, skip }` | `{ commits: GitCommit[], hasMore }` | 新しい順に最大200件。`filePath` を渡すと、名前の変更をたどったファイルの履歴を返す。リポジトリの一部を開いている場合は、その中の変更だけを対象にする（GH1） |
| `git_commit_details` | `{ hash }` | `{ commit, message, files: { status, relativePath, oldPath }[], truncated }` | コミットの全文と変更ファイル（最大5,000件）。マージは最初の親と比べる（GH1） |
| `git_commit_patch` | `{ hash, relativePath, oldPath }` | `string \| null` | コミットの中の1ファイルの差分。1 MiB を超える場合は `null`（GH1） |
| `git_blame` | `{ filePath }` | `{ commits: BlameCommit[], lines: number[] }` | ディスクの内容の行ごとに、最後に変更したコミットの位置を返す。4,000行を超えるファイルはエラー（GH2） |
| `lsp_configure` | `{ settings: { rust, python: { enabled, path } } }` | `void` | 言語サーバーの設定を反映する。`path` が空の場合は自動で検出する（LS2） |
| `lsp_statuses` | `{}` | `LanguageStatus[]` | このウィンドウの言語ごとの状態（LS2） |
| `lsp_sync` | `{ path, content }` | `void` | ファイルを開いたこと、または未保存の内容の変更を伝える。許可済みで、まだ動いていないサーバーはここで起動する。ディスクには書かない（LS2） |
| `lsp_save`、`lsp_close` | `{ path }` | `void` | 保存と、ファイルの最後のタブを閉じたことを伝える（LS2） |
| `lsp_request` | `{ path, query, params }` | サーバーの応答 | ホバー、補完、定義、参照、名前の変更、整形など、決めた種類の要求だけを送る。定義と参照がフォルダーの外にある場合は、そのファイルの読み取りだけを許可する（LS3〜LS5） |
| `lsp_enable` | `{ language }` | `boolean` | 実行ファイルの場所と、プロジェクトのコードを実行し得ることをネイティブダイアログで示し、承認時に保存して起動する（LS2） |
| `lsp_restart` | `{ language }` | `void` | 検出からやり直す。許可がない場合は起動しない（LS2） |
| `lsp_list_trusted` | `{}` | `{ path, language, program }[]` | 許可したフォルダー、言語、実行ファイルの一覧。Git の信頼とは別に保存する（LS2） |
| `lsp_revoke_trust` | 一覧の1件 | 残りの一覧 | 許可を取り消し、該当するサーバーを終了する（LS2） |
| `usage_configure` | `{ settings: { claude: { enabled }, codex: { enabled, path }, antigravity: { enabled, path, minutes } } }` | `void` | 使用量の取得の設定を反映する。変わったエージェントだけをやり直し、同じ設定では何もしない。`path` が空の場合は既定の場所か自動の検出。`minutes` の0は手動のみ（US0） |
| `usage_snapshot` | `{}` | `AgentUsage[]` | 今の値。収集はアプリに1つで、どのウィンドウにも同じ値を返す（US0） |
| `usage_refresh` | `{}` | `void` | Codex CLI と Antigravity CLI を取得し直す。前回の取得から5秒以内は何もしない（US4） |

`AgentUsage` は `{ agent: 'claude' | 'codex' | 'antigravity', state: 'off' | 'waiting' | 'ok' | 'notFound' | 'failed', observedAt, groups: { name, windows: { minutes, label, usedPercent, resetsAt }[] }[], error: null | 'signedOut' | 'timedOut' | 'unreadable' | 'failed' }`。時刻はエポック秒。失敗した場合も、前の値を `observedAt` とともに残す。

`GitFileStatus` は `{ path, relativePath, index, worktree }`。ステータスは Git porcelain v1 の各1文字。Git コマンドは現在のワークスペースを基準に実行する。

`SearchMatch` は `{ path, relativePath, line, column, text, replacement }`。置換モードでは `replacement` に変更前後の表示用テキストが入る。置換計画の `WorkspaceEditFile` は `{ relativePath, expected, edits: { from, to, insert }[] }`。正規表現の置換文字列では `$1` などのキャプチャー参照が使え、`from`・`to` は BOM と改行を正規化したファイル内容に対する0始まりの UTF-16 オフセット。行と列は1始まりで、列は UTF-16 コード単位。

テキストファイルの読み書きは UTF-8（最大 1 MiB）を対象とする。`content` には BOM と改行を含め、IPC では変換せずに扱う。

`revision` はファイル内容に基づく不透明な文字列とする。リビジョン不一致は `conflict`、対象が欠落した読み込みは `not_found` として返す。アプリ内の同一パスへの書き込みは直列化する。保存は同じディレクトリの一時ファイルからの置き換えで行い、書き込み途中の内容を公開しない。置き換え直前にリビジョンを再照合する。この照合と置き換えの間の外部書き込みには競合検出の限界がある。ファイル系IPCはワークスペースルート内を対象とし、Rust側でシンボリックリンクを含む実際の解決先を検証する。

### 2.2 Rust -> Frontend (`listen` Events)

イベントは対象のウィンドウだけに送ります。画面側も自分のウィンドウを指定して受け取ります（`tauriBridge.ts` の `listen`）。

| イベント名 | ペイロード | 説明 |
| :--- | :--- | :--- |
| `workspace:close-requested` | `null` | ウィンドウを閉じる操作やアプリ終了操作で未保存バッファの確認を要求 |
| `workspace:open-external` | `null` | 別プロセス（`sdedit <パス>...`）から指定が渡されたことを知らせる。内容は `take_open_requests` で取り出す（RL-12、RL-17。macOS／Linux） |
| `fs:changed` | `{ root: string, paths: string[], kind: 'create'\|'modify'\|'remove'\|'rescan' }` | バックエンドが最初の変更から約150 ms の分を重複なしでまとめて送り、UI も約120 ms 単位で集約する。監視エラー、再走査要求、500件を超える変更では `rescan` とルートパスを送り、開いているファイルと展開済みフォルダーを再同期する。`.git` と `node_modules` の配下は送らない（`node_modules` 自体の作成・削除・名前の変更は送る）。`git:changed` も同じ単位でまとめる |
| `git:changed` | `string` | アプリのステージ操作、または `.git` 状態ファイル（`HEAD` / `index` / `refs` 等、リンク済み Worktree を含む）の変更を検知したワークスペースのルートパス |
| `lsp:status` | `{ root, language, ... }` | 言語サーバーの状態の変化（`stopped`、`disabled`、`unavailable`、`untrusted`、`starting`、`preparing`、`ready`、`failed`）、実行ファイルの場所、対応する機能（LS2） |
| `lsp:diagnostics` | `{ root, language, ... }` | ファイルごとの診断。画面では、ヒント（4）を示さず、情報（3）はエディタだけに示す。位置は UTF-16 の0始まり（LS3） |
| `lsp:log` | `{ root, language, ... }` | 起動した場所、標準エラーなど。Output に表示する（LS2） |
| `usage:changed` | `AgentUsage[]` | 使用量の変化。例外として、すべてのウィンドウに同じ内容を送る（US0） |
| `control:terminal-notify` | `{ pane, kind, message }` | 対象端末の Attention 通知および状態更新を要求する |
| `pty:foreground` | `{ sessionId, shell, group }` | 前面のプロセスが変化した時に送る。バックエンドが約0.5秒ごとに調べ、表示中かどうかに依存しない（macOS／Linux、AG-15） |
| `control:terminal-send` | `{ pane, text, enter? }` | 対象端末へ1行の文字列をペーストする。改行や制御文字は受け付けない。`enter: true` かつ受け側許可済みの場合、貼り付け後に `pty_send_enter` で実行する。`enter: true` を受け付けた時点で、バックエンドの端末状態を `running` にする |
| `control:audit-log` | `{ action, sender, target, enter, outcome }` | `wsctl split` / `send` の実行および拒否の記録を Output の `Terminal Control` チャンネルへ送る（メモリ上のみ、ファイル保存なし）（AG-05） |
| `control:action` | `{ action: "open", root, pane, path, line, column }` または `{ action: "split", root, pane, newPane, direction, cwd, launch }` | ローカルソケットが受理したファイル表示または端末の分割要求。行・列は1始まり。ファイル表示に `pane` がある場合は呼び出し元の隣のエディタ領域を使う。`split` の `newPane` は事前割り当てされた新しい端末セッション ID（1回のみ使用） |

### 2.3 PTY 出力チャネル

`pty_create` の `events` に `Channel<PtyEvent>` を渡す。呼び出し前に受信ハンドラーを登録する。出力は Tauri の生バイナリ応答として同じチャネルへ送り、チャンクをまたぐUTF-8文字は受信側でデコードする。直前送信から 8 ms 以上空いた出力は即座に送り、連続出力時のみ最大約8 ms または64 KiB 単位にまとめる。

```ts
type PtyEvent =
  | ArrayBuffer
  | { type: 'exit'; exitCode: number | null };
```

各セッションの未確認出力は最大256 KiB。上限に達するとフロントエンドからの `pty_ack_output` または明示的な終了（タブを閉じる・フォルダー切り替え・アプリ終了）まで待機する。待機時間切れでプロセスを終了させない。

`exit` は最終出力の後に送る。セッションIDが無効または終了済みの場合、書き込み、リサイズ、メタデータ取得は `{ code: 'session_ended' }` を返す。終了済みセッションの再終了は成功扱いとする。

失敗の形式はコマンドによって異なります。

| 対象 | 形式 |
| --- | --- |
| PTY の操作 | `{ code, params? }`。`code` は `session_ended`、`invalid_size`、`operation_failed` |
| ファイルの操作 | 文字列。`conflict`、`not_found`、`file_too_large`、`unsupported_file_type` は判定に使うコード |
| そのほか（UTF-8 以外、上限超過、ワークスペース外、Git など） | 英語の説明文。画面にそのまま表示する |

画面側は `errorMessage`（`src/services/tauriBridge.ts`）で文字列にします。エラー文の翻訳は未対応です。

### 2.4 外部CLI制御アクション（`control:action`）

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

## 3. プラグイン境界

外部プラグインの読み込みは未実装です（[ロードマップ](../roadmap.md) の M4）。型は `src/plugins/types.ts`、登録と権限の検査は `src/plugins/pluginRegistry.ts` にあります。

| 要素 | 内容 | 接続の状況 |
| --- | --- | --- |
| 権限 | `workspace:read`、`workspace:write`、`terminal:spawn`、`terminal:write`、`ui:register_tab`、`ui:register_command` | 登録側で検査する |
| イベント | `onAgentStateChange`、`onFileSaved`、`onWorkspaceOpen` | アプリから発行するのは `onWorkspaceOpen` だけ |
| UI の拡張 | タブの描画、コマンドの登録 | コマンドは実行できる。タブの描画は画面に接続していない |
| ホストの操作 | タブを開く、端末の分割と送信、Output と Problems への追加 | 画面側の実装を渡していない |

## 次の版への引き継ぎ（MG1）

| コマンド | 引数 | 戻り値 | 内容 |
| --- | --- | --- | --- |
| `migration_export` | `items`（`sdedit.` で始まる `localStorage` のキーと値） | 書き出したファイルのパス | アプリの設定の場所の `export-v1.json`（`{"version":1,"items":{…}}`）を、本人だけが読める権限で置き換え、Finder で示す。未保存の内容を含む |

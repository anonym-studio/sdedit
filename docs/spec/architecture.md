# システムアーキテクチャ設計書（`v0.2.0`）

`v0.2.0`（開発中、未公開）の構成です。公開している `v0.1.x`（Tauri）の構成は、`main` ブランチの同じ文書を参照してください。`src/` と `src-tauri/` は `v0.2.0` の公開まで残しますが、本書の対象外です。

## 1. 全体構成図

```text
native/  GPUI のアプリ（1プロセス、macOS）
  ├─ ウィンドウ（タイトルバー、ツールバー、Explorer、ステータスバー）
  ├─ ドック（GPUI Kit）: 端末（libghostty）/ エディタ / 差分 / 検索 /
  │     Git の変更 / 問題 / プレビュー / 設定 などのタブ
  └─ 画面に依存しない処理（文書、差分、状態の判定、配置、設定、引き継ぎ）
        │  関数呼び出し（IPC はない）
        ▼
core/  sdedit-core（画面の仕組みに依存しない。`v0.1.x` と共通）
  ├─ PTY / ファイル / 監視 / 検索 / Git / 言語サーバー / 使用量
  └─ 制御の待ち受け（Unix ソケット）◀── cli/ の wsctl
```

WebView と JavaScript のワーカーはありません。外部のプロセスは、シェル、`git`、言語サーバー、`agy`（使用量をオンにした場合）、`sips`（AVIF の表示）、`osascript`（通知を代わりに出す場合）です。

## 2. ディレクトリ構成

| 場所 | 内容 |
| --- | --- |
| `native/src/main.rs`、`app.rs`、`startup.rs` | 起動、二重起動の受け渡し、ウィンドウ、終了、保存先 |
| `native/src/workspace.rs`、`workspace/` | ウィンドウの中身。ドックと、ファイル、エディタ、Git、言語、エージェントの操作 |
| `native/src/terminal/` | 端末。状態（`screen.rs`）、描画と入力（`view.rs`）、見出し、選択、検索、リンク、貼り付け |
| `native/src/editor.rs`、`document.rs`、`backup.rs` | エディタ、保存と外部の変更、未保存の退避 |
| `native/src/diff.rs`、`changes.rs`、`*_view.rs`、`git_panel.rs` | 差分の解析と、各タブの画面 |
| `native/src/language.rs`、`language_view.rs` | 言語サーバーとエディタの接続、診断と出力 |
| `native/src/control.rs`、`status.rs`、`agent.rs`、`usage.rs` | `wsctl` の要求、端末の状態、エージェントへの送信、使用量 |
| `native/src/settings.rs`、`commands.rs`、`theme.rs`、`layout.rs`、`migrate.rs` | 設定、キー割り当て、配色、配置、`v0.1.x` からの引き継ぎ |
| `core/src/` | `pty_manager`、`files`、`file_watcher`、`search`、`git`、`lsp/`、`usage/`、`control_server`、`terminal_control`、`trusted_folders`、`instance_lock`、`session`、`error_log` ほか |
| `cli/` | `wsctl` と、要求と応答の型 |

## 3. 主要な仕組み

### 3.1 ウィンドウとスレッド

アプリは1プロセスです。ウィンドウごとに `Workspace` を持ち、フォルダー、ドック、端末、監視、制御ソケット、言語サーバーを分けます。画面の状態は GPUI の主スレッドで更新します。ファイル、Git、検索は背景で実行し、結果を主スレッドに戻します。

### 3.2 端末

PTY は `core::pty_manager`（`portable-pty`）です。出力は `libghostty-vt` が解析して画面の状態を持ち、GPUI で描きます。画面の処理が追いつかない場合は、受信の確認を待って読み取りを止めます。IME の入力は GPUI の入力ハンドラーで受けます。

状態（実行中、入力待ち、完了、異常、待機）は、OSC 7／9／133／777、ベル、プロセスの終了、`wsctl` の通知から `status.rs` が判定します。

### 3.3 `wsctl`

`core::control_server` が要求を受け、接続元の PID と端末の許可を確かめます。画面の操作は `control::Command` にしてウィンドウに渡します。通信の形式と上限は `cli/src/lib.rs` が定めます。権限は [端末間の操作](terminal_control.md) と同じです。

### 3.4 ファイル、保存、外部の変更

ファイル操作は `core::files` がワークスペース内であることを確かめます。開いているファイルは `document.rs` がリビジョンを持ち、未保存の変更がなければ読み直し、あれば比較のタブで選ばせます。未保存の内容は、ファイルごとに本人だけが読める権限で退避します。

### 3.5 Git と信頼

`git` は `core::git` を通して実行し、`core.fsmonitor` を無効にします。利用者が信頼していないフォルダーでは実行しません。`push` は強制せず、`pull` は fast-forward のみです。

### 3.6 言語サーバー

`core::lsp` が起動、通信、許可を扱い、`native/src/language.rs` がエディタの部品につなぎます。TS／JS は、`.app` に同梱する TypeScript 7 の `tsc --lsp` を使い、ない場合は `PATH` の 7 以降を使います。Rust と Python は利用者が導入したサーバーです。どれも、フォルダーごとの許可の後に起動します。

### 3.7 保存する場所

`~/Library/Application Support/sdedit-native`（`startup.rs`）に、設定（`settings.json`）、キー割り当て（`keybindings.json`）、配置（`layouts.json`）、ウィンドウ（`windows.json`）、最近のフォルダーとファイル、コメント、未保存の退避、信頼の記録、エラーログを保存します。`v0.1.x` の保存先（`studio.anonym.sdedit`）は、引き継ぎで読むだけです。

### 3.8 配布物

`scripts/bundle-native.sh` が `sdedit.app` を作ります。実行ファイル、`wsctl`、TypeScript、依存のライセンス文を含みます。このスクリプトはアドホック署名だけで、署名と公証の手順は未整備です。

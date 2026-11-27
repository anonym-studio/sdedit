# sdedit

CLI ベースの AI エージェントを複数のターミナルで動かしながら、コードの閲覧・編集とプレビューを軽快に行うためのデスクトップ開発ワークスペースです。Tauri v2、React、TypeScript、Rust で実装しています。

> **ステータス**: 現在はプレリリース段階（クローズド開発中）です。基盤が整った段階でオープンソースプロジェクトとして公開する予定です。

---

## 主な機能

### ワークスペース・UI
- **柔軟なペインレイアウト**: ドラッグ＆ドロップでのタブ並べ替え・上下左右への分割、ペイン最大化・復元、タブのピン留め・一括クローズ・閉じたタブの復元、フォルダーごとのレイアウト復元。
- **テーマとカスタマイズ**: 3 種類の UI テーマ（Dark / Light / Midnight）、5 種類のエディタテーマ・ターミナルテーマ、フォントサイズ・フォントファミリーの個別設定、設定画面の検索フィルター。
- **ステータスバーと多言語 UI**: 画面最下部に VS Code 準拠のステータスバー（Git ブランチ・行/列・選択文字数・インデント・改行コード・文字コード・言語・折り返し状態）を表示（表示切替可）。English / 日本語の UI 切替に対応。
- **最近のフォルダー**: 未オープン時のスタート画面から最近開いたワークスペースをワンクリックで再開。

### エディタ・プレビュー
- **多言語シンタックスと JSONC**: TypeScript / JavaScript / Rust / Python / Go / HTML / CSS / JSON / JSONC（`tsconfig*.json` 等） / YAML / Markdown に加え、`Dockerfile`・`Makefile`・`.env`・C/C++・Java・SQL・XML・Diff・INI・PowerShell・Ruby・Lua を遅延読み込みでサポート。
- **TypeScript / JavaScript 言語機能**: 同梱ワーカーによる型診断・補完・ホバー・定義へ移動（`F12`）・参照一覧（`Shift+F12`）・シンボル移動・リネーム（`F2`、変更プレビュー付き）・ドキュメント整形（`Alt+Shift+F`）・ワークスペース全体の `Problems` パネル。
- **編集と保存の支援**: `.editorconfig` の自動解析・適用、インデント自動検出＆手動切替、フォーカス移動時の自動保存、保存時の行末空白削除・最終改行挿入、行の折り返し、空白文字の表示、フォントの拡大・縮小・リセット。
- **ファイル同期と競合解決**: 外部編集を未編集バッファへ自動反映（カーソル位置保持）。未保存変更がある場合はディスク版との比較・別名保存・上書き・再作成・ディスクからの再読み込みを選択可能。
- **Markdown 分割プレビュー & 画像プレビュー**: Markdown は **Source / Split / Preview** の 3 モード切替に対応。画像ファイル（PNG / JPEG / GIF / WebP / BMP / ICO / AVIF / SVG）はタブ内で解像度・ファイルサイズ表示およびズーム付きでプレビュー可能。

### ナビゲーション・検索・Explorer
- **クイックオープン**: `Cmd/Ctrl+P` でファイル名・相対パスを高速検索。空検索時は最近開いたファイルを上位表示し、`file:line` / `file:line:col` で直接行・列へジャンプ可能。
- **移動履歴**: ファイルや定義ジャンプの履歴を戻る・進むで往復。
- **ワークスペース全文検索・置換**: 正規表現・大文字小文字区別・単語単位（Whole word）・対象/除外 glob フィルター（`src/**`, `*.min.js` 等）に対応。置換はプレビュー後に未保存バッファへ安全に適用。
- **Explorer**: 仮開き（シングルクリック）と通常開き（ダブルクリック）、隠しファイル切替、新規作成・複製（Duplicate）・名前変更・削除（未保存タブ警告付き）、OS のファイルマネージャー（Finder / エクスプローラー等）で表示。

### マルチターミナル・外部制御 CLI (`wsctl`)
- **並列ターミナル**: ワークスペースを作業ディレクトリとするログインシェルを複数ペインで起動・分割可能。macOS / Linux ではヘッダーに Git ブランチ・Worktree・待ち受け TCP ポートを表示。
- **リンク・D&D・通知**: ターミナル内の HTTP(S) URL や `src/main.ts:12:3` 形式のファイルパスを `Cmd/Ctrl+クリック` でオープン。Explorer や OS からのファイル D&D で安全にクオートされたパスを入力。非アクティブ時の通知・プロセス終了は OS 通知でも知らせます。
- **ローカル制御 CLI (`wsctl`)**: 端末内のエージェントやスクリプトから、ローカルソケット（macOS / Linux）またはユーザー限定の名前付きパイプ（Windows）経由でファイル表示・ペイン分割・通知・1 行入力送信が可能。

### Git 統合
- **信頼モデル**: フォルダーを開くたびに `Trust Folder…` で許可するまで Git コマンドを実行しません（`core.fsmonitor=false` を強制）。
- **Diff / ステージ / コミット / 破棄**: `Git Changes` タブで Working Tree・Staged・任意 2 ファイル比較を確認し、ファイル単位のステージ／解除、ステージ済み変更のコミット、確認ダイアログ付きの未ステージ変更破棄が可能。

---

## キーボードショートカット

| 操作 | ショートカット |
| --- | --- |
| コマンドパレット | `Cmd/Ctrl+Shift+P` |
| クイックオープン（`file:line:col` 対応） | `Cmd/Ctrl+P` |
| 保存 / すべて保存 | `Cmd/Ctrl+S` / `Cmd/Ctrl+Alt+S` |
| タブを閉じる（端末外） | `Cmd/Ctrl+W` |
| 前後のタブへ切り替え | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| 移動履歴を戻る / 進む | macOS: `Ctrl+-` / `Ctrl+Shift+-`<br>Win / Linux: `Alt+Left` / `Alt+Right` |
| ワークスペース全文検索 | `Cmd/Ctrl+Shift+F` |
| ファイル内検索 | `Cmd/Ctrl+F` |
| 行へ移動 / 行の複製 | `Ctrl+G` / `Cmd/Ctrl+Shift+D` |
| 行の折り返しを切り替え | `Alt+Z` |
| エディタフォント拡大 / 縮小 / リセット | `Cmd/Ctrl+=` / `Cmd/Ctrl+-` / `Cmd/Ctrl+0` |
| 選択中のタブを上下左右に分割（エディタ外） | `Alt+Shift+矢印` |
| 前後のペインにフォーカス移動 | `Alt+PageUp` / `Alt+PageDown` |
| ペインを最大化・復元 | `Cmd/Ctrl+Shift+M` |
| 次のターミナル通知へ移動 | `Cmd/Ctrl+Shift+J` |
| Explorer を表示・非表示 | `Cmd/Ctrl+B` |

> 端末フォーカス時はシェル操作を優先します。ペイン分割・移動ショートカットを端末内で無効化したい場合は、設定画面の `terminalPaneShortcuts` をオフにしてください。

---

## リリースと CI 仕様

### 配布成果物（GitHub Releases）
リリースごとに以下の 3 OS 向けバイナリとチェックサムを公開します。

| OS | 成果物 | 内容・備考 |
| --- | --- | --- |
| **macOS (Apple Silicon)** | `sdedit-<tag>-macos-arm64.zip` | `sdedit.app`（`wsctl` 同梱、アドホック署名）。初回起動で Gatekeeper にブロックされた場合は右クリック→「開く」または `xattr -cr sdedit.app` を実行してください。 |
| **Windows (x64)** | `sdedit-<tag>-windows-x64.zip` | `sdedit.exe` + `wsctl.exe`。同じフォルダーに展開して実行（WebView2 Runtime が必要）。 |
| **Linux (x64)** | `sdedit-<tag>-linux-x64.tar.gz` | `sdedit` + `wsctl`。WebKitGTK 4.1 ランタイムが必要。 |
| **検証用** | `SHA256SUMS.txt` | 各アーカイブの SHA-256 チェックサム。 |

### 自動チェック・自動リリース運用
- **通常 CI（[.github/workflows/unix.yml](.github/workflows/unix.yml)・[.github/workflows/windows.yml](.github/workflows/windows.yml)）**:
  - `main` への push（コード変更時）に Ubuntu と Windows でビルド・lint・自動テストを実行します。macOS チェックは `workflow_dispatch` で手動実行可能です。
- **自動リリース（[.github/workflows/release.yml](.github/workflows/release.yml)）**:
  - 以下のいずれかで起動し、**3 OS すべてのリリースビルドが成功した後にのみ**タグ作成と GitHub Releases への公開を行います。
    1. `main` 向け PR に **`release`**（パッチ +1）・**`release:minor`**（マイナー +1）・**`release:major`**（メジャー +1）ラベルを付けてマージする
    2. 手動で `v*` タグを push する
    3. GitHub Actions の `Release desktop binaries` から `workflow_dispatch` を実行する

---

## ビルドと開発

### 前提条件
- **Node.js**: 22.12 以降の 22.x（npm 同梱）
- **Rust**: `rustup` で導入した Rust stable（1.95 で確認済み）
- **OS 別依存**:
  - **macOS**: Xcode Command Line Tools（`xcode-select --install`）
  - **Windows**: Visual Studio Build Tools（「C++ によるデスクトップ開発」）、MSVC ツールチェーン（`stable-x86_64-pc-windows-msvc`）、Microsoft Edge WebView2 Runtime
  - **Linux (Debian / Ubuntu)**:
    ```sh
    sudo apt update
    sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev \
      libssl-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev curl wget file
    ```

### ビルド・起動・検証

```sh
npm ci                 # 依存関係のインストール
npm run check          # 検証一式（型検査・ビルド・フロントエンドテスト・rustfmt・clippy・Rust テスト）
npm run build:desktop  # リリースビルド（sdedit + wsctl）
```

| 環境 | 生成バイナリ | 起動コマンド |
| --- | --- | --- |
| macOS / Linux | `src-tauri/target/release/sdedit` | `./src-tauri/target/release/sdedit` |
| Windows (PowerShell) | `src-tauri/target/release/sdedit.exe` | `.\src-tauri\target\release\sdedit.exe` |

- **開発モード**: `npm run build` 後に `cargo run --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol` で起動します（UI 確認のみなら `npm run dev`）。
- **macOS ローカル `.app` バンドル**:
  ```sh
  npm run bundle:macos
  open src-tauri/target/release/bundle/macos/sdedit.app
  ```

### ローカル制御 CLI (`wsctl`)
`npm run build:desktop` で同じディレクトリに生成されます（単独インストールは `cargo install --locked --path cli`）。アプリ内の端末では自動で `PATH` に追加され、各端末の ID は環境変数 `APP_PANE_ID` から参照できます。

```sh
wsctl ping                                  # 接続確認
wsctl open README.md 12 3                   # 呼び出し元端末の隣で指定行・列を開く
wsctl split right                           # 右に新しいシェルペインを分割
wsctl split right npm test                  # 右に分割して指定コマンドを実行
wsctl notify completed "Build done"         # 現在の端末に完了通知を送信
wsctl send "$APP_PANE_ID" "echo hello"      # 指定端末へ 1 行の文字列を送信
```

> **Windows の端末 CWD 通知**: 既定の PowerShell は `OSC 9;9` で作業ディレクトリを自動通知します。手動で通知する場合は `[Console]::Write(([string][char]27 + ']9;9;' + (Get-Location).ProviderPath + [char]7))` を実行します。

---

## ロードマップ

### 完了済み
- **Phase 1 MVP**: エクスプローラー、CodeMirror 6 エディタ、マルチターミナル（PTY 流量制御・ログインシェル起動）、Dockview レイアウト、ファイル監視・外部同期、Git 差分・ステージ、設定・コマンドパレット・プラグインレジストリ基盤。
- **品質改善（第 2 回レビュー N1〜N18）**: PTY 停止耐性、端末ショートカット分離、リンク済み Worktree 監視、複数ハンク差分適用、TS ワーカー自動終了、クイックオープンキャッシュなど全項目を解消。
- **エディタ UX・E0 / E1 主要機能**: ステータスバー、複数テーマ、Markdown 分割プレビュー、画像プレビュー、`.editorconfig`、自動保存・保存時整形、行指定クイックオープン＆最近ファイル優先、移動履歴、単語/glob 検索、Explorer 複製、Git コミット＆破棄、日英 UI 拡充。
- **リリース基盤**: 3 OS 自動ビルド＆GitHub Releases 公開ワークフロー。

### 今後の開発予定
- **E2（言語・プロジェクト連携）**:
  - 外部言語サーバー（LSP: `rust-analyzer`、`gopls`、Python 等）の共通接続（信頼済みワークスペース限定）
  - プロジェクトのフォーマッター・Linter（Prettier / ESLint / `rustfmt` 等）連携
  - タスクランナー（`package.json` / `Makefile` / `Cargo.toml` のタスク一覧と端末実行）
  - JSON / YAML スキーマ検証、Git 行単位 blame・ブランチ切替・左右並べての差分表示
- **E3 / Phase 3（拡張性・配布品質）**:
  - プラグイン API の公開・拡張機能エコシステムの整備
  - 未保存バッファの Hot Exit、大容量ファイル閲覧・文字コード切替
  - macOS Developer ID 署名・公証（DMG 配布）、Windows / Linux インストーラー対応
  - オープンソース公開に向けたライセンス選定・行動規範（Code of Conduct）・コントリビューションガイドの整備

---

## ドキュメント・開発ガイドライン

- [要件定義](docs/requirements.md) — 機能範囲とフェーズ定義
- [アーキテクチャ](docs/architecture.md) — 責務分担とモジュール構成
- [データモデルと IPC 仕様](docs/ipc_api.md) — フロントエンド・Rust 間のコマンド／イベント契約
- [設計判断](docs/design_decisions.md) — 技術選定の背景
- [Phase 1 実装計画](docs/phase_1_mvp.md) / [Phase 2 進捗](docs/phase_2.md) — 実装状況と完了条件
- [エディタ機能改修案](docs/editor_enhancement.md) — E0〜E3 の機能カタログと優先度
- [第 2 回設計レビュー](docs/design_review_2.md) — 課題の検証と対応記録
- [テスト計画書](docs/test_plan.md) — テスト構成と確認項目

開発時のコーディング規約・セキュリティ原則（ワークスペース境界検証・信頼モデル）・PR 運用については [AGENTS.md](AGENTS.md) を参照してください。変更のコミット前には `npm run check` がすべて通過することを確認してください。

## ライセンス

オープンソース公開時にライセンスファイルを確定・追加する予定です。

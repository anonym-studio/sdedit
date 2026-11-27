# sdedit

CLIベースのAIエージェントを複数のターミナルで動かしながら、コードの閲覧・編集とMarkdownのプレビューを行うデスクトップ開発ワークスペースです。Tauri v2、React、TypeScript、Rustで実装しています。

## 開発状況

Phase 1 と Phase 2 を開発中です。各 OS の実機確認は多くが未実施で、端末の出力処理には、画面側の応答が10秒以上止まると端末が無応答になる既知の不具合があります。詳しくは [第2回レビュー](docs/design_review_2.md) を参照してください。

ワークスペース全文検索では `Replace` を有効にすると変更箇所をプレビューでき、適用結果は未保存の編集として開きます。

上部中央の `Quick Open` でファイル名や相対パスを検索できます。Explorer の見出し右側に作成ボタンがあり、エディタ領域が狭いときはツールバーの一部がアイコン表示になります。

フォルダーを開き、Explorer からファイルやフォルダーを作成できます。UTF-8 テキスト（1 MiB まで）の編集・検索・置換・保存に対応し、Markdown は編集中の内容を同じタブでプレビューできます。

Explorer でファイルをクリックすると仮開きになり、ダブルクリックや編集で通常のタブになります。同じファイルを分割表示すると編集内容を共有します。外部変更は未編集のタブに反映し、未保存の編集がある場合は警告を表示します。

TypeScript／JavaScript のエディタでは、ワークスペース内のソースと、インストール済みパッケージの型定義を使った型診断、補完、ホバーを利用できます。`Go to Symbol` でファイル内を移動でき、`Symbol Actions` から定義や参照を開けます。`Format Document` は未保存の編集として反映されます。`Rename Symbol`（`F2`）は変更箇所をプレビューしてから対象タブのバッファを更新します。

Git がインストールされている環境では、Git Changes タブで作業ツリーとステージ済みの差分を確認し、ファイル単位でステージ・解除できます。同じタブの `Compare Files` からワークスペース内の2ファイルを比較できます。

`Problems` はワークスペースの TypeScript／JavaScript 診断をまとめ、対象行を開けます。`Output` はシステムログを表示し、チャンネルごとの行フィルターと自動追従を切り替えられます。`Capture Terminal Output` を選ぶと、その Output タブを表示している間の端末出力をチャンネルに記録します。

同じフォルダーを再び開くと、前回のペイン配置とタブ、Explorer の表示を復元します。復元したターミナルは、新しいシェルとして前回の作業ディレクトリから起動します。

タブはドラッグで並べ替えたり別ペインへ移したりできます。ペインの端にドロップすると分割できます。タブの右クリックメニューからピン留め、一括クローズ、閉じたタブの復元ができます。

Explorer の右クリックメニューから名前変更、削除（確認後に完全削除）、隠しファイルの表示切り替えができます。保存が競合した場合は、ディスク版との比較、別名保存、上書き、再作成、再読み込みを選べます。

Git の機能は、フォルダーを開くたびに Git Changes タブの `Trust Folder…` で許可すると有効になります。Git の設定はローカルのプログラムを実行できるため、信頼できるフォルダーだけを許可してください。

設定タブでは、表示言語（English／日本語、翻訳は一部）、端末のフォントサイズ・スクロールバック・テーマ、新しい端末のシェル実行ファイルを変更できます。コマンドは `Cmd/Ctrl+Shift+P` のコマンドパレットから検索できます。

`New Terminal` でワークスペースを作業ディレクトリとするシェルを起動します。macOS／Linux では端末のヘッダーに Git ブランチ・Worktree と待ち受け TCP ポートを表示します。ポートの取得には `lsof` を使用します。ターミナルを分割すると別のシェルが起動します。アプリが非アクティブなときは、ターミナルの通知や終了を OS 通知でも知らせます。ターミナル内の HTTP(S) URL やワークスペース内のファイルパス（例 `src/main.ts:12:3`）は Cmd/Ctrl を押しながらクリックして開けます。

Explorer や OS のファイルマネージャーからファイル・フォルダーを **ターミナル本文** にドロップすると、絶対パスが入力されます。空白など、シェルで引数を保持するために必要な文字を含む場合にだけクオートします。Explorer では Cmd/Ctrl を押しながらクリックすると複数選択でき、コピー・貼り付けでもパスを入力できます。ドロップでコマンドは実行されません。

| 操作 | ショートカット |
| --- | --- |
| コマンドパレット | `Cmd/Ctrl+Shift+P` |
| クイックオープン | `Cmd/Ctrl+P` |
| 保存 | `Cmd/Ctrl+S` |
| すべて保存 | `Cmd/Ctrl+Alt+S` |
| タブを閉じる（端末外） | `Cmd/Ctrl+W` |
| 前後のタブへ切り替え | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| ワークスペース全文検索 | `Cmd/Ctrl+Shift+F` |
| ファイル内検索 | `Cmd/Ctrl+F` |
| 行の複製 | `Cmd/Ctrl+Shift+D` |
| 行の折り返しを切り替え | `Alt+Z` |
| 行へ移動 | `Ctrl+G` |
| 選択中のタブを上下左右に分割（エディタ外） | `Alt+Shift+矢印` |
| 前後のペインにフォーカスを移動 | `Alt+PageUp/PageDown` |
| ペインを最大化・復元 | `Cmd/Ctrl+Shift+M` |
| 次のターミナル通知へ移動 | `Cmd/Ctrl+Shift+J` |
| Explorer を表示・非表示 | `Cmd/Ctrl+B` |

端末にフォーカスがある間は、シェルの操作を優先します。Windows／Linux ではクイックオープン、全文検索、Explorer の切り替えが端末に渡ります。分割と前後のペイン移動のキーは、既定で端末内でも利用でき、設定画面の `terminalPaneShortcuts` で無効化できます。

## 環境別のビルド

共通で Node.js 22.12 以降の 22.x（npm 同梱）と、rustup で導入した Rust stable を用意してください。Rust 1.95 で確認しています。以下のコマンドは、依存関係のインストールを除き、リポジトリのルートで実行します。

### macOS

Xcode Command Line Tools を用意します。macOS のシステム WebView を使用します。

```sh
xcode-select --install
```

### Windows

Visual Studio Build Tools の「C++ によるデスクトップ開発」ワークロードと Microsoft Edge WebView2 Runtime を用意します。Rust は MSVC ツールチェーンを使用します。次は x64 の PowerShell で作業する場合の例です。

```powershell
rustup toolchain install stable-x86_64-pc-windows-msvc
rustup override set stable-x86_64-pc-windows-msvc
```

### Linux

グラフィカルなデスクトップ環境と WebKitGTK 4.1 の開発ライブラリを用意します。Debian／Ubuntu 系では以下の依存関係をインストールします。ほかのディストリビューションのパッケージ名や Windows のツール導入手順は、[Tauri v2 の前提条件](https://v2.tauri.app/start/prerequisites/) を参照してください。

```sh
sudo apt update
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev \
  libssl-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev curl wget file
```

### 共通のビルドと起動

```sh
npm ci
npm run build:desktop
```

| 環境 | 生成ファイル | 起動コマンド |
| --- | --- | --- |
| macOS／Linux | `src-tauri/target/release/sdedit` | `./src-tauri/target/release/sdedit` |
| Windows（PowerShell） | `src-tauri/target/release/sdedit.exe` | `.\src-tauri\target\release\sdedit.exe` |

実行ファイルを配布する場合は、同じディレクトリに生成される `wsctl`（Windows では `wsctl.exe`）も一緒に配置してください。sdedit は、このディレクトリをローカル制御が有効な端末の `PATH` に追加します。

Windows x64 の検証用ビルドは、GitHub Actions の [Windows desktop checks](https://github.com/anonym-studio/sdedit/actions/workflows/windows.yml) を手動実行しても取得できます。実行結果の Artifacts から `sdedit-windows-x64` をダウンロードし、2つの実行ファイルを同じフォルダーに展開して `sdedit.exe` を起動します。実行には WebView2 Runtime が必要です。

開発中は `npm run build` の後に `cargo run --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol` でデバッグビルドを起動できます。`npm run dev` はブラウザーでの UI 確認に使えます。ローカルのフォルダーとファイルを開くにはデスクトップアプリを起動してください。

### macOS のローカル検証用アプリバンドル

```sh
npm ci
npm run bundle:macos
open src-tauri/target/release/bundle/macos/sdedit.app
```

実行中の Mac のアーキテクチャ向けにビルドし、`sdedit.app/Contents/MacOS/` に `sdedit` と `wsctl` を同梱します。アプリはローカル検証用のアドホック署名で生成されます。外部配布用の Developer ID 署名と公証、DMG、Windows／Linux のインストーラーは別途対応が必要です。[Tauri の外部バイナリ同梱](https://v2.tauri.app/develop/sidecar/)

## Windows の端末メタデータ

Windows 版の既定 PowerShell は、プロンプトの表示時に `OSC 9;9` で作業ディレクトリを通知します。sdedit はワークスペース内の作業ディレクトリと Git 情報を端末に反映します。明示的に起動した PowerShell から同じ通知を送るには、ワークスペース内のディレクトリで次を実行します。

```powershell
[Console]::Write(([string][char]27 + ']9;9;' + (Get-Location).ProviderPath + [char]7))
```

## ローカル制御 CLI

`npm run build:desktop` で `wsctl` を一緒にビルドできます。CLI を単独でインストールするには `cargo install --locked --path cli` を実行します。sdedit のターミナル内で `wsctl ping` は接続を確認し、`wsctl open README.md 12 3` はワークスペース内のファイルを、呼び出し元の端末の隣で指定行・列に開きます。`wsctl notify completed "Build done"` で現在の端末に完了通知を送り、`wsctl send PANE TEXT` で指定端末に1行の文字列を貼り付けられます。各端末の ID は `APP_PANE_ID` で確認できます。`wsctl split right` は現在の端末の右にシェルを開き、`wsctl split right npm test` はそのペインで指定プログラムを起動します。方向は `left`、`right`、`up`、`down` を指定できます。macOS／Linux は Unix ソケット、Windows は現在のユーザーに限定した名前付きパイプを使用します。Windows のビルドとパイプの往復は CI で確認済みです。アプリ内端末からの操作は未確認です。

## 設計資料

- [要件定義](docs/requirements.md) — 機能と開発フェーズ
- [アーキテクチャ](docs/architecture.md) — モジュール構成と主要機能の設計
- [データモデルとIPC仕様](docs/ipc_api.md) — フロントエンドとバックエンド間の契約
- [Phase 2 の実装・検証状況](docs/phase_2.md) — 機能別の進捗と残り
- [Phase 1の実装計画](docs/phase_1_mvp.md) — 実装順序と受け入れ条件
- [ウィンドウとメニューの方針](docs/window_chrome_and_menus.md) — ヘッダー、OS メニュー、右クリック操作
- [実装と検証の振り返り](docs/implementation_retrospective.md) — 経過、修正した誤り、検証の範囲
- [設計判断](docs/design_decisions.md) — 技術選定とその背景
- [第2回設計レビュー](docs/design_review_2.md) — 改修後の状況、残る問題、設計の再確認
- [第1回設計レビュー](docs/design_review.md) — 改修前の指摘と軽量化の計測
- [エディタ機能の改修案](docs/editor_enhancement.md) — 初回起動から提供する機能、優先度、実装順（提案）
- [テスト計画書](docs/test_plan.md) — テストの構成、項目、完了条件

開発時の命名・検証・プルリクエストの方針は [AGENTS.md](AGENTS.md) を参照してください。AI エージェントの設定は [開発環境の説明](docs/agent_setup.md) にまとめています。変更を終える前に、依存関係を準備して `npm run check` を実行してください。

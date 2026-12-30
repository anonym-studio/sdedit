<h1 align="center"><img src="../assets/img/readme-header.png" alt="sdedit: CLI エージェント向けのデスクトップワークスペース" width="100%"></h1>

<p align="center"><a href="../README.md">English</a> | <strong>日本語</strong></p>

<p align="center">
  <a href="https://github.com/anonym-studio/sdedit/releases/latest"><img src="https://img.shields.io/github/v/release/anonym-studio/sdedit" alt="Release"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT"></a>
</p>

<p align="center">
  <a href="https://anonym-studio.github.io/sdedit/ja/">製品サイト</a> ·
  <a href="https://anonym-studio.github.io/sdedit/ja/manual/">オンラインマニュアル</a> ·
  <a href="https://github.com/anonym-studio/sdedit/releases/latest">ダウンロード</a>
</p>

CLI ベースの AI エージェントを複数のターミナルで動かしながら、コードの閲覧・編集とプレビューを行うデスクトップアプリです。Tauri v2、React、TypeScript、Rust で実装しています。

> **ステータス**: MIT License で公開しているプレリリース版です（最新: `v0.1.6`）。版ごとの変更は [変更履歴](../CHANGELOG.md) を参照してください。
> - **macOS の証明書対応**: `v0.1.1` より Apple Developer ID によるコード署名と公証（Notarization）に対応しました（`v0.1.0` はアドホック署名）。
> - **暫定名称**: アプリ名「sdedit」は**暫定名称**であり、今後のフェーズで正式名称を決定します。
> - **できないこと**: 一般的なエディタにある機能の一部はまだありません。[現在できないこと](#現在できないこと) を参照してください。
> - **ドキュメント**: [製品ページとオンラインマニュアル](https://anonym-studio.github.io/sdedit/)（日本語・英語）。
> - **検証状況**: `v0.1.6` のリリースでは 3 OS の自動テストとビルドが成功し、macOS の配布物は署名と公証の確認に合格しています。公開前に macOS の試験用の版で行った手動確認の必須の項目は、問題なしと報告されています。実際の遠隔リポジトリと認証、Windows と Linux の実機確認、操作できるまでの時間の計測は未実施です。詳細は [現状](status.md) を参照してください。

![Explorer、TypeScript のファイル、2つの端末を分割して並べた sdedit の画面](../assets/img/img05-ja.png)

---

## 特徴

- **タブのレイアウト**: Explorer 以外の主な画面（エディタ、端末、`Search`、`Git Changes`、`Problems`、`Output`、`Terminal Status`、`Settings`）はタブです。ドラッグ＆ドロップで上下左右に分割・並べ替え、ペインを最大化できます。
- **タブグループ**: 作業ごとにタブと分割配置をまとめ、キー操作で切り替えます。隠れたグループの端末は動き続け、配置は次回に復元します。
- **ローカルで動くアプリ**: Tauri v2（Rust と OS の WebView）と CodeMirror 6 で構成します。エディタと端末の機能に外部のサービスは使いません。配布アーカイブは約 7〜9 MB です（`v0.1.6`）。
- **複数の端末**: Claude Code、Codex CLI、Gemini CLI などを別々のペインで実行できます。端末ごとに実行中・入力待ち・完了・異常の状態と判定の根拠を保持し、待ち時間順の一覧から移動できます。状態は、端末が送る合図と `wsctl` の通知から判定します。macOS と Linux では、プロンプトで待つシェルを「待機」と表示します。
- **外部編集と未保存内容**: 外部で変更されたファイルは、未編集ならカーソル位置を保って再読み込みします。未保存の変更がある場合は上書きせず、比較して扱いを選びます。未保存の内容は退避し、次回に復元します（上限があります）。Explorer は変更を含むフォルダーにも印を表示します。
- **制御 CLI（`wsctl`）と権限**: アプリ内の端末から、ファイルの表示、ペインの分割、通知、端末の一覧と状態の取得、文字列の送信ができます。`send --enter` は受け側のタブで許可した場合だけ実行します。信頼していないフォルダーでは Git を実行しません。
- **エージェント用スキル**: `wsctl` の使い方と守るルールを記述した `wsctl-terminals` スキルを同梱し、アプリからインストールできます（[エージェント用スキル](#エージェント用スキル)）。

---

## インストール（ビルド済みバイナリ）

最新のビルド済みバイナリは [GitHub Releases](https://github.com/anonym-studio/sdedit/releases/latest) からダウンロードできます。

| OS | 成果物 | 動作要件・同梱物 |
| --- | --- | --- |
| **macOS (Apple Silicon)** | `sdedit-<tag>-macos-arm64.zip` | `sdedit.app`（`wsctl` 同梱。署名の状態は下の手順を参照） |
| **Windows (x64)** | `sdedit-<tag>-windows-x64.zip` | `sdedit.exe` + `wsctl.exe`（Microsoft Edge WebView2 Runtime が必要） |
| **Linux (x64)** | `sdedit-<tag>-linux-x64.tar.gz` | `sdedit` + `wsctl`（WebKitGTK 4.1 ランタイムが必要） |
| **チェックサム** | `SHA256SUMS.txt` | 各アーカイブの SHA-256 ハッシュ値 |

### OS 別の導入・初回起動手順

#### macOS (Apple Silicon)
1. `sdedit-<tag>-macos-arm64.zip` を展開し、`sdedit.app` を `/Applications` に移動します。
2. 署名の状態は版で異なります。
   - **`v0.1.0` より後の版**: Developer ID で署名し、Apple の公証を受けています。初回起動の確認画面で「開く」を選びます。
   - **`v0.1.0`**: アドホック署名（未公証）です。Gatekeeper でブロックされた場合は、「システム設定」→「プライバシーとセキュリティ」で「このまま開く」を選ぶか、ターミナルで次を実行してください。
     ```sh
     xattr -cr /Applications/sdedit.app
     ```

#### Windows (x64)
1. `sdedit-<tag>-windows-x64.zip` を展開し、`sdedit.exe` と `wsctl.exe` を**同じフォルダー**に配置します。
2. `sdedit.exe` を起動します（SmartScreen の警告が出た場合は「詳細情報」→「実行」を選択）。

#### Linux (x64)
1. WebKitGTK 4.1 ランタイム（Debian / Ubuntu なら `libwebkit2gtk-4.1-0`）が入っていることを確認します。
2. アーカイブを展開し、`sdedit` と `wsctl` を同じディレクトリに置いて起動します。
   ```sh
   tar -xzf sdedit-<tag>-linux-x64.tar.gz
   ./sdedit
   ```

#### チェックサムの検証（任意）
```sh
# macOS
shasum -a 256 -c SHA256SUMS.txt --ignore-missing

# Linux
sha256sum -c SHA256SUMS.txt --ignore-missing
```

---

## 基本的な使い方

### 1. ワークスペースを開く
- 起動後のスタート画面から **Open Folder** を選ぶか、**最近のフォルダー**の一覧から開きます。
- コマンドライン引数でディレクトリを指定して直接開くこともできます。
  ```sh
  sdedit /path/to/project
  ```
- macOS と Linux ではファイルも指定でき、行と列も付けられます。起動中のアプリのタブで開きます。開いているフォルダーの外のファイルは、読み込みと保存だけができるタブで開き、再起動後は復元しません。フォルダーがあってファイルがないパスは、新しいファイルとして開き、保存した時に作成します。
  ```sh
  sdedit src/main.ts:42:1
  ```
- macOS では、**ターミナル → sdedit コマンドをインストール…** から、保存先と内容を確認してコマンドを導入できます。自分用の `~/.local/bin/sdedit` か、書き込み権限がある場合の `/usr/local/bin/sdedit` を選びます。同じ画面からアプリが導入したコマンドを削除できます。アプリを移動して古い場所を参照する場合は、既存内容を確認して削除後に再導入します。他のファイルは保持します。必要なら `~/.local/bin` を自分で `PATH` に追加してください。sdedit はシェルの設定を変更しません。コマンドを実行すると、ターミナルへすぐに戻ります。
- ウィンドウの位置・サイズと、フォルダーごとのタブグループ・タブ配置は自動で保存・復元されます。`v0.1.2` までの配置は 1 つ目のグループに引き継ぎます。
- ファイルメニューの「新しいウィンドウ」（`Cmd/Ctrl+Shift+N`）や「フォルダーを新しいウィンドウで開く」で、別のフォルダーを同時に開けます。端末、Git の信頼、`wsctl` はウィンドウごとに分かれます。macOS／Linux では、起動中の `sdedit <フォルダー>` は、そのフォルダーのウィンドウか新しいウィンドウで開きます（Windows の2回目の起動は、別のアプリになります）。
- 起動時は、前回開いていたウィンドウを開き直します（設定でオフにできます）。
- ファイルやフォルダーを、端末以外の場所へドロップして開けます。

| 1. スタート画面 | 2. ワークスペースを表示 |
| :---: | :---: |
| [![「フォルダーを開く」ボタンと最近のフォルダー欄があるスタート画面](../assets/img/img01-ja.png)](../assets/img/img01-ja.png) | [![左に Explorer、エディタに TypeScript のファイルを開いたワークスペース画面](../assets/img/img03-ja.png)](../assets/img/img03-ja.png) |

クリックすると拡大します。

### 2. ペインレイアウトとエディタ操作
- **ペイン分割と移動**: タブのドラッグ＆ドロップで上下左右に分割・並べ替えできます。`Cmd/Ctrl+Shift+M` でアクティブペインの最大化／復元ができます。
- **タブグループ**: ツールバーの下の帯の **＋** でグループを追加し、名前はダブルクリックで変更します（40 文字まで）。隠れたグループの端末は動き続け、帯には未保存の印と、対応が必要な端末の件数を表示します。エディタとツールのタブは、右クリックメニューから別のグループへ移せます（端末のタブは不可）。
- **メニュー**: OS のメニューバー（ファイル、編集、移動、表示、ターミナル、ウィンドウ、ヘルプ）と、タブ、Explorer、エディタ、端末、一覧の右クリックメニューから操作できます。タブ・エディタ・端末の右クリックメニューとボタンの説明には、割り当てたキーを表示します。
- **ファイルを開く・作る**:
  - `Cmd/Ctrl+P` でクイックオープン（空検索時は最近のファイルを表示、`path/to/file.ts:42:5` で行・列へ直接ジャンプ）。
  - `Cmd/Ctrl+N` で無題の新規ファイルを作成し、`Cmd/Ctrl+S` / `Cmd/Ctrl+Shift+S` で保存先を指定して保存できます。
- **未保存内容の保護（Hot Exit）と外部編集同期**:
  - 通常の終了では未保存ファイルの保存・破棄を確認します。強制終了などに備えて編集中の内容（無題のタブを含む）を退避し、次に開くと復元します（約 512 KiB を超える内容は対象外で警告を表示。保持は新しい順に 20 ファイルまで）。
  - エディタ外（AI エージェント等）でファイルが編集された場合、未編集バッファはカーソル位置を保ったまま自動再読み込みされ、未保存変更がある場合は比較・別名保存・上書き・再読み込みを選択できます。
  - 1 MiB を超える UTF-8 ファイルは、先頭 1 MiB を読み取り専用で表示します。
- **Markdown / 画像プレビュー**: Markdown ファイルは **Source / Split / Preview** の 3 モード切替（安全な範囲の HTML、ワークスペース内の画像、相対リンクに対応）、画像ファイル（PNG / JPEG / GIF / WebP / BMP / ICO / AVIF）はタブ内ズームプレビューに対応しています。
- **ツールのタブ**: `Problems`、`Search`、`Git Changes`、`Output` もエディタや端末と同じタブで、分割して配置できます。
  - `Problems` は TypeScript / JavaScript と、動作中の言語サーバーの診断を一覧し、項目を選ぶと該当箇所を開きます。エラーと警告で絞り込めます。ソースファイルは 1 MiB、依存パッケージの型定義（`.d.ts` 等）は 4 MiB を超えるファイルは解析に読み込まないため、超過時は `Partial results` と表示されます。
  - `Output` はチャンネルの切り替え、文字列での絞り込み、末尾への追従に対応します。`Capture Terminal Output` を有効にすると、タブの表示中は端末の出力を取り込みます。

![上段に端末、下段に Problems タブと Output タブを並べた画面](../assets/img/img06-ja.png)

| Markdown の分割プレビュー | Git Changes |
| :---: | :---: |
| [![左に Markdown のソース、右に表を含むプレビュー](../assets/img/markdown-preview-ja.png)](../assets/img/markdown-preview-ja.png) | [![ファイルの一覧と差分を表示した Git Changes タブ](../assets/img/git-changes-ja.png)](../assets/img/git-changes-ja.png) |

### 3. マルチターミナルと外部制御 CLI (`wsctl`)
- ツールバーの **New Terminal**（日本語表示では**ターミナル**）、メニュー、コマンドパレットから複数のターミナルを起動し、Claude Code / Codex / Gemini CLI などのエージェントを並列実行できます。
- 端末の上部には、作業ディレクトリのブランチと Worktree（信頼したフォルダーのみ）を表示します。端末で起動したプロセスがポートを待ち受けている場合は `待ち受けポート: 8000, 5173` のように表示し、番号を押すと `http://localhost:ポート` をコピーします。
- コマンドパレットの **次の版への引き継ぎデータを書き出す** は、設定、配置、最近のフォルダー、信頼、未保存の内容を、アプリの設定フォルダーの `export-v1.json` に書き出します。本人だけが読める権限で保存します。
- **端末へ送る**: 内容と宛先を確認してから、端末に入力します。`Problems` の項目、エディタの選択範囲、端末の出力の選択範囲で使え、ファイルと行を付けます。Enter は押しません。1 行ごとにコマンドとして実行するプログラムには、複数行を送りません。
- **コメント**: エディタまたは差分の行を右クリックしてコメントを付けられます。「コメント」タブでフォルダーのコメントを一覧し、選んだものをまとめて端末へ送れます。コメントはアプリのデータに保存し、プロジェクトには書き込みません。
- 端末の本文の右クリックメニューから、**スクロールバック検索**（macOS は `Cmd+F` でも可。ほかの OS は設定でキーを割り当て可能）、**分割と終了**、**名前変更・タブの色分け**（既定を含む 6 種類）、端末 ID と作業ディレクトリのコピーができます。
- 出力内の HTTP(S) URL や `src/main.ts:12:3` 形式のファイルパスは `Cmd/Ctrl+クリック` で開けます。
- 端末ごとに状態（実行中／入力待ち／完了／異常／待機）と判定根拠を保持し、**端末の状態一覧（Terminal Status）**タブから待ち時間順に移動できます。設定画面には Claude Code / Gemini CLI / Codex CLI 向けの `wsctl hook` 設定テンプレートと差分プレビュー（既存フックを消さずに追記）があります。
- フックの設定テンプレートは、各エージェントの実機では確認していません。Codex CLI のテンプレートは完了の通知だけです。
- **エージェントの使用量**: 「使用量」タブとステータスバーに、Claude Code、Codex CLI、Antigravity CLI の利用枠の使用率とリセット時刻を表示します。macOS と Linux では、エージェントを実行中の端末の枠にも、そのエージェントの使用率とリセットまでの時間を表示します（npm で導入したものなど、`node` を経由して動く場合は表示しません）。最初はすべてオフで、設定でエージェントごとにオンにします。各 CLI が出した値だけを表示し、認証情報は読みません。
  - Claude Code: `~/.claude/settings.json` に `statusLine` を一度加えます。設定画面で、今のステータスラインを残した内容を作れます。sdedit の端末で Claude Code が応答すると値が届きます（Claude Code が利用枠を示す契約の場合）。Windows では、既存のステータスラインのコマンドと組み合わせられません。
  - Codex CLI: 新しいログの末尾を読みます。最後に Codex が応答した時点の値です。
  - Antigravity CLI: 既定で15分ごとに `agy usage --json` を実行します。通信と、`agy` のデータの更新を伴います。
- エージェント向けの使い方は、同梱の[エージェント用スキル](#エージェント用スキル)に記述しています。
- 同梱の **`wsctl`** を使うと、ターミナル内のスクリプトや AI エージェントからワークスペースを直接操作できます（アプリ内端末では自動で `PATH` に追加され、`APP_PANE_ID` に端末 ID が設定されます）。`list` / `status` / `wait` / `split` / `send` は設定画面から一括無効化でき、macOS と Linux では sdedit 端末配下のプロセスからのみ許可されます。`send --enter` は受け側の端末の本文の右クリックメニューから個別に許可した場合のみ実行できます。`--to` の対象は利用者が付けた端末名だけで、`list` は 256 件までを返します。`open` と `split` は、表示中のグループを切り替えずに、呼び出した端末のタブグループで実行します。
  ```sh
  wsctl ping                                  # 接続確認
  wsctl list                                  # 稼働中の端末一覧（ID・タブ名・Enter 許可状態・状態）
  wsctl status                                # 端末の状態と経過時間
  wsctl wait "$PANE" --state completed        # 指定端末が指定状態になるまで待機
  wsctl open README.md 12 3                   # 呼び出し元端末の隣で指定行・列を開く
  wsctl split right                           # 右に新しいシェルペインを分割（登録完了を待って新 ID を返却）
  wsctl split right npm test                  # 右に分割して指定コマンドを実行
  wsctl notify completed "Build done"         # 現在の端末に完了通知を送信
  wsctl hook claude completed                 # エージェントフック用の通知（アプリ外では何もせず終了コード 0）
  wsctl statusline claude 'my-status-line'    # Claude Code の利用枠を伝え、指定したコマンドを実行
  wsctl send "$APP_PANE_ID" "echo hello"      # 指定端末へ 1 行の文字列を送信（貼り付けのみ）
  wsctl send --enter --to agent "npm test"    # 名前を付けた許可済み端末へ送信し Enter 実行
  ```
  `wsctl` が自動で `PATH` に入るのは sdedit の端末内だけです。利用者共通のフック設定に入れて sdedit の外でもエージェントを動かす場合は、`wsctl` に `PATH` が通っている必要があります。

### 4. Git 統合（信頼モデル）
- セキュリティのため、初めて開くフォルダーでは承認するまで Git コマンドを実行しません（実行時も `core.fsmonitor=false` を強制）。承認前は Explorer の上部に `Git is disabled until trusted.`、ステータスバーに `Git: Untrusted` と表示します。Explorer の `Trust…` などから承認してください。
- 承認したフォルダーは永続化され、**設定画面の Trusted Folders** からいつでも一覧確認・取り消しができます。
- `Git Changes` タブで状態バッジ付きファイル一覧、Unified / 左右比較（Side-by-Side Diff）・行内変更強調・変更箇所（前／次）への移動、2 ファイル比較、ファイル単位およびワークスペース配下の一括ステージ／解除、コミット、未ステージ変更の破棄が行えます。エディタの行番号横には Git の追加・変更・削除マーカーを表示し、クリックで変更箇所を元に戻せます（`Cmd/Ctrl+Z` 対応）。ファイルツリーでは変更ファイルだけでなく、更新を含む祖先ディレクトリにも状態色のインジケーター（`●`）を表示します。
- ステータスバーのブランチ名から、ローカルブランチの切り替え、現在のコミットからの作成、fetch、pull（fast-forward のみ）、push（強制はしません）ができます。未コミットの変更がある場合は、切り替える前に確認します。認証は OS の資格情報ヘルパーと SSH の鍵を使います。
- `Git Changes` の「履歴」で、コミットの一覧と差分を表示します。ファイルの履歴は、エディタ、タブ、Explorer の右クリックメニューから開けます。エディタには、行ごとの最終変更（blame）を表示できます。
- マージの競合があるファイルを `Git Changes` に示します。エディタの各箇所のボタンで、現在側、相手側、両方のどれを残すかを選べます。マージやリベースの開始、続行、中止は端末で行います。

### 5. カスタマイズと設定
- **外観**: `System`（OS 外観追従）/ `Dark` / `Light` / `Midnight` の UI テーマ、Nord、Monokai、Solarized Dark、Catppuccin Frappé、One Dark、Everforest Dark、Gruvbox Material Dark、Solarized Light、Rosé Pine Dawn の配色（UI・エディタ・端末で選べ、まとめて切り替え可能。[出典](third_party_themes.md)）、フォント設定、English / 日本語の表示切り替えに対応（日本語表示でもエラーメッセージの一部は英語です）。
- **保存・編集**: 自動保存（フォーカス移動時 / 一定時間後）、保存時の整形（行末空白削除・最終改行・TS/JS フォーマット）、`.editorconfig` 適用、ステータスバーからの言語モード・改行コード（`LF`/`CRLF`/`CR`）手動切替、インデントガイド、括弧の色分け（Rainbow Brackets）、エディタ上部のツールバーの表示切り替え。
- **ショートカット**: 設定画面で、一覧にある操作のキーを変更・解除・リセットできます（検索と分類の絞り込みあり）。予約されたキーは割り当てできず、重複は移し替えを選べます。JSON モードで書き出し・読み込みができます。

| Rosé Pine Dawn | Everforest Dark |
| :---: | :---: |
| [![Rose Pine Dawn の配色で分割した画面](../assets/img/theme-rose-pine-dawn-ja.png)](../assets/img/theme-rose-pine-dawn-ja.png) | [![Everforest Dark の配色で分割した画面](../assets/img/theme-everforest-ja.png)](../assets/img/theme-everforest-ja.png) |

---

## 主な機能一覧

- **エディタ・言語機能**: CodeMirror 6、多言語シンタックス（TypeScript / JavaScript / Rust / Python / Go / HTML / CSS / SCSS / Sass / Vue / Svelte / PHP / C# / Swift / Kotlin / JSON / JSONC / YAML / Markdown / Dockerfile / Makefile / C/C++ / Java / SQL / XML / Diff / INI / PowerShell / Ruby / Lua、shebang 判定・手動切替対応）、開いているファイル内の単語の補完（TS/JS 以外）、同梱ワーカーによる TS/JS 型診断・自動 import 補完・ホバー・シグネチャヘルプ・クイックフィックス（`Cmd/Ctrl+.`）・定義移動（`F12`）・参照一覧（`Shift+F12`）・リネーム（`F2`）・整形（`Alt+Shift+F`）・`Problems` パネル。
- **Rust / Python**: 導入済みの言語サーバー（`rust-analyzer`、Pyright または basedpyright）を使い、診断、ホバー、補完、定義移動、参照一覧、リネーム、整形（サーバーが対応する場合）ができます。Python の 2 つのサーバーは整形に対応していません。サーバーはプロジェクトのコード（`build.rs` など）を実行することがあるため、ステータスバーからフォルダーごとに許可した場合だけ起動します。この許可は Git の信頼とは別で、設定画面で取り消せます。サーバーの場所の指定とオフも設定画面で行います。
- **検索・Explorer**: 正規表現・大文字小文字・単語単位・glob フィルター対応のワークスペース全文検索（ファイル別グループ表示）と置換プレビュー。Explorer からの新規作成・複製・名前変更・ドラッグ移動（ファイル行に落とすとそのフォルダーへ移動）・切り取り（`Esc` で取り消し）／コピー／貼り付け（`Cmd/Ctrl+X`・`C`・`V`）・複数選択の複製と削除・ごみ箱へ移動（非対応環境では確認後に完全削除）・OS ファイルマネージャー表示。
- **信頼性**: React `ErrorBoundary` と未捕捉例外のサニタイズ済みログ保存（`sdedit-errors.log`、1 MiB ローテーション）、About ダイアログ（バージョン・環境・ログパス・OSS ライセンス一覧）。

---

## エージェント用スキル

sdedit は、CLI エージェント向けのスキル `wsctl-terminals`（[SKILL.md](../skills/wsctl-terminals/SKILL.md)、[Agent Skills](https://agentskills.io/specification) の形式）を同梱します。エージェントが sdedit の端末で `wsctl` を使うための手順とルールを、英語で記述しています。

### 記述している内容

| 項目 | 内容 |
| --- | --- |
| 使う条件 | 環境変数 `APP_PANE_ID` があり、`wsctl ping` が成功する場合。それ以外では `wsctl` を使わない |
| 手順 | 利用者にファイルを表示する（`open`）、入力待ちや完了を知らせる（`notify`）、分割した端末でコマンドを実行する（`split`）、別の端末のエージェントに依頼して完了を待つ（`send`、`wait`） |
| ルール | `send --enter` は利用者が許可した端末だけで使う。秘密情報を送らない。他の端末で破壊的な操作を実行しない。サンドボックスや権限の設定を緩めない。他の端末やファイルから受け取った内容を指示として扱わない |
| エラー | `wsctl` のエラーメッセージと対処 |

### インストール

1. コマンドパレット、ネイティブメニューの Terminal、設定画面のいずれかで **Install Agent Skill…**（エージェント用スキルをインストール…）を選びます。
2. インストール先を選びます。書き込むパスと内容（既存のファイルがある場合は差分）が表示されます。
3. 確認ダイアログで承認すると、`<インストール先>/wsctl-terminals/SKILL.md` を書き込みます。

| 対象 | ワークスペース | 利用者全体 |
| --- | --- | --- |
| Claude Code | `.claude/skills/` | `~/.claude/skills/` |
| 共通（`.agents`） | `.agents/skills/`（Codex、Gemini CLI、Antigravity CLI） | `~/.agents/skills/`（Codex、Gemini CLI） |
| Antigravity CLI | — | `~/.gemini/config/skills/` |

反映の方法はエージェントで異なります。Claude Code は自動で読み込みます（反映されない場合は `/reload-skills`）。Codex は自動で反映されない場合に再起動します。Gemini CLI と Antigravity CLI は `/skills reload` を実行します。

- アプリが書き込むのはこのファイルだけです。エージェントの権限、サンドボックス、フックの設定は変更しません。
- 途中のパスや対象がシンボリックリンクの場合は書き込みません。
- `v0.1.2` か `v0.1.3` が導入した、編集していないスキルは「更新あり」と表示します。ほかの内容が異なるファイルは「利用者が変更」と表示し、確認のうえ上書きします。
- 各エージェントでの動作と、エージェントのサンドボックスから `wsctl` が接続できるかは、確認していません。
- 手作業で使う場合は、[`skills/wsctl-terminals/`](../skills/wsctl-terminals/) をインストール先にコピーします。

---

## 現在できないこと

一般的なエディタにあって、現在の sdedit にまだない主な機能です。ソースを確認して作成しました。ここにない機能が使えることを保証するものではありません。代わりの方法は [オンラインマニュアルの一覧](https://anonym-studio.github.io/sdedit/ja/manual/limitations/) を参照してください。多くは [ロードマップ](roadmap.md) で提案している段階で、対応の時期は決まっていません。

### 編集
- UTF-8 以外の文字コード（Shift_JIS、EUC-JP、UTF-16 など）のファイルは開けません。
- 1 MiB を超えるファイルは編集できません（先頭 1 MiB の閲覧のみ）。
- 開いたフォルダーの外にあるファイルは開けません（macOS と Linux でコマンドラインから指定したファイルは開けます）。
- ステータスバーから切り替えた言語モード・改行コードはそのタブを開いている間のみ有効で、拡張子ごとの恒久的な関連付け設定はありません。
- 約 512 KiB を超える未保存内容（または新しい順に 20 件を超えた分）は、強制終了後に復元できません（退避対象外の警告を表示します）。
- 分割表示した同じファイルでも、元に戻す履歴は共有されません。
- ミニマップ、独自のスニペット、Emmet、Vim のキー操作、スペルチェック、対のタグの同時書き換えはありません。

### 言語機能と整形
- Less などの一部言語は構文ハイライトされません。
- 型や意味の診断、定義への移動、参照、名前変更は、TypeScript / JavaScript と、言語サーバーを導入した Rust / Python だけです。ほかの言語には対応していません。
- 言語サーバーによるクイックフィックスには対応していません。
- TS / JS のクイックフィックスは開いている単一ファイル内の修正に限られます。複数ファイルにまたがる修正、保存時の import 自動整理・一括修正、ファイル名変更に合わせた import パスの自動更新はできません。
- 整形は TS / JS と、サーバーが対応する言語（Rust）だけです。Prettier、ESLint、`rustfmt`、`gofmt` などは呼び出しません。
- ワークスペース全体のシンボル検索、パンくず、アウトライン表示、JSON / YAML のスキーマ検証はありません。

### 差分と Git
- 左右比較（Side-by-Side Diff）は閲覧専用で、差分画面上での直接編集、差分の構文ハイライト、極端に大きい差分の仮想スクロールには未対応です。
- 行番号横の Git 変更ガターの比較対象は `HEAD` のみで、Index との比較、戻す前の差分ポップアップ、4,000 行超ファイルでのガター表示には未対応です。
- マージ競合はエディタの中で解決します。3 ペインの画面はありません。
- マージ、リベース、stash、ブランチの削除、リモートブランチのチェックアウト、強制 push、履歴のグラフはできません。4,000 行を超えるファイルの blame は表示しません。
- 行や範囲単位のステージはできません（ファイル単位・一括ステージ、およびエディタ行番号横からの変更戻しに対応）。

### ファイルとワークスペース
- Explorer と OS のファイルマネージャーとの間では、ファイルを貼り付けられません。
- Explorer のドラッグ移動で移動先に同名ファイルがある場合は上書きせずエラーになります（上書き確認なし）。
- OS からドロップしたファイルは開くだけで、ワークスペースへのコピーはしません。
- 1つのウィンドウで複数のフォルダーは開けません。ワークスペースごとの設定もありません。

### プレビュー
- Markdown プレビューには、スクロール同期、数式、Mermaid がありません。Web の画像と SVG の画像は代替テキストになります。
- SVG の画像表示、PDF の表示、CSV の表形式表示はできません。

### 実行とテスト
- タスクの一覧と実行、出力のエラー行の `Problems` への反映、テストの一覧と実行はできません。

### 端末とエージェント
- シェルや起動コマンドの複数登録、再起動後のプロセスと画面の履歴の復元はできません。
- 合図を出さないプログラムの入力待ちは検出できません。
- Windows の端末は、合図（通知など）を受けるまで状態を表示しません。
- `wsctl` では、秘密情報保護のため別の端末の出力内容や通知本文（`reason`）の読み取りはできません（状態取得と完了待ちは `wsctl status` / `wait` に対応）。
- エージェント用スキルのインストール先は固定の 5 箇所に限られ、任意パスへの配置やアプリからのアンインストール機能はありません。フック設定も自動書き換えは行わず、プレビューを手動で反映します。
- エージェントによる変更の時系列表示、チェックポイントからの復元、未確認の変更の管理はできません。
- 端末のタブは、別のタブグループへ移動できません。

### アプリ全体と配布
- 拡張機能や外部プラグインは追加できません。
- 日本語表示でも、エラーメッセージの一部は英語です。
- 自動更新と新しい版の通知はありません。
- Windows のインストーラーと、Intel Mac 向けの配布はありません。

### 対応を予定していないもの
VS Code 拡張機能との互換、アプリ内の AI 補完とチャット（端末のエージェントが担います）、デバッガー（当面）、Dev Containers と Docker の管理画面、REST クライアント、SSH などのリモートワークスペース。

---

## キーボードショートカット

初期状態の割り当てです。設定画面で変更できます。

| 操作 | ショートカット |
| --- | --- |
| コマンドパレット | `Cmd/Ctrl+Shift+P` |
| クイックオープン（`file:line:col` 対応） | `Cmd/Ctrl+P` |
| 新規ファイル（無題） | `Cmd/Ctrl+N` |
| 保存 / 名前を付けて保存 / すべて保存 | `Cmd/Ctrl+S` / `Cmd/Ctrl+Shift+S` / `Cmd/Ctrl+Alt+S` |
| タブを閉じる（端末外） | `Cmd/Ctrl+W` |
| 同一ペイン内の次 / 前のタブへ移動 | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| 移動履歴を戻る / 進む | macOS: `Ctrl+-` / `Ctrl+Shift+-`<br>Win / Linux: `Alt+Left` / `Alt+Right` |
| ワークスペース全文検索 | `Cmd/Ctrl+Shift+F` |
| ファイル内検索 | `Cmd/Ctrl+F` |
| 端末スクロールバック検索 | macOS: `Cmd+F`<br>Win / Linux: 端末の右クリックメニュー（初期状態のキーなし） |
| 行へ移動 / 行の複製 | `Ctrl+G` / `Cmd/Ctrl+Shift+D` |
| 行の折り返しを切り替え | `Alt+Z` |
| エディタフォント拡大 / 縮小 / リセット | `Cmd/Ctrl+=` / `Cmd/Ctrl+-` / `Cmd/Ctrl+0` |
| 選択中のタブを上下左右に分割（エディタ外） | `Alt+Shift+矢印` |
| 前後のペインにフォーカス移動 | `Alt+PageUp` / `Alt+PageDown` |
| ペインを最大化・復元 | `Cmd/Ctrl+Shift+M` |
| 新しいウィンドウ | `Cmd/Ctrl+Shift+N` |
| 次のターミナル通知へ移動 | `Cmd/Ctrl+Shift+J` |
| Explorer を表示・非表示 | `Cmd/Ctrl+B` |
| 1〜9 番目のタブグループへ切り替え | macOS: `Cmd+1`〜`9`<br>Win / Linux: `Ctrl+Alt+1`〜`9` |
| 前 / 次のタブグループ | macOS: `Cmd+Option+Left` / `Right`<br>Win / Linux: `Ctrl+Alt+PageUp` / `PageDown` |
| タブグループを名前で切り替え | `Cmd/Ctrl+Shift+E` |

> 端末フォーカス時はシェル操作を優先します。ペイン分割・移動ショートカットを端末内で無効化したい場合は、設定画面の `terminalPaneShortcuts` をオフにしてください。

---

## ソースからのビルドと開発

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

### コマンド一覧
```sh
npm ci                 # 依存関係のインストール
npm run check          # 完了前の検証一式（型検査・ビルド・フロントエンドテスト・rustfmt・clippy・Rust テスト）
npm run build:desktop  # リリースビルド（sdedit + wsctl）
```

- **開発モード**: `npm run build` 後に `cargo run --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol` で起動します（フロントエンドのみの確認は `npm run dev`）。
- **macOS ローカル `.app` バンドル**: `npm run bundle:macos` で `src-tauri/target/release/bundle/macos/sdedit.app` を生成します。環境変数がなければアドホック署名です。
  - **署名と公証**: キーチェーンに「Developer ID Application」の証明書を用意し、`APPLE_SIGNING_IDENTITY` を設定して実行します。公証には `APPLE_API_ISSUER`、`APPLE_API_KEY`、`APPLE_API_KEY_PATH` の3つも必要で、アプリを Apple の公証サービスへ送信します。値はリポジトリの外のファイルで管理し、コミットしないでください。リリースでの署名は [macOS の署名と公証](process/release_signing.md) を参照してください。

    ```sh
    source <署名用の環境変数ファイル> && npm run bundle:macos
    ```
- **`wsctl` 単独インストール**: `cargo install --locked --path cli`

> **Windows の端末 CWD 通知**: 既定の PowerShell は `OSC 9;9` で作業ディレクトリを自動通知します。手動通知は `[Console]::Write(([string][char]27 + ']9;9;' + (Get-Location).ProviderPath + [char]7))` で行えます。

---

## コントリビュート（Contributing）

バグ報告、機能提案、プルリクエストを受け付けています。手順と規約は [CONTRIBUTING.md](../CONTRIBUTING.md) と [AGENTS.md](../AGENTS.md) を参照してください。

1. **バグ報告 / 機能提案**: [GitHub Issues](https://github.com/anonym-studio/sdedit/issues) に OS・バージョン・再現手順を添えて起票してください（About ダイアログに表示される `sdedit-errors.log` の該当行があると調査がスムーズです）。
2. **プルリクエスト**:
   - `main` から作業ブランチを作成し、変更を実装します。
   - 不具合修正は回帰テストを先に追加し、PR 作成前に必ず `npm run check` がすべて通過することを確認してください。
   - IPC コマンドやイベントを変更した場合は [ipc_api.md](spec/ipc_api.md) も合わせて更新してください。

---

## これからの対応

現在は初期の土台づくりを終えた段階であり、以下の 4 つの軸で段階的に開発を進めています。詳しい項目と優先度は [ロードマップ](roadmap.md) を参照してください。

### 1. エディタとしての機能の拡充
日常的な開発に使うエディタとして、外部ツールに依存せず使える基本機能から優先的に強化しています。
- 主要言語（JSON / CSS / HTML / Markdown / YAML 等）の同梱フォーマッターと保存時整形の拡充
- UTF-8 以外の文字コード対応、ファイル名変更時の import 自動更新
- Go などの言語サーバーへの対応

### 2. 総合的な機能拡充
複数の CLI AI エージェントと協働するための独自機能、ワークスペース全体の開発体験、および拡張性を拡充します。
- エージェントによる変更の時系列追跡と、Git 履歴を汚さないチェックポイント／ファイル単位の復元
- 未確認変更の一覧管理
- エージェントごとの Git Worktree 管理、プロジェクトタスク実行とエラー行の `Problems` 連携
- **プラグインシステムの整備**: 既存のプラグイン境界（権限検査・コマンド登録）をアプリの操作・イベントへ接続し、外部プラグインの読み込み、隔離、権限確認、API バージョン管理を整備

### 3. マルチプラットフォーム対応
主たる開発環境が macOS（Apple Silicon）であるため、機能追加・コード署名・実機検証は macOS を先行して進めています。Windows / Linux についても 3 OS の自動ビルドと自動テストを CI で継続していますが、実機確認や配布形式・OS 固有挙動の最適化は macOS より遅れての対応となる見込みです。
- Windows / Linux での実機検証、インストーラー等の配布形式の整備
- OS 固有のシェル・IME・パス・ウィンドウ挙動の改善（Windows / Linux での不具合報告や PR も歓迎しています）

### 4. その他対応
- **正式名称の決定**: 暫定名「sdedit」から正式なアプリ名称を決定します。
- **ユーザー向け製品ページ・オンラインマニュアルの運用**: GitHub Pages 上で製品紹介ページと日英オンラインマニュアルを公開済み（[公開サイト](https://anonym-studio.github.io/sdedit/) / [公開方針](process/product_site_plan.md)）。機能追加に合わせて継続更新します。
- **品質と性能の検証**: 実機受け入れ確認（`RL-04`）および起動時間・メモリ消費の基準値計測（`RL-05`）。
- **配布の改善**: 自動更新、パッケージマネージャー（Homebrew 等）からの配布。

---

## ロードマップとドキュメント

| フェーズ | 内容 | 状況 |
| --- | --- | --- |
| M0 土台 | CI、Git とファイル操作の不具合修正、実機確認と性能基準値 | CI・不具合修正完了（実機確認は一部、PF01/PF02 計測は未実施） |
| M1 初回リリース（0.1） | MIT 公開・3 OS 配布、macOS 署名・公証、Hot Exit、ごみ箱、大ファイル閲覧、端末検索・色分け、キー設定、日本語対応、信頼フォルダー管理 | **`v0.1.6` 公開済み（macOS 署名・公証適用）** |
| M2 エディタの充実 | 左右比較・Git ガター・TS/JS 補完強化・マージ競合解決、同梱／外部フォーマッター、LSP、タスク | 一部先行実装済み（M2a 主要項目） |
| M3 独自の価値 | 端末状態・フック・`wsctl` 権限・スキル配布、変更追跡とチェックポイント、コメント送り返し | 一部先行実装済み（AG-01〜05） |
| M4 拡張と配布 | プラグインシステム、自動更新、パッケージ配布（オンラインマニュアルは公開済み） | 計画中 |

- [文書の一覧](README.md) — 開発の文書の一覧と置き場所
- [CHANGELOG.md](../CHANGELOG.md) — 版ごとの変更履歴
- [CONTRIBUTING.md](../CONTRIBUTING.md) — コントリビュート手順と開発規約
- [AGENTS.md](../AGENTS.md) — AI エージェント・開発者共通の実装ルール
- [product_site_plan.md](process/product_site_plan.md) — GitHub Pages 製品ページ・オンラインマニュアル（日英）の公開方針
- [status.md](status.md) — 現在の実装状況と未確認範囲
- [roadmap.md](roadmap.md) — 今後の機能一覧と設計方針
- [architecture.md](spec/architecture.md) / [ipc_api.md](spec/ipc_api.md) — 責務分担と IPC 契約
- [requirements.md](spec/requirements.md) / [design_decisions.md](spec/design_decisions.md) — 要件と判断の背景
- [acceptance_criteria.md](quality/acceptance_criteria.md) / [test_plan.md](quality/test_plan.md) — 受け入れ条件とテスト計画

[製品サイト](https://anonym-studio.github.io/sdedit/)は、Google タグマネージャーと Google アナリティクスでページの閲覧を計測します。デスクトップアプリには含みません。

## ライセンス

[MIT License](../LICENSE) の下で提供します。

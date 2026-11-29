# 変更履歴

sdedit の利用者に影響する変更を記録します。形式は [Keep a Changelog](https://keepachangelog.com/ja/1.1.0/) に倣います。版の番号はリリースのタグに対応します。

現在できないことは [README（日本語）の一覧](docs/README_JA.md#現在できないこと) を参照してください。

## [Unreleased]

### 変更

- コマンドに対応するボタンのツールチップに、現在のショートカットキーを表示。割り当てのない操作は名前だけを表示。
- `wsctl send --to` は利用者が付けた端末名だけを対象に変更。自動表示名を宛先にしていた場合は、端末に名前を付けるか ID を指定してください。
- `wsctl list` の上限を256端末に、制御応答の上限を256 KiBに変更。`split` の起動待ちは新端末の `status` を使用。
- macOS の `wsctl` 接続元確認で、親 PID の取得に外部の `ps` を起動しないよう変更。
- エージェント用フックの説明に、実動作が未確認であることと、アプリ外で `wsctl` を使う場合の `PATH` の前提を表示。
- README を英語にし、日本語版を [docs/README_JA.md](docs/README_JA.md) に分けて、相互に切り替えるリンクを追加。
- README と製品サイトの特徴の説明を書き直し、エージェント用スキルの説明を追加。
- マニュアルのフック設定（`wsctl` の `PATH`、確認していない範囲）と日本語表示の範囲の説明を、実装に合わせて修正。

## [0.1.2] - 2026-11-28

### 追加

- エージェント用スキル（`skills/wsctl-terminals/SKILL.md`）と、アプリ（コマンドパレット／Terminal メニュー／設定画面）から安全に確認・インストールできる機能（A2 / A3）。
- フック専用サブコマンド `wsctl hook <agent> <event>`、`wsctl --help` / `--version`、`wsctl list` の `state=` 列、`wsctl status [PANE]`、`wsctl wait PANE`（B2 / A1）。
- Git Changes タブに状態バッジ付きのファイル一覧と一括ステージ／一括解除（ワークスペース配下限定）を追加（E1）。
- ステータスバーから言語モードと改行コード（`LF` / `CRLF` / `CR`）を切り替え可能に拡張（E2）。
- PHP、SCSS、Sass、Vue、Svelte、C#、Swift、Kotlin の構文ハイライト（遅延読み込み）を追加（E3）。
- エディタのインデントガイド表示と設定画面の切り替えトグルを追加（E4）。
- TypeScript / JavaScript の自動 import 補完、クイックフィックス（`Cmd/Ctrl+.`）、関数引数のシグネチャヘルプを追加（E5）。
- Git Changes タブに左右比較（Side-by-Side Diff）、行内の変更強調、変更箇所（前／次）への移動ボタンを追加（E6）。
- エディタの行番号横に Git 変更ガター（追加・変更・削除マーカー）と、クリックで変更箇所を元に戻す機能（Undo 対応）を追加（E7）。
- Explorer にドラッグ＆ドロップでのファイル／フォルダー移動と、右クリックメニューからの切り取り・コピー・貼り付けを追加（開いているタブも追従）（E8）。
- 残存していた英語固定文言（ツールタブ名、競合解決、Git Changes、Quick Open、ステータスバー等）を日本語表示へ対応（Q1）。
- 日本語と英語の製品サイトとオンラインマニュアル（[公開サイト](https://anonym-studio.github.io/sdedit/)）。
- マニュアルに `wsctl` リファレンス、キーボードショートカット、現在できないこと、目次ページを追加。
- README に「現在できないこと」の一覧と、この変更履歴を追加。
- サイトのダークモード、ページ内目次、404 ページ、`sitemap.xml`、共有用の情報、ブラウザーの言語による振り分け。

### 修正

- 無題のタブも Hot Exit で内容と無題状態を退避・復元し、通常の終了で破棄した場合はレイアウトに残さないよう修正。512 KiB 超のファイルは退避対象外の案内を表示（B1）。
- エージェントのフック設定テンプレートを `wsctl hook` へ移行し、既存イベントフックを消さずに追記・重複抑止、不正 JSON のエラー表示、TOML の先頭テーブル前配置と既存 `notify` 競合検出に対応（B2）。`v0.1.1` のテンプレートを適用済みの場合は、設定画面の新しいテンプレートで `wsctl notify ...` を `wsctl hook <agent> <event>` に置き換えてください。
- `wsctl split` が新しい端末の登録完了を待ってから ID を出力するよう修正し、直後の `send` / `notify` 失敗を防止（B3）。
- `wsctl split <方向> <コマンド>` の直接起動時にログインシェルの `PATH` を安全に補完するよう修正し、macOS の GUI 起動時でもユーザー導入コマンドが見つかるように改善（B4）。
- 端末内検索を `Cmd/Ctrl+F` で開けるのは macOS だけであること、未保存内容の退避に対象外があること、端末の名前と色は本文の右クリックメニューで変えることを、説明に反映。

## [0.1.1] - 2026-11-28

### 追加

- 起動中の sdedit に、コマンドラインからフォルダーを渡して開く操作。
- 端末ごとの状態（実行中、入力待ち、完了、異常）と判定根拠の表示、待ち時間順の状態一覧。
- Claude Code、Gemini CLI、Codex CLI 向けの `wsctl notify` フック設定テンプレートと差分プレビュー。
- `wsctl list`、`wsctl send` の `--to` と `--enter`、`wsctl split` が返す新しい端末の ID。
- `--enter` の端末ごとの許可、端末間操作を一括で無効にする設定、`split` と `send` の実行記録。
- Explorer で、変更したファイルを含むフォルダーにも Git の印を表示。

### 変更

- macOS 版を Developer ID で署名し、Apple の公証を受けて配布。
- `wsctl` の `list`、`split`、`send` を設定で止められるようにし、macOS と Linux では sdedit の端末から起動したプロセスに限定。
- 日本語表示の範囲を、メニュー、確認ダイアログなどに拡大（一部は英語のまま）。

### 修正

- 1 MiB を超える依存パッケージの型定義を読み込めず、モジュールが見つからないと診断される場合がある不具合。上限を 4 MiB にしました。

## [0.1.0] - 2026-11-28

最初の公開版です。macOS（Apple Silicon、アドホック署名）、Windows（x64）、Linux（x64）向けに配布しました。

### 追加

- タブを分割・移動・最大化できるワークスペース、コマンドパレット、クイックオープン、フォルダーごとの配置の復元。
- 複数の端末、端末内検索、名前変更と色分け、通知、`wsctl`（`ping`、`open`、`notify`、`send`、`split`）。
- CodeMirror 6 のエディタ、TypeScript / JavaScript の診断・補完・定義移動・参照・名前変更・整形、`.editorconfig`、自動保存、Markdown と画像のプレビュー。
- 無題のファイル、名前を付けて保存、未保存内容の退避と復元、外部編集の再読み込みと競合の解決、大きいファイルの読み取り専用表示。
- Explorer のファイル操作とごみ箱への移動、ワークスペース全体の検索と置換。
- フォルダーの信頼にもとづく Git の差分、ステージ、コミット、破棄。
- 設定画面、テーマ、主な操作のキー割り当て変更、About ダイアログ、エラーログ。
- MIT License。

[Unreleased]: https://github.com/anonym-studio/sdedit/compare/v0.1.2...HEAD
[0.1.2]: https://github.com/anonym-studio/sdedit/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/anonym-studio/sdedit/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/anonym-studio/sdedit/releases/tag/v0.1.0

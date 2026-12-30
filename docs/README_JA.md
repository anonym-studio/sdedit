<h1 align="center"><img src="../assets/img/readme-header.png" alt="sdedit: CLI エージェントのためのデスクトップワークスペース" width="100%"></h1>

<p align="center"><a href="../README.md">English</a> | <strong>日本語</strong></p>

sdedit は、CLI ベースの AI エージェントを複数の端末で動かしながら、コードを閲覧、編集、プレビューするデスクトップアプリです。

> **このブランチは、開発中で未公開の `v0.2.0` です。** Rust と [GPUI](https://www.gpui.rs/)、[libghostty](https://github.com/ghostty-org/ghostty) で作り直した版で、対象は **macOS だけ**です。`v0.2.0` の Windows 版と Linux 版はありません。
> 公開しているのは `v0.1.x`（Tauri）です。[リリース](https://github.com/anonym-studio/sdedit/releases/latest) と [オンラインマニュアル](https://anonym-studio.github.io/sdedit/manual/) を参照してください。
> **確認の状況:** 自動テストは合格し、画面の操作の一部を Apple Silicon の Mac で確認しました。Intel の実機、署名と公証、通知の表示、実際のエージェント、実際の利用データの引き継ぎは未確認です。[確認の記録](test_results/2026-12-31_macOS.md) を参照してください。

## 特徴

- **タブとペイン:** 端末、エディタ、検索、Git の変更、問題、設定はタブです。ドラッグで分割と並べ替え、ペインの最大化、作業ごとのタブグループができます。
- **端末:** libghostty を使います。スクロールバックの検索、URL とファイルパスの `⌘クリック`、状態（実行中、入力待ち、完了、異常、待機）、ブランチ、Worktree、待ち受けポート、使用量を示す見出しがあります。
- **エディタ:** 色分け、複数カーソル、折りたたみ、`.editorconfig`、自動保存、未保存の内容の退避、外部とアプリの両方で変わったファイルの比較。
- **言語機能:** TypeScript／JavaScript は同梱の TypeScript 7 の言語サーバー、Rust と Python は導入済みの `rust-analyzer`、Pyright、basedpyright を使います。
- **Git:** 状態の印、Unified と左右の差分、ステージ、コミット、ブランチ、fetch／pull／push、履歴、blame、競合の解決。信頼していないフォルダーでは Git を実行しません。
- **エージェント:** 制御 CLI `wsctl`、同梱スキル `wsctl-terminals`、フックの設定例、行へのコメントや選択範囲の端末への送信、Claude Code／Codex CLI／Antigravity CLI の使用量の表示。
- **プレビュー:** Markdown と画像（PNG、JPEG、GIF、WebP、BMP、ICO、AVIF）。
- **表示:** 英語と日本語、UI・エディタ・端末の配色。

## 動作環境

- macOS 13.0 以降（Apple Silicon、Intel）
- Git の機能には `git` が必要です。

## インストール

`v0.2.0` の配布物はまだありません。ソースからビルドします。配布は、`wsctl` を含み Apple Silicon と Intel の両方で動く `sdedit.app` を、Developer ID で署名して公証する予定です。

`.app` は約214 MB（zip で約54 MB）です。大部分は同梱の TypeScript の言語サーバーです。

## ソースからのビルド

必要なもの:

- Xcode Command Line Tools（`xcode-select --install`）
- Rust stable（`rustup`）
- [Zig](https://ziglang.org/download/) 0.17.0（`PATH` に置くか、`ZIG=/path/to/zig` で指定）
- 初回のビルドではネットワーク接続（Ghostty のソース、crate、TypeScript のパッケージ）
- `npm run check` とバンドルのスクリプトには Node.js 22.x（22.12 以降）

```sh
cargo run --manifest-path native/Cargo.toml -- /path/to/project   # 開発用の版を起動
cargo build --manifest-path cli/Cargo.toml --target-dir native/target   # wsctl を隣に置く
sh scripts/bundle-native.sh             # この Mac 用の sdedit.app（アドホック署名）
sh scripts/bundle-native.sh universal   # Apple Silicon と Intel
npm ci && npm run check                 # 検証一式
```

`.app` は `native/target/bundle/sdedit.app` にできます。開発用の版は TypeScript を含まず、`PATH` の `tsc`（7 以降）を使います。

## 使い方

### フォルダーを開く

- **フォルダーを開く**（`⌘O`）か最近のフォルダーを選ぶか、コマンドラインで指定します。ファイルには行と列を付けられます（`sdedit src/main.ts:42:1`）。
- **sdedit コマンドを導入…** で、`~/.local/bin` か `/usr/local/bin` にコマンドを置きます。
- **新しいウィンドウ**（`⌘⇧N`）で別のウィンドウを開きます。端末、Git の信頼、`wsctl` はウィンドウごとです。
- 配置はフォルダーごとに保存し、起動時に前回のウィンドウを開き直します。

### ペインとタブ

- タブをドラッグすると分割や並べ替えができます。`⌘⇧M` でペインの最大化と復元、`⌥⇧`＋矢印でタブの移動をします。
- タブは `×` か `⌘W` で閉じます。`⌘⇧T` で開き直します。
- タブグループは別々のタブの組を持ちます。`⌘⌥←`／`→`、`⌘1`〜`9`、名前で選ぶ `⌘⇧E` で切り替えます。

### 端末と `wsctl`

- ツールバーかコマンドパレット（`⌘⇧P`）で端末を追加します。
- アプリの端末では `wsctl` が `PATH` にあり、`APP_PANE_ID` が端末の ID です。`ping`、`list`、`status`、`wait`、`open`、`split`、`notify`、`hook`、`statusline`、`send` が使えます。
- `send --enter` は、利用者が許可した端末だけで使えます。制御のコマンドは設定でオフにできます。
- **エージェント連携** で、フックの設定例の確認と、スキル `wsctl-terminals` の導入をします。

### Git

- 信頼を選ぶまで、フォルダーで `git` を実行しません。信頼は設定で取り消せます。
- **Git の変更**（`⌘⇧G`）でファイルと差分を表示します。Explorer で2つのファイルを選ぶと比較できます。

### 言語サーバー

- サーバーはプロジェクトのコードを実行し得るため、フォルダーごとに許可してから起動します。
- TypeScript／JavaScript は、診断、自動 import の補完、ホバー、シグネチャヘルプ、クイックフィックス（`⌘.`）、定義（`F12`）、参照（`⇧F12`）、名前の変更（`F2`）、整形（`⇧⌥F`）に対応します。

## `v0.1.x` からの引き継ぎ

1. **次の版への引き継ぎデータを書き出す** がある `v0.1.x`（未公開）で、このコマンドを実行します。
2. `v0.2.0` のコマンドパレットで **今の版から引き継ぐ…** を実行します。

設定、キー割り当て、最近のフォルダー、信頼したフォルダー、配置、未保存の内容、コメントを取り込みます。`v0.1.x` のデータは読むだけです。一時のデータで確認しており、実際の利用データでは未確認です。

`v0.2.0` のデータは `~/Library/Application Support/sdedit-native` に保存します。

## `v0.1.x` との違いと現在の制限

- 対象は macOS だけです。
- ファイル内のシンボルへの移動はありません。
- Explorer の複数選択は `⌘クリック` です。範囲選択と、最近のフォルダーを一覧から外す操作はありません。
- ステータスバーからインデント幅を変えられません。
- エディタの変更は、行番号横の印ではなく右クリックメニューから戻します。
- 端末では、引用符で囲んだ空白を含むパスと、行をまたぐリンクを `⌘クリック` で開けません。
- ショートカットの書き出しと読み込みはクリップボードを使います。
- ファイルは UTF-8 だけです。1 MiB を超えるファイルは、先頭の 1 MiB を読み取り専用で表示します。
- 拡張機能、プラグイン、自動更新はありません。

## キーボードショートカット

既定のキーです。**キー割り当て** で変更できます。

| 操作 | キー |
| --- | --- |
| コマンドパレット | `⌘⇧P` |
| ファイル名で開く（`file:line:col`） | `⌘P` |
| フォルダーを開く | `⌘O` |
| 新規／保存／名前を付けて保存／すべて保存 | `⌘N`／`⌘S`／`⌘⇧S`／`⌘⌥S` |
| タブを閉じる／閉じたタブを開き直す | `⌘W`／`⌘⇧T` |
| ウィンドウを閉じる／新しいウィンドウ／終了 | `⌘⇧W`／`⌘⇧N`／`⌘Q` |
| 次／前のタブ | `⌃Tab`／`⌃⇧Tab` |
| 前／次のペイン | `⌥PageUp`／`⌥PageDown` |
| タブを移動 | `⌥⇧`＋矢印 |
| ペインを最大化・復元 | `⌘⇧M` |
| 戻る／進む | `⌃-`／`⌃⇧-` |
| 検索／Git の変更 | `⌘⇧F`／`⌘⇧G` |
| タブグループの 1〜9／名前で選ぶ | `⌘1`〜`9`／`⌘⇧E` |
| 行の折り返し | `⌥Z` |
| エディタの文字を大きく／小さく／戻す | `⌘=`／`⌘-`／`⌘0` |
| サイドバーの表示を切り替え | `⌘B` |
| 設定 | `⌘,` |
| 行へ移動／行を複製 | `⌃G`／`⌘⇧D` |
| Markdown のプレビューを横に開く | `⌘⇧V` |
| 行にコメント／選択範囲を端末へ送る | `⌘⌥M`／`⌘⌥Enter` |
| 次の通知へ移動 | `⌘⇧J` |
| 端末：コピー／貼り付け／すべて選択／検索 | `⌘C`／`⌘V`／`⌘A`／`⌘F` |

## リポジトリの構成

| 場所 | 内容 |
| --- | --- |
| `native/` | `v0.2.0` のアプリ |
| `core/` | 画面に依存しないロジック（`sdedit-core`） |
| `cli/` | `wsctl` と通信形式 |
| `src/`、`src-tauri/` | `v0.1.x` のアプリ。`v0.2.0` の公開まで残す |
| `docs/` | 文書（[一覧](README.md)） |

変更は [CHANGELOG](../CHANGELOG.md) にあります。参加の前に [CONTRIBUTING.md](../CONTRIBUTING.md) と [AGENTS.md](../AGENTS.md) を読んでください。

## ライセンス

[MIT License](../LICENSE) で公開しています。`.app` には依存のライセンス文を同梱します。

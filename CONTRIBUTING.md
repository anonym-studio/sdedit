# Contributing to sdedit

sdedit へのバグ報告・機能提案・プルリクエストを歓迎します。このドキュメントでは、開発環境の準備から PR の提出・レビューまでの基本手順をまとめています。

リポジトリ固有の実装ルールと注意点は [AGENTS.md](AGENTS.md) にも記載しています。コードを変更する前にあわせて確認してください。

---

## 1. Issue の起票（バグ報告・機能提案）

- **バグ報告**: OS・バージョン（About ダイアログで確認可能）・再現手順・期待動作と実際の動作を記載してください。アプリ内で未捕捉エラーが発生している場合は、About ダイアログに表示されるログ保存先（`sdedit-errors.log`）の該当ログを添えていただけると助かります（個人情報やシークレットが含まれないか確認のうえ添付してください）。
- **機能提案**: 解決したい課題とユースケースを簡潔に書いてください。既存の計画と重複していないか [docs/roadmap.md](docs/roadmap.md) も参照できます。

---

## 2. 開発環境のセットアップ

必要なツール（Node.js 22.12+ / Rust stable / OS 別依存）は [README（日本語）](docs/README_JA.md#ソースからのビルドと開発) を参照してください。

```sh
git clone https://github.com/anonym-studio/sdedit.git
cd sdedit
npm ci
npm run check
```

デスクトップアプリをローカルで起動する場合：

```sh
npm run build
cargo run --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
```

---

## 3. 変更・テスト・プルリクエストの手順

1. `main` から目的別の作業ブランチを作成します（例: `fix/diff-scroll`、`feat/lsp-diagnostics`、`docs/内容`、`chore/内容`）。名前、チェック、タグの決まりは [ブランチ、プルリクエスト、タグの決まり](docs/process/git_workflow.md) を参照してください。
2. 変更を実装します。
   - **不具合修正**の場合は、原則として先に失敗するテストを追加し、修正後に通ることを確認してください。
   - フロントエンドの単体テストは `tests/` に配置し、`package.json` の `test:frontend` にも追加します。
3. コミット前に検証一式を実行し、全項目が通過することを確認します。
   ```sh
   npm run check
   ```
   `npm run check` は TypeScript 型検査・Vite ビルド・フロントエンドテスト・`rustfmt`・`clippy`・CLI / デスクトップ Rust テストをまとめて実行します。
4. プルリクエストを作成します。
   - コミット件名は英語の命令形で簡潔に記述します（例: `Fix untitled file save dialog`）。
   - PR 本文には **変更内容・理由・実施した確認（未確認の画面操作があればその旨）** を記載してください。
   - UI やレイアウトに影響する変更には、スクリーンショットまたは短い画面録画を添えてください。

---

## 4. 実装時の重要なルール

- **IPC の境界**: フロントエンドから Rust を呼ぶ際は `src/services/tauriBridge.ts` を経由させます。Tauri コマンドやイベントを追加・変更した場合は、`src-tauri/src/main.rs` の `generate_handler!` と [docs/spec/ipc_api.md](docs/spec/ipc_api.md) を更新してください。
- **ダイアログ**: `window.confirm` / `window.alert` は使わず、Rust のダイアログコマンドを `await` してください。
- **パス検証とセキュリティ**:
  - ファイル操作は必ず Rust 側でワークスペース内であることを検証します。
  - パスの正規化は `std::fs::canonicalize` ではなく `core::paths::canonicalize` を使用します。
  - `git` 実行は `core/git.rs` を経由し、`core.fsmonitor` を無効化したうえで信頼済みフォルダーでのみ実行します。
- **多言語表示とショートカット**:
  - `src/services/displayLanguage.ts` に文言を追加する場合は、英語と日本語の両方を追加します。
  - ショートカットを追加する場合は `src/services/keybindingService.ts` を使い、端末・エディタの標準操作と衝突しないことを確認します。
- **ドキュメントの同期**: 機能追加や不具合修正を行った場合は、[docs/status.md](docs/status.md) や [docs/roadmap.md](docs/roadmap.md) も最新状態に保ってください。

---

## 5. リリース運用（メンテナー向け）

- 署名付きリリースを行う場合は、変更を `main` へマージした後、`main` ブランチで [.github/workflows/release.yml](.github/workflows/release.yml) を手動実行（`workflow_dispatch`、`bump` に `patch` / `minor` / `major`、`dry_run=false`）します。
  - ※ `release` ラベル付き PR マージによる自動起動は、GitHub Actions の仕様上 PR 元ブランチの ref として評価されるため、Environment `release-signing` のブランチ制限（`main` / `v*`）で `sign-macos` が拒否されます。
- 3 OS（macOS arm64 / Windows x64 / Linux x64）すべてでバージョン同期・`npm run check`・パッケージングが成功し、macOS の署名と公証が成功した後にのみ、タグ作成と GitHub Releases への公開が行われます。
- リポジトリの版は、公開するタグと同じにします。公開の前後には [版の更新の確認](docs/process/git_workflow.md#版の更新の確認) の項目を更新します。タグは手で作らず、プッシュもしません（[タグの決まり](docs/process/git_workflow.md#4-版とタグ)）。
- 公開する前に、[CHANGELOG.md](CHANGELOG.md) の `Unreleased` を版の見出しと日付にまとめます。公開した後は、サイトの対象の版と「現在できないこと」を更新します（[公開方針](docs/process/product_site_plan.md)）。
- macOS の署名ジョブは、Environment `release-signing` の承認を待ちます。設定と、公開せずに確認する方法は [macOS の署名と公証](docs/process/release_signing.md) を参照してください。

---

## ライセンス

このリポジトリへのコントリビューションは、[MIT License](LICENSE) の下で提供されるものとします。

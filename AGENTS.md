# リポジトリガイドライン

AI エージェントと開発者が共通で使う指示です。エージェント固有のファイルには内容を重複して書かず、このファイルを更新してください。読み込みの設定は `docs/process/agent_setup.md` を参照してください。

## プロジェクト構成

sdedit は、CLI ベースの AI エージェントを複数のターミナルで動かしながら、コードを閲覧・編集する デスクトップアプリです。このブランチは、GPUI と libghostty で作り直す `v0.2.0`（macOS だけ、未公開）の開発用です。公開している `v0.1.x`（Tauri v2）のコードも、公開まで残しています。

| 場所 | 内容 |
| --- | --- |
| `src/` | React と TypeScript の UI。`components/workspace/`、`services/`、`workers/` |
| `src-tauri/` | Rust バックエンド。IPC ハンドラーは `src-tauri/src/commands/`、ロジックは `core/` |
| `core/` | 画面の仕組み（Tauri）に依存しない Rust のロジック（`sdedit-core` クレート） |
| `native/` | `v0.2.0` の GPUI のアプリ（開発中、macOS だけ） |
| `cli/` | 制御 CLI `wsctl` と、アプリと共有する通信形式 |
| `docs/` | 文書。配置は `docs/README.md` を参照 |
| `scripts/` | 検証とバンドルのスクリプト |
| `site/` | 製品サイトとオンラインマニュアル（GitHub Pages）。アプリのビルドとは独立 |
| `CHANGELOG.md` | 版ごとの変更履歴 |

## 最初に読む文書

文書の一覧と置き場所は `docs/README.md` です。

1. `docs/status.md` — 実装済みの機能、未解決の不具合、未確認の範囲
   - 次の版（`v0.1.7`）の作業では、続けて `docs/plans/plan_v0.1.7.md` を読みます。対象、優先度、順序、公開の条件があります。同書は計画案のため、利用者が指示した項目（ID）だけを実装してください
   - GPUI への移行（`v0.2.0`）の作業では `docs/plans/plan_v0.2.0.md` を読みます。計画案です。`v0.1.7` の新機能は `v0.2.x` へ送ると決定しています。指示された項目（ID）だけを実装してください
2. `docs/spec/requirements.md` — 製品の範囲と設計原則
3. `docs/roadmap.md` — 今後の機能とフェーズ。提案の段階のため、指示された項目（ID）だけを実装してください。M0 の不具合修正も、指示を受けてから着手します
4. 変更内容に応じて `docs/spec/architecture.md`（責務分担）、`docs/spec/ipc_api.md`（データモデルと IPC）、`docs/spec/design_decisions.md`（判断の背景）、`docs/quality/acceptance_criteria.md` と `docs/quality/test_plan.md`（合格条件）

`docs/archive/` は過去の記録です。現在の仕様や状態の根拠にせず、更新もしません。コード中のコメントにある N 番号は `docs/archive/design_review_2.md`、R3 番号は `docs/archive/design_review_3.md`、機能の ID は `docs/roadmap.md` を指します。文書とコードが食い違う場合はコードを確認し、報告してください。

## ビルドと検証

Node.js 22.12 以降の 22.x と Rust stable を使います。OS ごとの前提条件とアプリの起動手順は `README.md` を参照してください。

```sh
npm ci            # 依存関係の準備
npm run check     # 完了前の検証一式（型検査とビルド、整形確認、clippy、テスト）
```

`native/`（macOS）のビルドには Zig 0.17.0 が必要です。`PATH` に置くか、環境変数 `ZIG` で実行ファイルを指定します。初回は Ghostty のソースを取得します。開発中のアプリで `wsctl` を使う場合は、`cargo build --manifest-path cli/Cargo.toml --target-dir native/target` で隣に置きます。

個別に実行する場合は次を使います。

```sh
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml          # cli/Cargo.toml と core/Cargo.toml も同様
cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
cargo test --locked --manifest-path cli/Cargo.toml
cargo test --locked --manifest-path core/Cargo.toml
```

- `custom-protocol` を使う Rust のビルドは `dist/` を参照します。先に `npm run build` を実行してください。
- 依存関係の取得にはネットワークが必要です。名前解決に失敗する場合は、サンドボックスの制限を確認し、利用者に伝えてください。
- フロントエンドの単体テストは `npm run test:frontend`（Node.js の標準テストランナー、`tests/`）です。テストを追加したら `package.json` の一覧にも追加します。画面操作の自動テストはありません。画面の変更は、確認した方法と未確認の範囲を記録してください。

## コーディングスタイル

設計文書の命名に従ってください。React コンポーネントのファイル名は `TerminalTab.tsx` のように PascalCase、TypeScript のサービスファイル名は `keybindingService.ts` のように camelCase、Rust モジュール名は `pty_manager.rs` のように snake_case にします。Rust の整形には `rustfmt` を使用してください。TypeScript は、ひな形にフォーマッターの設定が追加されたら、その設定に従ってください。それまでは周囲のコードと `.editorconfig` に合わせます。

## 実装の決まりと注意点

`native/`（`v0.2.0`）の決まり:

- ロジックは、画面の部品に依存しないモジュールに置き、テストします。`v0.1.x` と共有できるものは `core/` に置きます。
- 画面の文言は、使う場所で `i18n::tr(英語, 日本語)` の両方を書きます。
- キー操作は `native/src/commands.rs` に登録します。
- 画面の見た目と操作は、今の版（`src/`）に合わせます。
- 開発中のアプリを試す場合は、`HOME` を一時ディレクトリにして、利用者のデータを使わないでください。

以下は `v0.1.x`（`src/`、`src-tauri/`）の決まりです。`git`、パス、ファイル操作の決まりは `native/` にも適用します。

- フロントエンドの IPC は `src/services/tauriBridge.ts` を経由させます。
- Tauri コマンドを追加・変更する場合は、`src-tauri/src/main.rs` の `generate_handler!` と `docs/spec/ipc_api.md` を更新します。イベントの変更も同じ文書に反映します。
- 確認ダイアログに `window.confirm` と `window.alert` を使わないでください。ダイアログプラグインが非同期の関数に置き換えるため、判定が常に通ります。Rust のコマンドを `await` します。
- パスの正規化は `std::fs::canonicalize` ではなく `core::paths::canonicalize` を使います（Windows の `\\?\` 形式を避けるため）。
- `git` の実行は `core/git.rs` を経由させます。`core.fsmonitor` を無効にし、利用者がフォルダーを信頼していない間は実行しません。
- ファイル操作は、Rust 側でワークスペース内であることを検証します。
- macOS では、非ブロッキングの待ち受けから受け付けた接続も非ブロッキングになります。ソケットを扱う場合は明示的に戻します。
- 画面の文言を `displayLanguage.ts` の辞書に置く場合は、英語と日本語の両方を追加します。
- キー操作を追加する場合は `keybindingService.ts` を使い、端末とエディタの標準操作と衝突しないことを確認します。

## テスト

変更に関係する `docs/quality/acceptance_criteria.md` の条件を確認してください。レイアウトやターミナルを変更した場合は、ペインの分割、ドラッグ＆ドロップ、最大化と復元、およびターミナルを 4 つ同時に起動した状態でのリサイズを確認します。ファイル同期を変更した場合は、外部編集時に未保存の変更がないバッファーが再読み込みされること、未保存の変更が保持されること、エディター自身の保存で再読み込みが発生しないことを確認してください。

不具合を直す場合は、先に失敗するテストを追加します。ブラウザーの模擬 IPC で確認した結果を、デスクトップ版の確認として扱わないでください。実施していない確認は「未実施」と記録します。

## リリースと macOS の署名

`v0.1.0` より後の macOS 版は、リリースのワークフローで Developer ID 署名と Apple の公証をしてから公開します。設定は完了していて、`dry_run` で確認済みです。手順と仕組みは `docs/process/release_signing.md`、次の版の準備状況は `docs/status.md` を参照してください。

- リリースは利用者の指示を受けてから行います。`release`、`release:minor`、`release:major` のラベル、`v*` タグ、`dry_run` なしの手動実行は、公開につながります。
- Environment `release-signing` の承認は利用者が行います。エージェントは承認せず、Environment とシークレットの設定も指示なしに変更しません。
- 通常の開発に署名の鍵は不要です。環境変数がなければ `npm run bundle:macos` はアドホック署名になります。利用者の署名用ファイル、証明書、API キーは、読み出さず、コミットしません。署名や公証をするビルドは、指示を受けてから実行します。
- **版の番号は毎回更新します。** リポジトリの版は、次に公開する版にします。公開した後の最初の変更で `node scripts/sync-version.mjs X.Y.Z` を実行してコミットします。版がそろっていないか古い場合は `tests/version.test.mjs` が失敗します。公開の前後に更新する箇所は [版の更新の確認](docs/process/git_workflow.md#版の更新の確認) を使います。
- `release.yml` と `scripts/sign-macos.sh` の変更は、署名の鍵を扱う変更です。署名ジョブで npm や cargo の依存コードを実行しないでください。変更は PR に明記します。

## 安全に作業するためのルール

- 作業の開始時に `git status` と現在のブランチを確認します。利用者や他のエージェントの未コミットの変更を、上書き、破棄、まとめてコミットしないでください。
- 同じ作業ツリーで複数のエージェントが同時に編集しないでください。並行する場合は Git Worktree を分けます。
- ファイル操作や Git の試験は一時ディレクトリで行い、利用者の実プロジェクトを使わないでください。
- `.env` などの秘密情報を読み出したり、コミットしたりしないでください。
- 利用者の指示がなければ、`main` への直接プッシュ、強制プッシュ、履歴の書き換えをしないでください。
- エージェントの権限やサンドボックスを緩める設定、利用者のホームにある設定の変更は、利用者の指示なしに行わないでください。
- ブランチ名、プルリクエスト、自動チェック、タグの決まりは `docs/process/git_workflow.md` に従ってください。
- 次の版の計画書は `docs/process/release_planning.md` に従って作成してください。計画書の作成は、実装の指示ではありません。

## コミットとプルリクエスト

作業中の変更と検証記録はローカルに蓄積してください。コミットとプッシュは利用者の明示の指示があったときに行い、同じ作業に伴う再試行、検証結果、関連文書の更新をまとめてください。一時停止時は、再開に必要な検証結果と残作業を `docs/` に記録してください。

コミットの件名は短く、変更内容が伝わるように書いてください。既存の履歴に合わせて、英語の命令形を使います。プルリクエストには変更内容と理由、実施した確認を記載し、関連する Issue があればリンクを付けてください。レイアウトや操作に影響する変更には、スクリーンショットまたは短い画面録画を添えてください。**追加開発・修正のプルリクエストを作成する前に、関連するドキュメント（`docs/`、`README.md`、`docs/README_JA.md`、`CHANGELOG.md`）および公開サイト原稿（`site/content_ja.py`・`site/content_en.py`）に更新漏れがないか必ず確認し、対応してください。**

記録する場所は次のとおりです。

| 内容 | 文書 |
| --- | --- |
| 現在の実装状況、不具合の対応状況 | `docs/status.md`（追記せず、現在の状態に書き換える） |
| ロードマップの項目の完了 | `docs/roadmap.md` の「現状」 |
| 検証の結果 | `docs/test_results/YYYY-MM-DD_<OS>.md` |
| コマンドとイベントの変更 | `docs/spec/ipc_api.md` |
| 利用者に影響する変更 | `CHANGELOG.md` の `Unreleased`（リリース時に版の見出しへ移す） |
| 利用者向けの機能と操作 | `README.md`（英語）、`docs/README_JA.md`（日本語）、公開サイトの原稿 `site/content_ja.py`・`site/content_en.py`（日英を同時に更新し、`python3 site/build.py` で検査）。説明は事実を簡潔に書き、宣伝的な表現を避ける |

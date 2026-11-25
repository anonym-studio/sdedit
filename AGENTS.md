# リポジトリガイドライン

## プロジェクト構成

設計文書は `docs/`、初期実装は `src/` と `src-tauri/` にあります。まず `requirements.md` で開発範囲を、`phase_1_mvp.md` で実装順序と完了条件を確認してください。モジュールの責務分担は `architecture.md`、データモデルと IPC のコマンド・イベント仕様は `ipc_api.md`、主な設計判断の背景は `design_decisions.md` を参照してください。

Tauri v2 アプリでは、React と TypeScript の UI を `src/`、Rust バックエンドを `src-tauri/`、Rust 製の制御 CLI を `cli/` に配置する予定です。IPC ハンドラーは `src-tauri/src/commands/`、バックエンドのロジックは `src-tauri/src/core/` に置いてください。フロントエンドの IPC は `src/services/tauriBridge.ts` を経由させます。IPC のペイロードやイベントを変更する場合は、`docs/ipc_api.md` も更新してください。

## ビルドと開発

`npm ci` で依存関係を準備し、`npm run build` で型検査とフロントエンドのビルドを実行してください。`cargo check --manifest-path src-tauri/Cargo.toml` でコンパイルを確認し、`cargo test --manifest-path src-tauri/Cargo.toml` でバックエンドのテストを実行してください。デスクトップアプリの起動手順は `README.md` を参照してください。

## コーディングスタイル

設計文書の命名に従ってください。React コンポーネントのファイル名は `TerminalTab.tsx` のように PascalCase、TypeScript のサービスファイル名は `keybindingService.ts` のように camelCase、Rust モジュール名は `pty_manager.rs` のように snake_case にします。Rust の整形には `rustfmt` を使用してください。TypeScript は、ひな形にフォーマッターの設定が追加されたら、その設定に従ってください。

## テスト

変更に関係する `docs/phase_1_mvp.md` の完了条件を確認してください。レイアウトやターミナルを変更した場合は、ペインの分割、ドラッグ＆ドロップ、最大化と復元、およびターミナルを 4 つ同時に起動した状態でのリサイズを確認します。ファイル同期を変更した場合は、外部編集時に未保存の変更がないバッファーが再読み込みされること、未保存の変更が保持されること、エディター自身の保存で再読み込みが発生しないことを確認してください。

## コミットとプルリクエスト

コミットの件名は短く、変更内容が伝わるように書いてください。プルリクエストには変更内容と理由、実施した確認を記載し、関連する Issue があればリンクを付けてください。レイアウトや操作に影響する変更には、スクリーンショットまたは短い画面録画を添えてください。

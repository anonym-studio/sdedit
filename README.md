# sdedit

CLIベースのAIエージェントを複数のターミナルで動かしながら、コードの閲覧・編集とMarkdownのプレビューを行うデスクトップ開発ワークスペースです。Tauri v2、React、TypeScript、Rustでの実装を予定しています。

## 開発状況

現在は設計段階です。アプリのひな形とビルド設定は、Phase 1の最初のステップで追加します。

## 設計資料

- [要件定義](docs/requirements.md) — 機能と開発フェーズ
- [アーキテクチャ](docs/architecture.md) — モジュール構成と主要機能の設計
- [データモデルとIPC仕様](docs/ipc_api.md) — フロントエンドとバックエンド間の契約
- [Phase 1の実装計画](docs/phase_1_mvp.md) — 実装順序と受け入れ条件
- [設計判断](docs/design_decisions.md) — 技術選定とその背景

開発時の命名・検証・プルリクエストの方針は [AGENTS.md](AGENTS.md) を参照してください。

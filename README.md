# sdedit

CLIベースのAIエージェントを複数のターミナルで動かしながら、コードの閲覧・編集とMarkdownのプレビューを行うデスクトップ開発ワークスペースです。Tauri v2、React、TypeScript、Rustでの実装を予定しています。

## 開発状況

Phase 1の初期実装では、フォルダー選択、ファイルツリー、UTF-8テキストの読み取り専用タブ（1 MiBまで）を利用できます。

タブはドラッグで並べ替えたり別ペインへ移したりできます。ペインの端にドロップすると分割できます。設定タブはレイアウト確認用です。

`New Terminal` でワークスペースを作業ディレクトリとするシェルを起動します。ターミナルを分割すると別のシェルが起動します。Explorer で複数の項目を選ぶには Cmd/Ctrl を押しながらクリックします。選択した項目をターミナルにドラッグするか、コピーして貼り付けると、シェル用に引用した絶対パスが入力されます。

| 操作 | ショートカット |
| --- | --- |
| 選択中のタブを上下左右に分割 | `Alt+Shift+矢印` |
| 前後のペインにフォーカスを移動 | `Alt+PageUp/PageDown` |
| ペインを最大化・復元 | `Cmd/Ctrl+Shift+Z` |
| Explorer を表示・非表示 | `Cmd/Ctrl+B` |

## ローカル起動

Node.js 22とRustを使用します。OSごとのTauriのビルド依存関係を用意してから、リポジトリのルートで実行してください。

```sh
npm ci
npm run build
cargo run --manifest-path src-tauri/Cargo.toml --features custom-protocol
```

`npm run dev` ではブラウザーで基本画面を確認できます。ローカルのフォルダーとファイルを開くにはデスクトップアプリを起動してください。

## 設計資料

- [要件定義](docs/requirements.md) — 機能と開発フェーズ
- [アーキテクチャ](docs/architecture.md) — モジュール構成と主要機能の設計
- [データモデルとIPC仕様](docs/ipc_api.md) — フロントエンドとバックエンド間の契約
- [Phase 1の実装計画](docs/phase_1_mvp.md) — 実装順序と受け入れ条件
- [設計判断](docs/design_decisions.md) — 技術選定とその背景

開発時の命名・検証・プルリクエストの方針は [AGENTS.md](AGENTS.md) を参照してください。

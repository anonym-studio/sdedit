# AI エージェントの開発環境

どのエージェントでも同じ指示と同じ検証で開発するための構成です。

## 1. 構成

| ファイル | 役割 |
| --- | --- |
| `AGENTS.md` | **指示の原本。** 構成、検証、規約、注意点、安全のルール、記録の方法 |
| `CLAUDE.md` | Claude Code に `AGENTS.md` を読み込ませる |
| `.gemini/settings.json` | Gemini CLI の文脈ファイルを `AGENTS.md` にする |
| `.aider.conf.yml` | Aider に `AGENTS.md` を読み込ませる |
| `scripts/check.mjs` | `npm run check` の本体。全エージェントと開発者が使う検証 |
| `.editorconfig` | 文字コード、改行、インデント |
| `.nvmrc`、`rust-toolchain.toml` | Node.js と Rust のツールチェーン |

指示を変えるときは `AGENTS.md` だけを編集します。エージェント固有のファイルには、そのエージェントだけに必要な内容を追加します。`AGENTS.md` は Codex の既定の読み込み上限（32 KiB）より小さく保ちます（作成時点で約8 KB）。

## 2. エージェントごとの読み込み

| エージェント | 読み込み方 | 確認状況（2026-11-28） |
| --- | --- | --- |
| Codex CLI | `AGENTS.md` を直接読む | 0.172.0 の `codex debug prompt-input` に本文が含まれることを確認 |
| Grok Build | `AGENTS.md` と `CLAUDE.md` を読む | 0.2.56 の `grok inspect` で両方の検出を確認 |
| Claude Code | `CLAUDE.md` の `@AGENTS.md` | 公式資料の方法。新しいセッションでは未確認 |
| Gemini CLI | `.gemini/settings.json` の `context.fileName` | 0.36.0 がこの設定を参照することをソースで確認。起動しての確認は未実施 |
| Antigravity CLI（`agy`） | `AGENTS.md` を直接読む | 第三者の資料による。未確認 |
| Cursor、OpenCode | `AGENTS.md` を直接読む | 第三者の資料による。未確認 |
| GitHub Copilot | `AGENTS.md` を直接読む | GitHub の資料による。未確認 |
| Aider | `.aider.conf.yml` の `read` | 第三者の資料による。この環境に未導入 |

この表にないエージェントは、起動後に「このリポジトリの完了前の検証コマンドは何か」と質問し、`npm run check` と答えることを確認してください。読み込まない場合は、そのエージェントの設定で `AGENTS.md` を指定します。

## 3. 初回の手順

```sh
git status
npm ci
npm run check
```

`npm run check` は、フロントエンドのビルドと単体テスト、`cargo fmt --check`、`cargo clippy`、`cargo test` を `wsctl` とデスクトップの両方で実行し、最後に結果を一覧にします。1件でも失敗すると終了コードは0以外です。clippy の警告は失敗にしません。

## 4. 権限とサンドボックス

このリポジトリには、エージェントの承認を省略する設定や、サンドボックスを緩める設定を入れていません。必要な範囲は利用者が決めてください。

依存関係の取得やプッシュにはネットワークが必要です。Codex の `workspace-write` サンドボックスは、既定ではネットワークを許可しないため、名前解決に失敗します。起動する回だけ許可する例は次のとおりです。

```sh
codex -s workspace-write -c 'sandbox_workspace_write.network_access=true'
```

常に許可する場合は、利用者自身の `~/.codex/config.toml` に設定します。Codex の権限プロファイル（`default_permissions`）を使っている場合は、この指定と併用できません。

エージェント固有の個人設定と履歴（`CLAUDE.local.md`、`AGENTS.override.md`、`.claude/settings.local.json`、Aider の履歴）は Git の対象外です。

## 5. 複数のエージェントを併用する場合

1つの作業ツリーを同時に編集させないでください。並行して進めるときは Worktree とブランチを分けます。

```sh
git worktree add ../sdedit-<作業名> -b <ブランチ名>
```

引き継ぎは、コミットと `docs/` の進捗記録で行います。会話の中だけに残る情報は、次のエージェントに渡りません。

## 6. 確認の記録と残り

2026-11-28 に macOS（Node.js 22.22.1、Rust 1.95.0）で確認した。

- `npm run check` は8段階（フロントエンドのビルドとテスト、整形確認2件、clippy 2件、テスト2件）がすべて成功した。テストは72件（フロントエンド32、CLI 1、デスクトップ39）。clippy の警告4件は残っている。
- 段階を追加する前の版で、`cargo` が見つからない状態では Rust の段階が失敗として一覧に出て、終了コードが1になること、npm を経由せずに実行すると終了コード2になることを確認した。

残り:

- Windows と Linux での `npm run check` は未実行。
- CI（`.github/workflows/`）は個別のコマンドを実行している。`npm run check` への統一は、CI の不具合（[現状](../status.md) の R3-1、R3-2）を直してから検討する。
- 画面の自動テストは未整備（[テスト計画](../quality/test_plan.md) 7章）。

## 参考資料

- [Claude Code: Memory](https://code.claude.com/docs/en/memory)
- [Codex: Configuration Reference](https://developers.openai.com/codex/config-reference)
- [Gemini CLI: GEMINI.md](https://geminicli.com/docs/cli/gemini-md/)
- [Grok Build: Project rules](https://docs.x.ai/build/features/project-rules)
- [GitHub Copilot: custom instructions support](https://docs.github.com/en/copilot/reference/custom-instructions-support)

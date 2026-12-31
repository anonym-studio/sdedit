# 文書の一覧

開発の文書です。利用者向けの説明は、[README（日本語）](README_JA.md)、[README（English）](../README.md)、[製品サイトとマニュアル](https://anonym-studio.github.io/sdedit/) を参照してください。AI エージェントと開発者の共通の指示は [AGENTS.md](../AGENTS.md) です。

## 最初に読む

| 文書 | 内容 |
| --- | --- |
| [現状](status.md) | 実装済みの機能、未解決の点、未確認の範囲 |
| [ロードマップ](roadmap.md) | 機能の一覧、ID、フェーズ |
| [v0.1.7 開発計画](plans/plan_v0.1.7.md) | 次の版の対象と優先度、GPUI への移行の準備 |
| [v0.2.0 開発計画](plans/plan_v0.2.0.md) | GPUI と libghostty への移行の計画（計画案） |
| [v0.2.0 の機能の一覧](plans/v0.2.0_features.md) | 開発をマージする基準になる、今の版の機能と実装の状態 |

## 仕様と設計（`spec/`）

| 文書 | 内容 |
| --- | --- |
| [要件定義](spec/requirements.md) | 製品の範囲と設計原則 |
| [アーキテクチャ](spec/architecture.md) | `v0.2.0` の構成と責務の分担 |
| [IPC コマンド仕様](spec/ipc_api.md) | `v0.1.x` のコマンド、イベント、データの形式 |
| [設計判断](spec/design_decisions.md) | 判断の背景 |
| [端末間の操作](spec/terminal_control.md) | `wsctl` の権限、接続元の確認、限界 |
| [ウィンドウとメニューの方針](spec/window_chrome_and_menus.md) | タイトル領域、OS のメニュー、右クリック |

## 品質（`quality/`）

| 文書 | 内容 |
| --- | --- |
| [受け入れ条件](quality/acceptance_criteria.md) | 機能の合格条件 |
| [テスト計画](quality/test_plan.md) | テストの構成、項目、実施の区切り |
| [v0.2.0 のテストの引き継ぎ](quality/v0.2.0_qa.md) | 今の版のテストと GPUI 版のテストの対応 |
| [配色の出典とライセンス](third_party_themes.md) | 同梱する配色の出典 |
| [検証記録](test_results/) | 実施した確認の結果（日付と OS ごと） |

## 運用の決まり（`process/`）

| 文書 | 内容 |
| --- | --- |
| [ブランチ、プルリクエスト、タグ](process/git_workflow.md) | 名前、自動チェック、版とタグ |
| [計画書の作成ルール](process/release_planning.md) | 次の版の計画書の作り方と引き継ぎ |
| [署名と公開](process/release_signing.md) | macOS の署名、公証、リリースの手順 |
| [エージェントの設定](process/agent_setup.md) | 各 AI エージェントの指示の読み込み |
| [製品サイトの公開方針](process/product_site_plan.md) | サイトとマニュアルの構成と更新 |

## 記録（`archive/`）

過去の記録です。現在の仕様や状態の根拠にせず、更新もしません。

| 文書 | 内容 |
| --- | --- |
| [エージェントの使用量の表示](archive/usagemonitor.md) | `v0.1.6` に追加した機能の仕様 |
| [v0.1.6 の改善案](archive/ideas_v0.1.6.md) | 計画に入れなかった候補（下書き） |
| [v0.1.4 の手動確認](archive/manual_checks_v0.1.4.md) | macOS の未記録の項目と、同梱スキルをエージェントで実行する手順 |
| [v0.1.6 の手動確認](archive/manual_checks_v0.1.6.md) | 公開前に macOS の画面で確かめる手順 |
| [v0.1.3 開発計画](archive/plan_v0.1.3.md) | `v0.1.3` の開発前の計画 |
| [v0.1.6 開発計画](archive/plan_v0.1.6.md) | `v0.1.6` の開発前の計画 |
| [v0.1.5 開発計画](archive/plan_v0.1.5.md) | `v0.1.5` の開発前の計画 |
| [v0.1.4 開発計画](archive/plan_v0.1.4.md) | `v0.1.4` の開発前の計画 |
| [v0.1.2 開発計画](archive/plan_v0.1.2.md) | `v0.1.2` の開発前の計画 |
| [第1回レビュー](archive/design_review.md)、[第2回](archive/design_review_2.md)、[第3回](archive/design_review_3.md) | 開発初期のレビュー。N 番号と R3 番号の出典 |
| [Phase 1](archive/phase_1_mvp.md)、[Phase 2](archive/phase_2.md) | 初期の実装計画と状況 |
| [実装の振り返り](archive/implementation_retrospective.md) | 初期の実装で得た知見 |

## 置き場所の決まり

| 追加する文書 | 場所 |
| --- | --- |
| 現在の仕様、設計の判断 | `spec/` |
| 合格条件、テストの方法 | `quality/` |
| 実施した確認の結果と画像 | `test_results/` |
| 開発と公開の手順、決まり | `process/` |
| 次の版の計画書 | `plans/`（公開後、次の計画を作るときに `archive/` へ移す） |
| 役目を終えた文書 | `archive/`（冒頭に記録である旨を書く） |

- `docs/` の直下には、この一覧、日本語の README、現状、ロードマップだけを置きます。ロードマップは製品サイトからリンクしているため、移す場合はサイトも直します。
- 文書を追加、移動したら、この一覧と相対リンク、`AGENTS.md` の参照を直します。

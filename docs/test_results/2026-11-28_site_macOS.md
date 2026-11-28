# 製品サイトの確認（2026-11-28 macOS）

- 対象: `docs/product-site-and-manual`、GitHub Pages 用静的サイト
- `python3 site/build.py`: 成功。トップ 3 ページ（日英とリダイレクト）とマニュアル 12 ページを生成、ローカルリンク検査成功。
- `npm run check`: 成功。フロントエンドのビルド・テスト、Rust の整形・clippy・テストが通過。
- Python HTTP サーバー上で日本語トップを Chrome で表示し、見出し・ダウンロード・マニュアル導線・スクリーンショットを確認。[画面](site-ja-desktop.png)
- 英語の `terminals-and-agents` を 390 × 844 の画面で表示し、章一覧、本文、前後ナビゲーションを確認。[画面](site-en-mobile.png)
- GitHub Pages 設定・本番デプロイ・本番リンク確認: 未実施（Pages API は 404）。
- デスクトップアプリの実機操作: この変更では未実施。ブラウザーの表示確認はアプリの受け入れ確認を意味しない。

# Phase 2 実装・検証状況

> **記録（更新しません）。** 当時の状態を残した文書です。本文の状況や予定は現状と異なります。現在の状態は [現状](../status.md)、計画は [ロードマップ](../roadmap.md) を参照してください。

Windows の名前付きパイプの往復テストとデスクトップ側のビルド・テストを [Windows desktop checks](../../.github/workflows/windows.yml) で実行する。画面操作の確認は別途行う。

[初回 Windows CI](https://github.com/anonym-studio/sdedit/actions/runs/45769743948) でフロントエンドとデスクトップのビルド、名前付きパイプの往復を含む CLI テスト2件、デスクトップのテスト8件が通過した。デスクトップ側の待ち受けが連続する要求を受け付け、破棄後に閉じることを確認するテストも追加した。

範囲と受け入れ条件は [要件定義](../spec/requirements.md)、[Phase 1 の検証基準](phase_1_mvp.md)、[アーキテクチャ](../spec/architecture.md) を参照する。各項目の実装と検証を記録する。

| 項目 | 現状と残り |
| --- | --- |
| ワークスペース全文検索 | 保存済みファイルの検索、正規表現、大文字小文字の区別、除外設定、結果から行・列への移動を実装。検索ロジックは Rust テスト、移動は模擬 IPC のブラウザー操作で確認済み。置換プレビューと、照合後に未保存の編集として適用する操作を追加。Rust テストでキャプチャー展開と UTF-16 オフセット、ブラウザー（模擬 IPC）でプレビューからバッファへの適用を確認済み。デスクトップ実機確認が残る。 |
| TypeScript／JavaScript の言語機能 | 同梱 TypeScript コンパイラのワーカーで、TS／JS の型診断とファイル内シンボル移動を実装。ブラウザー（模擬 IPC）で、別ファイルの型によるエラーが、そのファイルの未保存編集で解消することと、シンボル名からの移動を確認済み。解析対象にはワークスペース内のソースと設定、同梱の標準型定義、ワークスペース内にインストール済みの依存パッケージの型定義と設定を含む。型補完、ホバー、定義ジャンプ、参照検索、明示的な整形を追加し、模擬 IPC のブラウザー操作で確認済み。シンボルのリネームを追加。適用前に変更箇所を表示し、対象の内容とディスクのリビジョンを照合した上で、対象タブに未保存の編集として反映する。模擬 IPC で閉じている参照元への反映と、リビジョン不一致時の中断を確認済み。パッケージの `exports.types` を経由した型解決は模擬 IPC のブラウザーで確認済み。宣言ファイルを持たない依存パッケージの実装解析とデスクトップ実機検証が残る。 |
| Git と差分 | 変更一覧、作業ツリー・ステージ済み・未追跡の差分、差分行からエディタへの移動を実装。入れ子のワークスペースからの差分取得を実 Git のテストで確認済み。作業ツリーとステージ済みの表示切り替え、差分からエディタへの行移動は模擬 IPC のブラウザー操作で確認済み。Explorer の Git バッジ、ファイル単位のステージ・解除、2ファイル比較を追加。実 Git のテストで作業ファイルを保持した解除と2ファイル比較を確認済み。模擬 IPC ではステージ・解除に伴う Explorer バッジの更新と、2ファイル比較の表示を確認済み。差分タブのデスクトップ実機検証と、ステージ操作以外の Git 基本操作の範囲確認が残る。 |
| Problems と Output | Problems に TS／JS の構文・型診断を集約し、ソースへ移動できるようにした。Output はシステムログを記録し、指定した場合は表示中の端末出力を取り込む。チャンネル切り替え・行フィルター・追従切り替えを追加。閉じたファイルの診断からの移動、分割された UTF-8 出力の表示とフィルター操作を模擬 IPC で確認済み。デスクトップ実機と、ターミナル以外の外部タスク／サーバーからのログ入力の検証が残る。 |
| ターミナルと Attention | HTTP(S) URL とワークスペース内のファイルパスを `Cmd/Ctrl+クリック` で開ける。行・列付きパスの移動と URL の起動要求を模擬 IPC で確認済み。ベル・OSC 9／777 と終了イベント（PTY・OSC 133;D）で Attention を表示し、次の要確認ペインへ移動する操作を追加。模擬 IPC でペイン強調、移動による既読化、OSC 777 とエラー終了を確認済み。実機でのブラウザー起動、非アクティブ時は Tauri 経由で OS 通知を要求する。模擬 IPC で前面時の抑制、通知と正常終了の区別、同種通知の連続抑制を確認済み。OS 上の実配信確認が残る。macOS／Linux の端末に Git ブランチ、Worktree、`lsof` で取得した待ち受け TCP ポートを表示する。実 Git のリンク済み Worktree、macOS のローカル待ち受けポートの取得、模擬 IPC での表示を確認済み。Windows でも起動したプロセス名と配下の待ち受け TCP ポートを取得する。Windows では OSC 9;9 または OSC 7 を送るシェルからワークスペース内の CWD と Git 情報を取得する。既定 PowerShell のプロンプト表示時に自動通知する処理を追加した。Windows CI で起動時と移動後の通知を確認済み。デスクトップでの表示確認が残る。 |
| ローカル制御ソケットと CLI | macOS／Linux に権限0700のディレクトリ内のワークスペース単位ソケットと Rust CLI `wsctl` を実装。接続確認とルート内のファイル表示要求に対応し、ソケットの往復と削除を Rust テストで確認済み。指定端末への状態通知と文字列送信を追加し、模擬 IPC で宛先の分離を確認した。呼び出し元の隣でシェルまたは指定プログラムを起動する `wsctl split` を追加。Windows の名前付きパイプを実装し、CLI とパイプ処理を Windows 向けに型検査した。macOS の検証用バンドルに同梱済み。Windows ではランナー上でデスクトップのビルドと名前付きパイプの往復を確認済み。画面操作と外部配布用のパッケージングが残る。 |
| ワークスペース復元 | プロジェクトごとのペイン配置、開いているタブ、ターミナルの開始ディレクトリ、Explorer の幅・表示状態を WebView のローカルストレージに保存して復元する。模擬 IPC のブラウザー再読み込みで、分割ビュー、ターミナルの開始ディレクトリ、Explorer の幅と表示状態、復元後の新規タブ追加を確認済み。デスクトップの再起動をまたぐ復元の検証が残る。 |

## 改修後の状況（2026-11-27）

上の表に加わった変更と残りを示す。対象は `docs/design-review` の `ffcdd95` で、`main` には未反映。詳細は [第2回レビュー](design_review_2.md) と [検証記録](../test_results/2026-11-27_macOS.md) を参照する。

| 項目 | 追加した実装 | 残りと不具合 |
| --- | --- | --- |
| Git と差分 | フォルダーを信頼するまで Git を無効化。`core.fsmonitor` を無効化。差分タブをファイル変更で更新。Git 状態監視（N3）と差分表示維持・非表示時保留（N7）を実装。Explorer 上部に未信頼時の案内と信頼ボタンを追加（N15） | 信頼の永続化方針。デスクトップ実機確認 |
| 言語機能と Problems | 読み込み中の再帰を廃止。診断中も前の結果を表示。対象ファイル限定の無効化と読み込み中リトライを実装（N8）。アイドル時のワーカー自動終了を実装（L2） | ワーカー終了のメモリ効果実測（L0/PF05） |
| ターミナル | 出力の集約、バイナリ転送、流量制御。非表示端末の WebGL 解放。Unix のプロセスグループ終了（最大1.5秒猶予・並行終了、N12）。起動直後の入力の保持。流量制御タイムアウト撤廃（N1）。対話出力の即時送信（N10）。貼り付け確認の行数・文字数・末尾表示（N9） | Windows の子プロセス。実機確認 |
| メタデータ | プロセス一覧の共有。全端末で共有する `lsof` ポートスナップショット（2秒キャッシュ）を導入（N11） | 実機での4端末同時確認 |
| ローカル制御 | 遅れて届く要求を処理し、要求全体に期限を設定 | ペイン ID の返却、一覧、権限の方針が未着手 |
| 復元 | タブのピン留め状態を保存 | デスクトップの再起動をまたぐ確認 |
| 軽量化 | リリース設定、画面の遅延読み込み | 起動時間、メモリ、CPU が未計測 |

検証: PR [#1](https://github.com/anonym-studio/sdedit/pull/1)（`2d3eb36`）で macOS・Ubuntu 24.04・Windows 2025 の 3 OS CI がすべて通過した（[検証記録](../test_results/2026-11-28_macOS.md)）。ローカル macOS では `npm run check`（ビルド、フロントエンド単体テスト 18 件、Rust テスト 36 件、fmt、clippy）が通過。デスクトップの実機画面操作と性能実測（L0）が残る。

## 進捗の記録

- `a24c758` でローカルソケットと `wsctl ping`／`wsctl open` を追加した。実ソケットでの往復と、CLI がパス・行・列を送信することを確認した。
- `7f6531e` で `wsctl notify`／`wsctl send` を追加した。CLI のリクエストを実ソケットで確認し、ブラウザーの模擬 IPC で、2つの端末のうち指定した端末だけが通知と入力を受け取ることを確認した。
- `wsctl split` を追加した。Rust テストでは空白・日本語・シェル記号を含む引数を実 PTY に渡し、模擬 IPC では呼び出し元を基準にペインが分割されることを確認した。再開時は Windows の名前付きパイプ、配布時の CLI 同梱、デスクトップでの一連の動作確認が残る。
- Phase 2 を再開し、端末からの `wsctl open` が呼び出し元の右にエディタ領域を作り、同じグループからの次回要求で再利用するようにした。フロントエンドのビルドと Rust テスト13件が通過し、CLI クレートもコンパイルできた。`wsctl open` の画面操作での検証は残る。
- README に macOS、Windows、Linux のビルド手順を追加した。macOS のヘッダー統合と、OS メニュー・右クリックメニューの実装と検証結果は [ウィンドウ、OS メニュー、右クリックの方針](../spec/window_chrome_and_menus.md) に記録した。以後の作業区切りでは、進捗を `docs/` に記録してコミット・プッシュする。
- `wsctl open` の画面操作を模擬 IPC で確認した。不明な端末 ID では画面が変わらず、有効な ID では呼び出し元の右にエディタグループが作られた。同じ端末から別ファイルを開くとそのグループに追加され、最初のファイルをもう一度開くと既存タブが選択された。実ソケットとデスクトップを通した一連の確認は残る。
- `npm run build:desktop` で `sdedit` と `wsctl` を同じリリースディレクトリに生成するようにした。ローカル制御が有効な端末には、同梱の `wsctl` がある場合に限りそのディレクトリを `PATH` に追加する。macOS arm64 で両方の生成と、リリース版 `wsctl open` が実 Unix ソケット経由でパス・端末 ID・行・列を送ることを確認した。Rust テスト13件が通過した。ネイティブ端末でのコマンド解決と、インストーラーへの同梱は残る。
- 同梱 CLI の `PATH` 設定を PTY コマンドの環境に基づくように変更し、CLI がない場合は追加しないこと、既存のパスを保持しつつ重複を除くこと、`PATH` が未設定の場合も動作することを回帰テストで確認した。Rust テスト14件が通過した。macOS リリース版のウィンドウは起動したが、自動操作ではフォルダー選択を完了できず、ネイティブ端末からの実動作確認は引き続き残る。
- `npm run bundle:macos` で `wsctl` を同梱したローカル検証用の `sdedit.app` を生成できるようにした。Tauri の初回試行では実行ファイルの書き換え後に署名検証が失敗したため、書き換えを無効にし、同梱 CLI とアプリの順にアドホック署名を付けた。macOS arm64 で生成、同梱バイナリの配置、`codesign --verify --deep --strict`、バンドルからの起動とネイティブメニューを確認した。アプリ内端末での CLI 操作、外部配布用の署名・公証とインストーラーは残る。
- Tauri CLI がバンドル時に正規化する依存関係の表記を `Cargo.toml` に反映した。依存バージョンと機能の有効化状態は同じ。
- Windows の名前付きパイプを追加する準備として、ローカル制御の JSON メッセージ処理を CLI とアプリ間で共通化した。要求と応答の両方に終端改行と16 KiBの上限を適用する。上限ちょうどの受理、上限超過と終端なしの拒否を CLI のテストで確認し、デスクトップ側の14件も通過した。Windows の接続処理は残る。
- `wsctl open` が以前使ったエディタグループを再利用する条件に、呼び出し元のすぐ右にあることを加えた。初回実装で参照した Dockview のモデル要素は実行時に取得できなかったため、グループ要素を使うように修正した。模擬 IPC で、隣接時の再利用と、間に端末を追加した後に呼び出し元の右に新しいエディタが開くことを確認した。ビルドは通過。デスクトップでのドラッグを含む操作確認は残る。
- Windows のローカル制御に名前付きパイプを追加した。アクセスは現在のユーザーの SID に限定し、リモート接続を拒否する。CLI と Windows 専用の往復テストを Windows x64 向けに型検査し、アプリ側のパイプ処理も Tokio を使った単体の型検査で確認した。共有ハンドラーには非同期タスクで必要な `Sync` 制約を追加した。macOS では CLI 1件とデスクトップ14件が通過した。Windows 向けアプリアイコンを追加したが、macOS からのデスクトップ全体のクロスチェックは `llvm-rc` がなくリソース生成で止まった。Windows 上でのビルドと往復テストの実行は残る。
- Windows 上で `wsctl.exe open` を別プロセスとして起動し、空白を含むファイル名、呼び出し元の端末 ID、行・列が名前付きパイプを通って届くことを検証するテストを追加した。Windows x64 向けの型検査は通過。実行結果は CI で確認する。
- Windows の端末メタデータに、起動したプロセス名と、プロセスツリー配下の IPv4／IPv6 待ち受け TCP ポートを追加した。macOS の Rust テスト14件と、Windows x64 向けのメタデータモジュール・テストの型検査が通過した。Windows 上での実行結果は CI で確認する。
- Windows の端末メタデータのテストを、IPv4 と IPv6 の両方でループバックの待ち受けソケットを開き、それぞれのポートを検出する形に拡張した。Windows x64 向けの型検査は通過。実行は Windows CI で確認する。
- Windows で既存の OSC 7 ハンドラーを拡張した。ローカルのドライブパスを Rust 側で正規化し、ワークスペース内のディレクトリに限って CWD と Git 情報を反映する。PowerShell から通知する例を README に記載した。既定の PowerShell プロンプトは自動で変更しない。
- Windows の既定 PowerShell 起動時に、既存のプロンプトを呼び出した上でディレクトリを OSC 7 で通知する処理を追加した。ユーザープロファイルへの書き込みは不要。Windows CI で ConPTY を介した起動時の通知と空白を含むディレクトリへの移動を確認するテストを追加した。macOS の Rust テスト14件は通過した。
- Windows CI で、実際に開いた IPv4／IPv6 の待ち受けポートとプロセス名が取得できることを確認した。PowerShell の作業ディレクトリ通知は後続の CI で確認中。[Windows CI](https://github.com/anonym-studio/sdedit/actions/runs/45867832637)
- ファイル・フォルダーの絶対パスを入力するドロップ先がターミナル本文であることを README に明記した。OS ごとのファイルマネージャーからの操作確認は引き続き残る。
- macOS 実機でターミナルへのファイルドロップが入力されないとの報告を受けた。WKWebView が返す座標を Retina の倍率でもう一度割っていたため、macOS では座標をそのまま使うよう修正した。Explorer からのドラッグは、WebView がネイティブイベントだけを返す場合も同じドラッグ状態からパスを取得する。模擬 IPC で Retina 相当の倍率と2端末を使い、外部パスと Explorer のパスがドロップ先の端末だけに入り、HTML とネイティブ両方の通知でも重複しないことを確認した。実機での再確認が残る。
- ドロップ修正を含む macOS arm64 の `sdedit.app` を `npm run bundle:macos` で生成し、署名の検証が通過した。
- Windows CI の初回 PowerShell テストでは、終了処理のタイムアウトが通知の検証結果を覆っていた。Windows で作業ディレクトリの通知に使われる OSC 9;9 を既定 PowerShell から送り、OSC 7 も受理するようにした。ConPTY テストは通知に失敗した場合の端末出力を表示するようにした。[最初の失敗ログ](https://github.com/anonym-studio/sdedit/actions/runs/45868326844) · [Windows Terminal のシェル連携仕様](https://github.com/MicrosoftDocs/terminal/blob/main/TerminalDocs/tutorials/shell-integration.md)
- 利用者が macOS 実機でターミナルへのパス入力を確認した。通常の絶対パスはクオートせず、空白やシェルの特殊文字を含むパスは1つの引数として渡すためにクオートするよう変更した。ユーザーが示した実例、日本語のみ、空白・シェル展開文字を含むケースを比較し、Windows PowerShell の形式も検証した。
- ターミナルへのドロップとクリップボード貼り付けで、NUL・ESC などの端末制御文字を拒否し、画面に理由を表示するようにした。通常の日本語とタブは入力でき、改行のある入力は確認する。制御文字の判定を Node.js で検証した。
- PowerShell の ConPTY テストの失敗時ログには、カーソル位置の問い合わせ `CSI 6 n` だけが出ていた。実際の端末に合わせて、テストからもカーソル位置を返信するよう修正した。Windows CI で再検証する。[失敗ログ](https://github.com/anonym-studio/sdedit/actions/runs/45870080726)
- Windows CI で、ConPTY を介して既定 PowerShell の起動時と空白を含むディレクトリへの移動後に OSC 9;9 が届くことを確認した。デスクトップの Rust テスト11件、CLI テスト3件が通過した。[Windows CI](https://github.com/anonym-studio/sdedit/actions/runs/45909369730)
- macOS の zsh に、通常・日本語と空白入り・引用符入りの3パスを渡し、元の絶対パスが独立した3引数として届くことを確認した。
- Windows CI の手動実行で、リリースビルドした `sdedit.exe` と `wsctl.exe` を1つの検証用アーティファクトとして取得できるようにした。通常の push とプルリクエストではビルド・テストを実行する。成果物の生成と中身は手動実行で確認する。
- Windows x64 の検証用 ZIP の初回ビルドが通過した。成果物をダウンロードし、同じディレクトリにある `sdedit.exe` が GUI 用、`wsctl.exe` がコンソール用の x86-64 PE32+ 実行ファイルであることを確認した。Windows でのアプリ起動と画面操作の確認は残る。[検証用 ZIP](https://github.com/anonym-studio/sdedit/actions/runs/45909989645/artifacts/15159864405)
- N1（P0）と N2（P1）を修正した。`OutputFlow::reserve` の 10 秒タイムアウトを撤廃して明示的な受信確認または終了まで待機するようにし、`stalled_output_resumes_without_terminating_pty_when_acknowledged` でウィンドウ到達後の再開を検証した。また、端末フォーカス時のペイン分割（`Alt+Shift+矢印`）・前後移動（`Alt+PageUp/PageDown`）を `matchPaneShortcut` に統合して `terminalIntercept` 対象とし、設定（`terminalPaneShortcuts`）での無効化とコマンドパレット・メニューへの前後移動追加を行い、`tests/keybindingService.test.mjs` を `npm run check` に組み込んだ。デスクトップ実機での操作確認と各 OS の CI 実行は残る。
- N5・N6・N4（いずれも P1）を修正した。N5 は上書き解決成功時のエラー消去、別名保存の既存ファイル衝突時の専用メッセージ、外部削除された未編集タブの再作成・別名保存対応を追加した。N6 は `src/services/textDiff.ts` で行単位の差分から複数変更を生成するようにし、先頭・末尾の同時外部変更でも中間の未変更行のカーソル位置を保持できるようにした（`tests/editorDocument.test.mjs` を追加し `npm run check` に組み込んだ）。N4 は `PtyLaunch` により任意プログラム起動と設定シェル起動を分離し、Unix の指定シェルをログインシェル（`-l`）として起動するようにした（Windows の PowerShell 指定時も既定と同様の CWD 通知付き）。デスクトップ実機での確認と各 OS の CI 実行は残る。
- D2 の方針に沿って N3・N7・N8（いずれも P1）を修正した。N3 は `file_watcher.rs` で `.git` の状態ファイル（`HEAD` / `index` / `refs` 等）およびリンク済み Worktree の `gitdir`・`commondir` を分類監視して `git:changed` を配信するようにし、Rust 単体テストを追加した。N7 は `DiffTab.tsx` で非表示中の更新保留、取得中通知の集約、同一対象更新時の差分表示維持を実装した。N8 は `src/services/workspaceChanges.ts` で TypeScript/JavaScript のソースと設定ファイル以外の変更・ビルド生成物による言語プロジェクト無効化を除外し、`languageService.ts` の読み込み中競合も再試行するようにした（`tests/workspaceChanges.test.mjs` を追加）。デスクトップ実機での操作確認と各 OS の CI 実行は残る。
- L2（TypeScript 言語ワーカーのアイドル自動終了）と N10（対話的な端末出力の遅延解消）を実装した。`WorkspaceLanguageService` はリクエスト完了後 60 秒間アイドル状態が続くとワーカーを終了し、次回要求時に透過的に再起動する（`tests/languageService.test.mjs` で自動終了・再起動と N8 読み込み中リトライを検証）。`pty_manager.rs` の `send_output` は直前送信から集約間隔（8 ms）以上空いている出力を待機せずに即送信し、連続出力時のみ 8 ms / 64 KiB で束ねるようにした（`pty_output_sends_interactive_chunks_immediately_after_idle_gap` で検証）。実機でのメモリ・起動時間計測（L0）は残る。
- N17・N18（P1）と設計文書の食い違いを解消した。ペイン最大化のショートカットを `Cmd/Ctrl+Shift+M` に変更してエディタの Redo（`Cmd/Ctrl+Shift+Z`）との衝突をなくし、エディタフォーカス時は `Alt+Shift+矢印`（上下左右すべて）をエディタへ渡すようにした（`tests/keybindingService.test.mjs` に回帰テストを追加）。あわせて `docs/architecture.md`（3.1 / 3.2）と `docs/ipc_api.md`（2.2〜2.4）を実装と一致させた。
- N9・N12（P2）を修正した。N9 は `formatPastePreview` により貼り付け確認に行数・文字数および先頭・末尾を表示するようにし、`tests/terminalPaste.test.mjs` を追加した。N12 は Unix 端末終了時の `SIGHUP` 後猶予を最大 1.5 秒（50 ms ポーリングで正常終了時は即完了）へ延長し、`kill_all` の並行終了と `pty_kill` の `spawn_blocking` 化を行い、`kill_all_terminates_multiple_sessions_in_parallel` で検証した。
- N11・N13（P2）を修正した。N11 は `pty_metadata.rs` で `lsof -nP -iTCP -sTCP:LISTEN -Fpn` の結果を全端末で 2 秒間共有キャッシュするように統合し（プロセス一覧キャッシュも 2 秒に揃え、既存の `type_complexity` clippy 警告も解消）、PID ごとのポート抽出テストを更新した。N13 は `files.rs` にクイックオープン用のファイル一覧キャッシュ（10 秒 TTL）と `file_watcher.rs` からの `create` / `remove` / `rescan` 連動無効化を追加し、`quick_open_reuses_cached_index_until_invalidated` で検証した。
- N14・N15（P2）を改善した。N14 は `files.rs` のリネーム衝突を `conflict` として返し、`EditorDocument.rename` と `WorkspaceHandle.renamePath` でファイル／フォルダーの名前変更に開いているタブを追従させ、`fs_remove` 確認ダイアログに未保存タブの警告を追加した（`tests/editorDocument.test.mjs` にリネーム追従テストを追加）。N15 は Explorer 上部に未信頼時の状態表示と `Trust…` ボタンを追加し、DiffTab を開かずに Git を有効化できるようにした。ごみ箱への移動と信頼状態の永続化方針は残る。
- Phase 1 Step 5 のプラグイン境界インターフェイス（`src/plugins/types.ts`、`src/plugins/pluginRegistry.ts`）を実装し、権限チェック・イベント配信・コマンドパレット統合と単体テスト（`tests/pluginRegistry.test.mjs`）を追加した。あわせて N16 の一部として、アプリバー・Explorer・ワークスペースのツールバー文言を日英翻訳辞書（`displayLanguage.ts`）へ統合した。
- フロントエンド単体テスト（`npm run test:frontend`）を 3 OS の CI ワークフローへ追加し、PR [#1](https://github.com/anonym-studio/sdedit/pull/1)（`2d3eb36`）で macOS・Ubuntu 24.04・Windows 2025 の全 CI ジョブが通過した（[検証記録](../test_results/2026-11-28_macOS.md)）。残作業はデスクトップ実機での画面操作確認（RT01・RT02 等）と性能実測（L0）。
- UI/UX と設定機能を大幅に改善した。設定タブ（`SettingsTab.tsx`）にスクロール可能なレイアウト（`.settings-panel`）とセクション構成を導入し、アプリバー・ツールバー・ボタン・タブバーの密度を引き締めた。UI テーマ（`dark` / `light` / `midnight`）、エディタテーマ（`abyss` / `light` / `nord` / `monokai` / `solarized-dark`）、ターミナルテーマ（5種）、エディタ・ターミナルそれぞれのフォントサイズ／フォントファミリー、エディタの行折り返し設定を追加し、開いているビューへ即時反映するようにした（`tests/settings.test.mjs` を追加）。また、Explorer 右クリックから選択ファイル／フォルダーを OS のファイルマネージャーで表示する `fs_reveal_in_os` を追加した。
- 画面最下部のステータスバー（VS Code 参考）とエディタ基本操作の拡充を実装した。`StatusBar.tsx` と `statusBarStore.ts` で Git ブランチ／未信頼ボタン、カーソル位置（クリックで行へ移動）・インデント（自動判定＋クリック切替）・文字コード・改行コード・言語名・折り返しトグルを表示し、`showStatusBar` 設定・View メニュー・コマンドパレットから表示／非表示を切り替えられるようにした。エディタでは `indentWithTab`、インデント自動判定（`editorMeta.ts`）、行の折り返し（`Alt+Z` / View メニュー / 右クリック / ステータスバー）、空白文字表示（`highlightWhitespace`）、行へ移動ダイアログ（`Ctrl+G` / View メニュー / ステータスバー）、すべて保存（`Save All` / File メニュー）、拡充した右クリックメニュー（切り取り・コピー・貼り付け・すべて選択・折り返し・空白表示・パスコピー・OS で表示等）を実装し、`tests/editorMeta.test.mjs` を追加した。
- GitHub Actions の無料枠消費を抑えるため、`unix.yml` と `windows.yml` を `main` への push（文書のみ変更時は `paths-ignore` で除外）および手動実行（`workflow_dispatch`）のみに整理し、`concurrency` と npm / Rust キャッシュ（`Swatinem/rust-cache@v2`）を導入した。10 倍倍率の `macos-latest` は手動実行時のみとし、自動実行は Ubuntu と Windows に絞った。
- `feat/editor-ux-and-enhancements` ブランチでエディタの UX・E0/E1 機能を実装した。エディタツールバーと右クリックメニューに「ディスクから再読み込み（Reload from Disk）」を追加し、入力欄以外の不要な WebView 標準コンテキストメニュー（Reload 等）を抑止した。最上部タイトルバー（`.app-bar` / `.app-bar-macos`）の左右バランスと高さを整えた。あわせて `docs/editor_enhancement.md` の E0（B5: JSONC のコメント／末尾カンマ対応、B6/LG-01: `Dockerfile`・`Makefile`・`.env`・C/C++/Java/SQL/XML/Diff/INI/PowerShell/Ruby/Lua の遅延読み込み登録表、B7: `Cmd/Ctrl+W`・`Ctrl+Tab`・`Cmd/Ctrl+Alt+S`）と E1（ED-04: フォーカス移動時の自動保存、ED-05: 保存時の末尾空白削除・最終改行挿入）を実装し、フロントエンド単体テスト（27件）を通過させた。
- 同ブランチで E1 の実用機能（PV-01: Markdown の Source / Split / Preview 3 モード切替と横並びライブプレビュー、NV-02: クイックオープンでの `file:line` / `file:line:col` 行・列指定ジャンプ、ST-01: 設定フォームの検索フィルター、NV-04: 空スタート画面の最近のフォルダー一覧と `open_workspace_path` IPC）を実装した。
- 同ブランチで macOS オーバーレイタイトルバーの整列・高さ調整（`.app-bar` を高さ 38px へ調整、`tauri.conf.json` の `trafficLightPosition` を `{ x: 14, y: 24 }` へ修正してトラフィックライトと中央線を揃え、`.app-bar-macos .app-identity` に左余白を移してクイックオープンをウィンドウ中央へ配置）を実施した。あわせて ED-03（`.editorconfig` 解析・ワークスペース内探索・インデント／改行／保存時整形への自動適用）、VW-05（エディタフォントの拡大・縮小・リセット `Cmd/Ctrl + = / - / 0` と View メニュー／コマンドパレット）、NV-02（クイックオープン空検索時の最近開いたファイル優先表示）、NV-03（移動履歴の戻る・進む `Ctrl+-` / `Ctrl+Shift+-`・`Alt+Left/Right`）を実装した。
- 同ブランチで `trafficLightPosition.y` を 21 へ微調整し、さらに E1 の残機能として NV-09（全文検索の単語単位検索・対象/除外 glob フィルター）、NV-01（Explorer のファイル／フォルダー複製 `fs_copy`）、ST-03（Explorer・検索タブ・タブ右クリックメニュー・空スタート画面の日英翻訳適用）を実装した。
- 同ブランチで NV-07（画像ファイルのタブ内プレビュー表示：`fs_read_image` IPC、CSP への `img-src 'self' data:` 追加、チェッカーボード背景・解像度／サイズ表示・Fit / 100% / 拡大縮小ズーム・再読み込み対応）を実装した。
- 同ブランチで GT-03（Diff タブからのステージ済み変更コミット `git_commit` と、ネイティブ確認ダイアログ付きの変更破棄 `git_discard`）を実装した。
- 同ブランチで `.github/workflows/release.yml` を追加した。`release` / `release:minor` / `release:major` ラベル付き PR の `main` マージ（または `v*` タグ push / `workflow_dispatch`）を起点に、3 OS（macOS arm64 / Windows x64 / Linux x64）のリリースビルドを実行し、全 OS 成功後にタグ更新と GitHub Releases への即公開（`SHA256SUMS.txt` 付き）を行う。

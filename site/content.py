"""Bilingual product site copy. Keep chapter slugs aligned across languages."""

SLUGS = ('getting-started', 'workspace-layout', 'editor-and-files', 'git-and-trust', 'terminals-and-agents', 'settings-and-faq')
PRODUCT = {
    'name': 'sdedit',  # Provisional product name and icon; replace here when branding is final.
    'release': 'https://github.com/anonym-studio/sdedit/releases/latest',
    'repo': 'https://github.com/anonym-studio/sdedit',
}

COPY = {
 'ja': {
  'tagline': 'コードと複数のエージェントを、ひとつの作業空間に。',
  'intro': 'ターミナル、エディタ、差分、検索を自由に並べる軽量なデスクトップワークスペース。CLI エージェントを同時に動かしながら、ローカルのコードを確認・編集できます。',
  'download': '最新版をダウンロード', 'manual': 'マニュアルを読む', 'features': 'できること',
  'availability': '対応環境と現状', 'roadmap': 'これから', 'language': 'English',
  'chapters': ['導入と初回起動', 'ワークスペースとタブ', 'エディタとファイル', 'Git とフォルダーの信頼', '端末とエージェント', '設定・ショートカット・FAQ'],
  'cards': [
   ('自由なタブ配置', 'ファイルツリー以外のツールをタブで開き、ドラッグで分割・移動し、操作ボタンやショートカットで最大化できます。'),
   ('ローカルで軽快', 'Tauri v2、Rust、CodeMirror 6 を使い、編集作業は手元で完結します。'),
   ('複数エージェントを見渡す', '複数端末の状態、入力待ち時間、通知を一覧し、wsctl でアプリを操作できます。'),
   ('外部編集に強い', '外部変更の同期、未保存内容の復元、Git のディレクトリ単位の変更表示に対応します。')],
  'platforms': 'macOS（Apple Silicon）は v0.1.1 から Developer ID 署名・公証済み。Windows x64 と Linux x64 も配布しています。3 OS の自動ビルドは通過していますが、Windows / Linux の実機検証は継続中です。',
  'provisional': '「sdedit」は暫定名称です。現在のアプリアイコンも今後変更予定です。',
  'future': 'エディタ機能、エージェントとの協働機能、プラグイン、他 OS での使い勝手を順次拡充する計画です。',
  'pages': {
   'getting-started': [
    ('ダウンロード', '<p><a href="{release}">GitHub Releases の最新版</a>から OS に合うアーカイブを取得します。macOS は arm64 ZIP、Windows は x64 ZIP、Linux は x64 tar.gz です。SHA256SUMS.txt で整合性を確認できます。</p>'),
    ('初回起動', '<p><strong>macOS:</strong> ZIP を展開し、sdedit.app を Applications に移動します。v0.1.1 以降は Developer ID 署名・公証済みです。初回の確認画面で「開く」を選択します。</p><p><strong>Windows:</strong> sdedit.exe と wsctl.exe を同じフォルダーに置きます。Microsoft Edge WebView2 Runtime が必要です。SmartScreen が表示された場合は内容を確認して実行します。</p><p><strong>Linux:</strong> WebKitGTK 4.1 ランタイムを用意し、sdedit と wsctl を同じディレクトリに展開して実行します。</p>'),
    ('フォルダーを開く', '<p>スタート画面の <strong>Open Folder</strong> で作業フォルダーを選びます。最近のフォルダーからも再開できます。CLI からは <code>sdedit /path/to/project</code> で指定できます。ウィンドウとタブ配置は保存され、次回に復元されます。</p><figure><img src="{assets}/img/img01.png" alt="Open Folder と最近のフォルダーがあるスタート画面" loading="lazy"><figcaption>macOS のスタート画面</figcaption></figure>')],
   'workspace-layout': [
    ('タブとペイン', '<p>左の Explorer 以外のエディタ、端末、Search、Git Changes、Problems、Output、Settings などはタブとして扱います。タブをドラッグして順序を変えたり、上下左右へドロップしてペインを分割できます。</p><figure><img src="{assets}/img/img05.png" alt="3 つの端末ペインとエディタのタブを分割した画面" loading="lazy"></figure>'),
    ('最大化と復元', '<p>アクティブなペインは <kbd>Cmd/Ctrl+Shift+M</kbd> で最大化・復元できます。<kbd>Alt+PageUp</kbd> と <kbd>Alt+PageDown</kbd> でペインを移動し、<kbd>Ctrl+Tab</kbd> で同じペイン内のタブを切り替えます。</p>'),
    ('仮開きとレイアウト', '<p>Explorer で単クリックしたファイルは仮開きになり、別のファイルを選ぶと置き換わります。固定したいときはタブをピン留めします。閉じたタブはコマンドパレットの「閉じたタブを復元」から戻せます。フォルダーごとのタブ配置は自動保存されます。</p>')],
   'editor-and-files': [
    ('編集と保存', '<p><kbd>Cmd/Ctrl+P</kbd> でファイルを検索し、<code>path/to/file.ts:42:5</code> の形式で行・列に移動できます。<kbd>Cmd/Ctrl+N</kbd> で無題ファイルを作成し、<kbd>Cmd/Ctrl+S</kbd> で保存します。自動保存や保存時整形は設定から変更できます。</p>'),
    ('外部編集と Hot Exit', '<p>エージェントなどがファイルを外部編集すると、未保存の変更がないバッファーはカーソル位置を維持して再読み込みされます。未保存の変更がある場合は競合解決で比較、別名保存、上書き、再読み込みを選べます。未保存内容は Hot Exit で退避され、再起動時に復元されます。</p>'),
    ('検索とプレビュー', '<p><kbd>Cmd/Ctrl+Shift+F</kbd> でワークスペース全文検索を開きます。正規表現、単語単位、対象・除外の指定、置換プレビューに対応します。Markdown は Source / Split / Preview を切り替えられ、PNG・JPEG などの画像はズームできます。1 MiB 超の UTF-8 ファイルは先頭 1 MiB の読み取り専用表示です。</p>')],
   'git-and-trust': [
    ('フォルダーの信頼', '<p>初めて開くフォルダーでは、信頼を許可するまで Git コマンドを実行しません。Explorer の <strong>Trust…</strong> から許可できます。設定の <strong>Trusted Folders</strong> で一覧の確認と信頼の取り消しができます。</p>'),
    ('変更を見る', '<p>Explorer は変更ファイルと、そのファイルを含む祖先ディレクトリに状態の印を表示します。<strong>Git Changes</strong> タブで作業ツリーとステージの差分を確認し、2 ファイルを比較できます。</p>'),
    ('ステージ・コミット・破棄', '<p>Git Changes ではファイル単位のステージと解除、コミット、未ステージ変更の破棄ができます。破棄前に対象と内容を確認してください。コミットにはステージ済みの変更が含まれます。ワークスペース外の変更がステージされている場合、コミットは拒否されます。</p>')],
   'terminals-and-agents': [
    ('複数端末と状態', '<p><strong>New Terminal</strong> で端末を追加します。タブ名の変更と 6 色の色分けが可能です。Terminal Status では実行中・入力待ち・完了・異常の状態と判定根拠を表示し、待ち時間順に端末へ移動できます。端末内検索は <kbd>Cmd/Ctrl+F</kbd> です。</p>'),
    ('wsctl', '<p>同梱の <code>wsctl</code> はアプリ内端末の PATH に追加され、端末 ID は <code>APP_PANE_ID</code> で渡されます。<code>ping</code> は接続確認、<code>list</code> は端末一覧、<code>open README.md 12 3</code> はファイル表示、<code>split right</code> は端末分割、<code>notify completed "Done"</code> は通知です。</p><pre><code>wsctl list\nwsctl split right npm test\nwsctl send "$APP_PANE_ID" "echo hello"\nwsctl send --enter --to agent "npm test"</code></pre><p>macOS と Linux では、<code>list</code>、<code>split</code>、<code>send</code> の接続元がアプリ内端末のプロセスであることを確認します。Windows は現在のユーザーに限定したローカルの名前付きパイプを使用します。<code>send</code> は通常貼り付けのみで、<code>--enter</code> は受け側の端末本文の右クリックメニューで個別に許可した場合だけ実行します。設定で端末間制御を一括無効化できます。</p>'),
    ('Agent Hooks', '<p>設定の <strong>Agent Hook Templates (wsctl notify)</strong> で Claude Code、Gemini CLI、Codex CLI 向けテンプレートを選びます。対象ファイルとスニペットを確認し、既存設定を貼り付けてマージ差分をプレビューしてからコピーし、各ツールの設定ファイルへ手動で適用します。アプリは設定ファイルを自動変更しません。</p>')],
   'settings-and-faq': [
    ('設定と言語', '<p>Settings タブでは UI テーマ（System / Dark / Light / Midnight）、エディタ・端末テーマ、フォント、シェル、English / 日本語、保存、端末間制御などを変更できます。フォームと JSON の両方で設定できます。</p>'),
    ('主なショートカット', '<p><kbd>Cmd/Ctrl+Shift+P</kbd> コマンドパレット、<kbd>Cmd/Ctrl+P</kbd> クイックオープン、<kbd>Cmd/Ctrl+Shift+F</kbd> 全文検索、<kbd>Cmd/Ctrl+B</kbd> Explorer 表示切替、<kbd>Cmd/Ctrl+Shift+M</kbd> ペイン最大化です。主要コマンドの割り当ては設定で変更でき、重複や標準操作との衝突を検出します。端末ではシェル操作を優先します。</p>'),
    ('FAQ', '<p><strong>Git が使えない:</strong> フォルダーを信頼してください。<strong>外部編集と競合した:</strong> 比較して保存方法を選んでください。<strong>不具合の調査:</strong> About ダイアログにエラーログ <code>sdedit-errors.log</code> の場所が表示されます。報告時は OS、アプリ版、再現手順を添えてください。</p>')]
  }
 },
 'en': {
  'tagline': 'Code and multiple agents in one workspace.',
  'intro': 'A lightweight desktop workspace where terminals, editors, diffs, and search can be arranged freely. Run CLI agents side by side while reviewing and editing local code.',
  'download': 'Download latest release', 'manual': 'Read the manual', 'features': 'What you can do',
  'availability': 'Platforms and current status', 'roadmap': 'What comes next', 'language': '日本語',
  'chapters': ['Getting started', 'Workspace and tabs', 'Editor and files', 'Git and folder trust', 'Terminals and agents', 'Settings, shortcuts, and FAQ'],
  'cards': [
   ('Arrange tabs freely', 'Open tools other than the file tree as tabs. Drag tabs to split or move them, and maximize panes with the toolbar or a shortcut.'),
   ('Lightweight and local', 'Built with Tauri v2, Rust, and CodeMirror 6 for work on your own machine.'),
   ('Keep agents in view', 'See terminal states, waiting time, and notifications, and control the app with wsctl.'),
   ('Handle external edits', 'Sync external changes, restore unsaved work, and see Git changes on parent folders.')],
  'platforms': 'macOS (Apple Silicon) builds are signed with Developer ID and notarized from v0.1.1. Windows x64 and Linux x64 builds are also available. Automated builds pass on all three platforms; hands-on Windows and Linux testing continues.',
  'provisional': '“sdedit” is a provisional name. The current app icon will also change.',
  'future': 'Planned work includes deeper editor tools, agent collaboration, plugins, and platform improvements.',
  'pages': {
   'getting-started': [
    ('Download', '<p>Get the appropriate archive from the <a href="{release}">latest GitHub Release</a>: arm64 ZIP for macOS, x64 ZIP for Windows, or x64 tar.gz for Linux. Use SHA256SUMS.txt to verify the download if needed.</p>'),
    ('First launch', '<p><strong>macOS:</strong> Extract the ZIP and move sdedit.app to Applications. Releases from v0.1.1 are Developer ID signed and notarized. Choose Open at the first-launch confirmation.</p><p><strong>Windows:</strong> Keep sdedit.exe and wsctl.exe in the same folder. Microsoft Edge WebView2 Runtime is required. Review any SmartScreen prompt before running.</p><p><strong>Linux:</strong> Install the WebKitGTK 4.1 runtime, extract sdedit and wsctl to the same directory, and run sdedit.</p>'),
    ('Open a folder', '<p>Choose <strong>Open Folder</strong> on the start screen or reopen a recent folder. You can also use <code>sdedit /path/to/project</code> from a shell. Window and tab layouts are saved and restored.</p><figure><img src="{assets}/img/img01.png" alt="Start screen with Open Folder and recent folders" loading="lazy"><figcaption>Start screen on macOS</figcaption></figure>')],
   'workspace-layout': [
    ('Tabs and panes', '<p>Except for Explorer on the left, editors, terminals, Search, Git Changes, Problems, Output, Settings, and other tools open as tabs. Drag a tab to reorder it or drop it at an edge to split the workspace.</p><figure><img src="{assets}/img/img05.png" alt="Three terminal panes beside a pane of editor and terminal tabs" loading="lazy"></figure>'),
    ('Maximize and restore', '<p>Use <kbd>Cmd/Ctrl+Shift+M</kbd> to maximize or restore the active pane. <kbd>Alt+PageUp</kbd> and <kbd>Alt+PageDown</kbd> move between panes; <kbd>Ctrl+Tab</kbd> switches tabs within a pane.</p>'),
    ('Preview tabs and layout', '<p>A single click in Explorer opens a preview tab, which the next file can replace. Pin a tab to keep it. Restore a closed tab from the command palette. The tab layout is saved per folder automatically.</p>')],
   'editor-and-files': [
    ('Edit and save', '<p>Use <kbd>Cmd/Ctrl+P</kbd> to find a file; <code>path/to/file.ts:42:5</code> also jumps to a line and column. <kbd>Cmd/Ctrl+N</kbd> creates an untitled file and <kbd>Cmd/Ctrl+S</kbd> saves it. Configure auto save and save formatting in Settings.</p>'),
    ('External edits and Hot Exit', '<p>When an agent edits a file outside sdedit, a clean buffer reloads while preserving the cursor. If the buffer has unsaved edits, resolve the conflict by comparing, saving as another file, overwriting, or reloading. Hot Exit saves unsaved text for restoration after restart.</p>'),
    ('Search and preview', '<p><kbd>Cmd/Ctrl+Shift+F</kbd> opens workspace search with regex, whole-word matching, include/exclude filters, and replace preview. Markdown has Source, Split, and Preview modes; PNG, JPEG, and other supported images can be zoomed. UTF-8 files above 1 MiB show a read-only preview of the first 1 MiB.</p>')],
   'git-and-trust': [
    ('Trust a folder', '<p>Git commands do not run in a newly opened folder until you trust it. Use <strong>Trust…</strong> in Explorer to allow them. Settings → <strong>Trusted Folders</strong> lists trusted folders and lets you revoke trust.</p>'),
    ('Inspect changes', '<p>Explorer marks changed files and ancestor folders containing changed files. The <strong>Git Changes</strong> tab shows working-tree and staged diffs and supports comparing two files.</p>'),
    ('Stage, commit, discard', '<p>In Git Changes, stage or unstage individual files, commit, or discard unstaged changes. Check the target and contents before discarding. A commit includes staged changes. If a staged file is outside the workspace, sdedit refuses the commit.</p>')],
   'terminals-and-agents': [
    ('Multiple terminals and state', '<p>Use <strong>New Terminal</strong> to add terminals. Rename tabs and choose from six colors. Terminal Status shows running, waiting, completed, or error states with the evidence behind each state; you can jump to terminals in waiting-time order. Search scrollback with <kbd>Cmd/Ctrl+F</kbd>.</p>'),
    ('wsctl', '<p>The bundled <code>wsctl</code> is added to PATH inside app terminals, and <code>APP_PANE_ID</code> identifies the current terminal. <code>ping</code> checks connectivity, <code>list</code> lists terminals, <code>open README.md 12 3</code> opens a file, <code>split right</code> opens a shell pane, and <code>notify completed "Done"</code> reports completion.</p><pre><code>wsctl list\nwsctl split right npm test\nwsctl send "$APP_PANE_ID" "echo hello"\nwsctl send --enter --to agent "npm test"</code></pre><p>On macOS and Linux, sdedit verifies that <code>list</code>, <code>split</code>, and <code>send</code> come from a process launched by an app terminal. Windows uses a local named pipe restricted to the current user. Normally <code>send</code> pastes text; <code>--enter</code> executes only if the receiving terminal explicitly allows it in its context menu. Settings can disable terminal control globally.</p>'),
    ('Agent Hooks', '<p>In Settings, open <strong>Agent Hook Templates (wsctl notify)</strong> and choose a template for Claude Code, Gemini CLI, or Codex CLI. Review the target file and snippet, optionally paste your existing config to preview the merged diff, then copy and apply it manually. The app never edits those files automatically.</p>')],
   'settings-and-faq': [
    ('Settings and language', '<p>The Settings tab controls System / Dark / Light / Midnight UI themes, editor and terminal themes, fonts, shell, English / Japanese, saving, and terminal control. Settings can be edited through a form or JSON.</p>'),
    ('Key shortcuts', '<p><kbd>Cmd/Ctrl+Shift+P</kbd> opens the command palette, <kbd>Cmd/Ctrl+P</kbd> quick open, <kbd>Cmd/Ctrl+Shift+F</kbd> workspace search, <kbd>Cmd/Ctrl+B</kbd> toggles Explorer, and <kbd>Cmd/Ctrl+Shift+M</kbd> maximizes a pane. Reassign major commands in Settings; duplicate and standard-key conflicts are detected. Shell shortcuts take priority in terminals.</p>'),
    ('FAQ', '<p><strong>Git is disabled:</strong> Trust the folder first. <strong>An external edit conflicts:</strong> Compare versions and choose a save option. <strong>Need error details:</strong> The About dialog shows the path to <code>sdedit-errors.log</code>. Include OS, app version, and reproduction steps in a report.</p>')]
  }
 }
}

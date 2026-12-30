"""Japanese copy. Verify UI labels, keys, and limits against the source before editing.

Placeholders: {release} {repo} {version} {assets} {manual}
"""

COPY = {
    'locale': 'ja_JP',
    'language_name': '日本語',
    'switch_language': 'English',
    'tagline': 'CLI エージェント向けのデスクトップワークスペース',
    'site_title': 'sdedit — 複数の CLI エージェントと使うデスクトップワークスペース',
    'intro': '端末、エディタ、差分、検索をタブとして並べるデスクトップアプリです。CLI エージェントを複数の端末で動かしながら、ローカルのコードを確認・編集します。',
    'nav_home': 'ホーム',
    'nav_manual': 'マニュアル',
    'nav_label': 'メインメニュー',
    'skip': '本文へ移動',
    'preview_badge': 'プレリリース',
    'download': '最新版をダウンロード',
    'read_manual': 'マニュアルを読む',
    'meta_line': '{version} · MIT License · macOS / Windows / Linux',
    'provisional': '「sdedit」は暫定名称です。',
    'hero_alt': 'エクスプローラーの右に、TypeScript のファイルを開いたエディタと、上下に分けた 2 つの端末を並べた sdedit の画面',
    'hero_image': 'img05-ja.webp',
    'features_title': '特徴',
    'cards': [
        ('タブのレイアウト', 'Explorer 以外の主な画面（エディタ、端末、検索、Git の変更、問題、出力、設定など）はタブです。ドラッグで分割・移動し、ペインを最大化できます。別のフォルダーは、別のウィンドウで同時に開けます。'),
        ('タブグループ', '作業ごとにタブと分割配置をまとめ、キー操作で切り替えます。隠れたグループの端末は動き続け、配置は次回に復元します。'),
        ('ローカルで動くアプリ', 'Tauri v2（Rust と OS の WebView）と CodeMirror 6 で構成します。エディタと端末の機能に外部のサービスは使いません。配布アーカイブは約 7〜9 MB です（v0.1.6）。'),
        ('複数の端末', '端末ごとに実行中・入力待ち・完了・異常・待機の状態と判定の根拠を保持し、待ち時間順の一覧から移動できます。状態は端末の合図と wsctl の通知から判定します。'),
        ('外部編集と未保存内容', '外部で変更されたファイルは、未編集なら再読み込みします。未保存の変更がある場合は上書きせず、比較して選びます。未保存の内容は退避して復元します（上限があります）。'),
        ('wsctl と権限', 'アプリ内の端末から、ファイル表示、ペイン分割、通知、状態の取得、文字列の送信ができます。送信先での実行は、受け側で許可した端末だけです。信頼していないフォルダーでは Git を実行しません。'),
        ('エージェント用スキル', 'wsctl の使い方と守るルールを記述した wsctl-terminals スキルを同梱し、アプリからインストールできます。'),
    ],
    'skill_title': 'エージェント用スキル',
    'skill_lead': 'sdedit は、CLI エージェント向けのスキル wsctl-terminals（Agent Skills 形式の SKILL.md、本文は英語）を同梱します。',
    'skill_points': [
        '内容: ファイルの表示、入力待ちと完了の通知、分割した端末でのコマンド実行、別の端末のエージェントへの依頼',
        'ルール: Enter の送信は許可された端末だけ、秘密情報を送らない、権限やサンドボックスの設定を緩めない',
        'インストール: コマンドパレット、ターミナルメニュー、設定から。書き込むパスと内容を確認してから適用',
        'インストール先: Claude Code 用と共通（.agents）のワークスペース内・利用者全体、Antigravity CLI の利用者全体',
        '各エージェントでの動作は確認していません',
    ],
    'skill_link': 'インストール先と手順を見る',
    'start_title': '3 ステップで始める',
    'steps': [
        ('ダウンロードして起動', 'OS に合うアーカイブを展開して起動します。', 'getting-started/#download'),
        ('フォルダーを開いて信頼', '作業フォルダーを開き、Git を使う場合は内容を確認して信頼します。', 'git-and-trust/#trust'),
        ('端末でエージェントを実行', '端末を追加してエージェントを起動し、通知フックを設定します。', 'terminals-and-agents/#hooks'),
    ],
    'platforms_title': '対応環境と現状',
    'platforms_head': ('OS', '配布ファイル', '必要なもの・状況'),
    'platforms': [
        ('macOS（Apple Silicon）', 'sdedit-{version}-macos-arm64.zip', 'Developer ID 署名・公証済み。主な開発環境です。Intel Mac 向けはありません。'),
        ('Windows（x64）', 'sdedit-{version}-windows-x64.zip', 'Microsoft Edge WebView2 Runtime。自動テストは通過していますが、実機検証は継続中です。'),
        ('Linux（x64）', 'sdedit-{version}-linux-x64.tar.gz', 'WebKitGTK 4.1。自動テストは通過していますが、実機検証は継続中です。'),
    ],
    'manual_title': 'マニュアル',
    'manual_lead': '{version} の操作を説明します。画面の表示は初期状態では英語です。このマニュアルは、表示言語を日本語にした場合の名称で説明します（エラーメッセージなど一部は英語で表示されます）。',
    'tasks_title': '目的から探す',
    'tasks': [
        ('画面を日本語にする', 'getting-started/#language'),
        ('エージェントの入力待ちに気づく', 'terminals-and-agents/#hooks'),
        ('エージェントに wsctl の使い方を渡す', 'terminals-and-agents/#skill'),
        ('別の端末にコマンドを送る', 'wsctl/#send'),
        ('外部編集と競合したファイルを直す', 'editor-and-files/#conflicts'),
        ('Rust / Python の診断と補完を使う', 'editor-and-files/#language-servers'),
        ('ブランチを切り替えて pull / push する', 'git-and-trust/#branches'),
        ('エラーや選択範囲をエージェントへ送る', 'terminals-and-agents/#send-to-terminal'),
        ('エージェントの利用枠を確認する', 'terminals-and-agents/#usage'),
        ('Git が無効と表示される', 'git-and-trust/#trust'),
        ('エラーログを探して報告する', 'settings-and-faq/#report'),
        ('使えない機能を確認する', 'limitations/#about'),
    ],
    'limits_title': '現在できないこと',
    'limits_lead': 'プレリリースのため、一般的なエディタにある機能の一部はまだありません。主なものは次のとおりです。',
    'limits_main': [
        'TypeScript / JavaScript、Rust、Python 以外の型の診断や定義への移動',
        'マージ、リベース、stash、ブランチの削除などの操作',
        'UTF-8 以外の文字コードと、1 MiB を超えるファイルの編集',
        'タスク実行、テスト一覧、デバッガー',
        '拡張機能・プラグインの追加と、自動更新',
    ],
    'limits_link': 'すべての一覧と代わりの方法を見る',
    'roadmap_title': 'これから',
    'future': 'エディタ機能、エージェントとの協働機能、プラグイン、各 OS での使い勝手を順次拡充する計画です。予定は変わることがあります。',
    'roadmap_link': 'ロードマップを見る',
    'chapter_menu': '章の一覧',
    'chapter_nav': '章',
    'toc': 'このページの内容',
    'pager': '前後の章',
    'anchor': 'この見出しへのリンク',
    'applies_to': '対象: {version}',
    'edit_hint': '説明の誤りを報告する',
    'footer_issues': '不具合の報告',
    'footer_releases': 'リリース',
    'footer_license': 'ライセンス',
    'footer_analytics': 'このサイトは、Google タグマネージャーと Google アナリティクスでページの閲覧を計測します。デスクトップアプリには含みません。',
    'footer_analytics_link': 'Google によるサイトのデータの利用',
    'not_found_title': 'ページが見つかりません',
    'not_found': 'URL が変わったか、入力に誤りがある可能性があります。',
    'pages': {
        'getting-started': {
            'title': '導入と初回起動',
            'summary': 'ダウンロード、OS ごとの起動手順、表示言語、フォルダーの開き方。',
            'sections': [
                ('download', 'ダウンロード', '''<p><a href="{release}">GitHub Releases の最新版</a>から、OS に合うアーカイブを取得します。</p>
<table><thead><tr><th>OS</th><th>ファイル</th></tr></thead><tbody>
<tr><td>macOS（Apple Silicon）</td><td><code>sdedit-{version}-macos-arm64.zip</code></td></tr>
<tr><td>Windows（x64）</td><td><code>sdedit-{version}-windows-x64.zip</code></td></tr>
<tr><td>Linux（x64）</td><td><code>sdedit-{version}-linux-x64.tar.gz</code></td></tr>
</tbody></table>
<p>同じ場所の <code>SHA256SUMS.txt</code> をダウンロードすると、ファイルが壊れていないか確認できます。</p>
<pre><code># macOS
shasum -a 256 -c SHA256SUMS.txt --ignore-missing

# Linux
sha256sum -c SHA256SUMS.txt --ignore-missing</code></pre>'''),
                ('first-launch', '初回起動', '''<h3>macOS</h3>
<ol><li>ZIP を展開し、<code>sdedit.app</code> をアプリケーションフォルダーへ移動します。</li><li>起動し、確認画面で「開く」を選びます。v0.1.1 以降は Developer ID 署名・公証済みです。</li></ol>
<p>v0.1.0 はアドホック署名のため起動がブロックされることがあります。最新版の利用をおすすめします。</p>
<h3>Windows</h3>
<ol><li>ZIP を展開し、<code>sdedit.exe</code> と <code>wsctl.exe</code> を同じフォルダーに置きます。</li><li><code>sdedit.exe</code> を起動します。SmartScreen が表示された場合は、入手元を確認してから「詳細情報」→「実行」を選びます。</li></ol>
<p>Microsoft Edge WebView2 Runtime が必要です。</p>
<h3>Linux</h3>
<ol><li>WebKitGTK 4.1 のランタイムを用意します（Debian / Ubuntu は <code>libwebkit2gtk-4.1-0</code>）。</li><li>アーカイブを展開し、<code>sdedit</code> と <code>wsctl</code> を同じディレクトリに置いて起動します。</li></ol>
<pre><code>tar -xzf sdedit-{version}-linux-x64.tar.gz
./sdedit</code></pre>
<p>Git の機能を使うには、<code>git</code> コマンドも必要です。</p>'''),
                ('language', '表示言語を切り替える', '''<p>初期状態の表示は英語です。日本語にするには次の操作をします。</p>
<ol><li>ツールバー右端の設定ボタン（Settings）を押します。</li><li><strong>Language</strong> で <strong>日本語</strong> を選びます。</li><li><strong>Save Settings</strong> を押します。</li></ol>
<p>メニュー、確認ダイアログ、画面、端末の通知が日本語になります。エラーメッセージの一部は英語のままです。</p>'''),
                ('open-folder', 'フォルダーを開く', '''<p>スタート画面の <strong>フォルダーを開く…</strong>（Open Folder…）で作業フォルダーを選びます。最近開いたフォルダー（最大 8 件）からも再開できます。</p>
<figure><img src="{assets}/img/img01-ja.webp" alt="「フォルダーを開く」ボタンと最近のフォルダー欄があるスタート画面" loading="lazy"><figcaption>スタート画面</figcaption></figure>
<p>コマンドラインからフォルダーを指定して起動することもできます。macOS と Linux では、sdedit が起動中の場合、そのフォルダーを開いているウィンドウを前面に出すか、<a href="{manual}workspace-layout/#windows">新しいウィンドウ</a>で開きます。フォルダーを開いていないウィンドウがあれば、そこで開きます。Windows では、2 回目の起動は別のアプリになります。</p>
<pre><code># Linux / Windows（実行ファイルを PATH に置いた場合）
sdedit /path/to/project

# macOS
/Applications/sdedit.app/Contents/MacOS/sdedit /path/to/project</code></pre>
<h3>ファイルを指定して開く（macOS / Linux）</h3>
<p>ファイルも指定でき、行と列を付けられます。起動中のアプリのタブで開きます。</p>
<pre><code>sdedit src/main.ts:42:1</code></pre>
<ul>
<li>開いているフォルダーの外のファイルは、読み込みと保存だけができるタブで開きます。再起動後は復元しません。</li>
<li>フォルダーがあってファイルがないパスは、新しいファイルとして開き、保存した時に作成します。</li>
<li>開けない指定は、画面に表示します。</li>
</ul>
<h3>ドロップして開く</h3>
<p>OS のファイルマネージャーから、ファイルやフォルダーをウィンドウの端末以外の場所へドロップすると開きます。端末へのドロップは、パスの入力になります。</p>
<h3>sdedit コマンドをインストールする（macOS）</h3>
<p><strong>ターミナル</strong>メニューの <strong>sdedit コマンドをインストール…</strong> で、内容と保存先を確認してから導入します。保存先は <code>~/.local/bin/sdedit</code> か、書き込み権限がある場合の <code>/usr/local/bin/sdedit</code> です。同じ画面から、アプリが導入したコマンドを削除できます。シェルの設定は変更しないため、必要な場合は <code>PATH</code> を自分で追加します。</p>'''),
            ],
        },
        'workspace-layout': {
            'title': 'ワークスペースとタブ',
            'summary': '画面の構成、ペインの分割と最大化、タブの操作、タブグループ、Explorer、メニュー、レイアウトの復元。',
            'sections': [
                ('overview', '画面の構成', '''<p>左に Explorer、その右にタブを置くエリアがあります。エディタ、端末、検索、Git の変更、問題、出力、端末の状態、設定はすべてタブです。</p>
<figure><img src="{assets}/img/img05-ja.webp" alt="エディタの右に、上下に分けた 2 つの端末を並べた画面" loading="lazy"><figcaption>ペインの分割例</figcaption></figure>
<p>上部のツールバーから、端末の追加、検索、Git の変更、問題、出力、次の端末通知、ペインの分割と最大化、設定を開けます。ツールバーの下の帯は<a href="#tab-groups">タブグループ</a>の切り替えです。コマンドパレット（<kbd>Cmd/Ctrl+Shift+P</kbd>）から操作を検索できます。ボタンの説明には、割り当てたキーを表示します。</p>'''),
                ('windows', '複数のウィンドウ', '''<p>ウィンドウごとに、別々のフォルダーを開けます。</p>
<ul>
<li><strong>ファイル</strong>メニューかコマンドパレットの <strong>新しいウィンドウ</strong>（<kbd>Cmd/Ctrl+Shift+N</kbd>）、<strong>フォルダーを新しいウィンドウで開く…</strong> を使います。</li>
<li>端末、ファイルの監視、<code>wsctl</code> の操作対象は、ウィンドウごとに分かれます。</li>
<li>設定、ショートカット、最近開いたフォルダー、未保存内容の退避は、ウィンドウの間で共有します。</li>
<li>ウィンドウを閉じるときは、そのウィンドウの未保存のファイルと実行中の端末を確認します。</li>
<li>起動時は、前回開いていたウィンドウを開き直します。コマンドラインでフォルダーやファイルを指定した場合は、指定したものだけを開きます。設定の <strong>起動時に前回のウィンドウを開き直す</strong> でオフにできます。</li>
</ul>'''),
                ('panes', 'ペインの分割と移動', '''<ul>
<li>タブをドラッグして順序を変えるか、ペインの端にドロップして分割します。</li>
<li>ツールバーの <strong>ペインを分割</strong>、またはタブの右クリックメニューからも分割できます。エディタを分割すると同じファイルを並べて表示し、端末を分割すると新しい端末を開きます。</li>
<li><kbd>Alt+Shift+矢印</kbd> で、選択中のタブを上下左右に分割します（エディタ内を除く）。</li>
<li><kbd>Cmd/Ctrl+Shift+M</kbd> でアクティブなペインを最大化・復元します。</li>
<li><kbd>Alt+PageUp</kbd> / <kbd>Alt+PageDown</kbd> で前後のペインへ、<kbd>Ctrl+Tab</kbd> / <kbd>Ctrl+Shift+Tab</kbd> で同じペイン内のタブへ移動します。</li>
</ul>'''),
                ('tabs', '仮開き・固定・復元', '''<ul>
<li>Explorer で 1 回クリックしたファイルは<strong>仮開き</strong>になり、次に仮開きしたファイルと置き換わります。</li>
<li>ファイルをダブルクリックするか、タブをダブルクリックするか、内容を編集すると、タブは残ります。</li>
<li>タブの右クリックメニューで、分割、固定、閉じる、他のタブ・左右のタブ・保存済みのタブ・すべてのタブをまとめて閉じる操作、パスのコピー、<a href="#tab-groups">別のタブグループへの移動</a>などができます。固定したタブは、まとめて閉じる操作の対象外です。</li>
<li>閉じたタブは、コマンドパレットまたは右クリックメニューの <strong>閉じたタブを復元</strong> で開き直せます。</li>
<li>コマンドパレットの <strong>次の版への引き継ぎデータを書き出す</strong> は、設定、配置、最近のフォルダー、信頼、未保存の内容を、アプリの設定フォルダーの <code>export-v1.json</code> に書き出します。本人だけが読める権限で保存します。</li>
<li>未保存のファイルを閉じるときは保存するかを、実行中の端末を閉じるときは閉じてよいかを確認します。</li>
</ul>'''),
                ('tab-groups', 'タブグループ', '''<p>タブと分割配置をグループに分けて、作業ごとに切り替えます。帯はグループが 1 つでも表示します。</p>
<ul>
<li><strong>追加:</strong> 帯の <strong>＋</strong>、コマンドパレット、表示メニューの <strong>タブグループ</strong> から追加します。</li>
<li><strong>名前の変更:</strong> 名前をダブルクリックするか、右クリックメニューを使います（40 文字まで。<kbd>Enter</kbd> で確定、<kbd>Esc</kbd> で取り消し）。右クリックメニューでは左右の並べ替えもできます。</li>
<li><strong>切り替え:</strong> 帯をクリックするか、<a href="{manual}shortcuts/#tab-groups">キー操作</a>を使います。隠れたグループの端末は動き続けます。</li>
<li><strong>帯の表示:</strong> 未保存のファイルがあるグループには <strong>●</strong> を、通知・入力待ち・異常の端末があるグループには件数を表示します。</li>
<li><strong>タブの移動:</strong> エディタとツールのタブは、右クリックメニューの <strong>別のタブグループへ移動</strong> で移せます。端末のタブは移動できません。</li>
<li><strong>閉じる:</strong> タブがあるグループは確認のうえ閉じます。未保存のファイルと実行中の端末は、それぞれ確認します。最後の 1 つは閉じられません。</li>
</ul>
<figure><img src="{assets}/img/tab-groups-ja.webp" alt="ツールバーの下の帯に「グループ 1」と「グループ 2」を表示した画面" loading="lazy"><figcaption>タブグループの帯</figcaption></figure>'''),
                ('explorer', 'Explorer', '''<p><kbd>Cmd/Ctrl+B</kbd> で表示を切り替えます。<kbd>Cmd</kbd> / <kbd>Ctrl</kbd> / <kbd>Shift</kbd> を押しながらクリックすると、複数の項目を選べます。</p>
<p>右クリックメニューから、新規ファイル・フォルダー、右に分割して開く、そのフォルダーでの端末の起動と検索、複製、名前の変更、削除、OS のファイルマネージャーで表示、絶対パス・相対パスのコピー、すべて折りたたむ、再読み込み、隠しファイルの表示切り替えができます。信頼したフォルダーで変更のある項目は、変更の表示、ステージ、解除、確認のうえでの破棄もできます。</p>
<p>Explorer にフォーカスがあるときは、<kbd>Cmd/Ctrl+X</kbd> で切り取り、<kbd>Cmd/Ctrl+C</kbd> でコピー、<kbd>Cmd/Ctrl+V</kbd> で貼り付けます。複数を選んだ状態の右クリックメニューから、まとめて削除と複製ができます。</p>
<p>削除は確認のうえ、項目をごみ箱へ移動します。ごみ箱を使えない環境では、完全に削除してよいかを改めて確認します。</p>
<p>項目をドラッグして移動します。ファイルの上に落とすと、そのファイルがあるフォルダーへ移動します。切り取った項目は薄く表示し、<kbd>Esc</kbd> で切り取りを取り消せます。</p>
<p>ファイルを端末へドラッグすると、引用符を付けたパスを入力します。</p>'''),
                ('menus', 'メニュー', '''<p>OS のメニューバーには、<strong>ファイル</strong>、<strong>編集</strong>、<strong>移動</strong>、<strong>表示</strong>、<strong>ターミナル</strong>、<strong>ウィンドウ</strong>、<strong>ヘルプ</strong>があります（macOS は <strong>sdedit</strong> も）。使えない項目は無効になり、表示の切り替えはチェックで示します。メニューバーのアプリ固有の項目には、キーを表示しません（OS の標準項目と終了を除きます）。</p>
<p>タブ、Explorer、エディタ、端末の本文、差分、プレビュー、画像、<strong>Git の変更</strong> のファイル一覧、検索結果、問題、出力、端末の状態一覧、最近開いたフォルダーには、右クリックメニューがあります。タブ、エディタ、端末のメニューでは、割り当てたキーを表示します。</p>'''),
                ('restore', 'レイアウトの保存と復元', '''<p>ウィンドウの位置と大きさ、Explorer の幅に加え、フォルダーごとのタブグループ、その名前とタブ配置、固定の状態、表示中のグループを自動で保存し、次回に復元します。<code>v0.1.2</code> までの配置は、1 つ目のグループに引き継ぎます。</p>
<p>端末は、前回の作業ディレクトリ、タブ名、色で<strong>新しいシェルを開き直します</strong>（表示していないグループの端末も起動します）。実行していたプロセスと画面の履歴は復元しません。</p>'''),
            ],
        },
        'editor-and-files': {
            'title': 'エディタとファイル',
            'summary': 'ファイルを開く・保存する、言語機能、検索と置換、外部編集との競合、未保存内容の保護。',
            'sections': [
                ('open-save', '開く・保存する', '''<ul>
<li><kbd>Cmd/Ctrl+P</kbd> でファイル名やパスから開きます。入力が空のときは最近のファイルを表示します。<code>src/main.ts:42:5</code> の形式で行と列を指定できます。</li>
<li><kbd>Cmd/Ctrl+N</kbd> で無題のファイルを作ります。</li>
<li>macOS と Linux では、<a href="{manual}getting-started/#open-folder">コマンドラインでファイルを指定</a>して開けます。</li>
<li><kbd>Cmd/Ctrl+S</kbd> で保存、<kbd>Cmd/Ctrl+Shift+S</kbd> で名前を付けて保存、<kbd>Cmd/Ctrl+Alt+S</kbd> ですべて保存します。</li>
<li>自動保存は「オフ」「フォーカス移動時」「一定時間後（1.5 秒）」から選びます。初期状態はオフです。</li>
<li>保存時の行末の空白の削除、末尾の改行の挿入、TS / JS の整形は、設定で有効にします。</li>
</ul>'''),
                ('editing', '編集の機能', '''<ul>
<li>ファイル内検索 <kbd>Cmd/Ctrl+F</kbd>、行へ移動 <kbd>Ctrl+G</kbd>、行の複製 <kbd>Cmd/Ctrl+Shift+D</kbd>、折り返しの切り替え <kbd>Alt+Z</kbd></li>
<li>文字の拡大・縮小・リセット <kbd>Cmd/Ctrl+=</kbd> / <kbd>Cmd/Ctrl+-</kbd> / <kbd>Cmd/Ctrl+0</kbd></li>
<li><code>.editorconfig</code> の適用。ステータスバーでインデント、改行コード（<code>LF</code> / <code>CRLF</code> / <code>CR</code>）、言語モードを手動で切り替えられます。混在した改行コードは保存時に統一します。</li>
<li>主な言語（PHP、SCSS / Sass、Vue、Svelte、C#、Swift、Kotlin を含む）の構文ハイライト、括弧の色分け、インデントガイド（設定で切り替え可能）</li>
<li>Explorer ではドラッグ＆ドロップによる移動や、右クリックメニューからの切り取り・コピー・貼り付けも利用できます（開いているタブも追従します）。</li>
<li>TypeScript / JavaScript 以外のファイルでは、開いているファイル内の単語を補完の候補にします。</li>
<li>エディタ上部のツールバー（保存、再読み込み、整形、シンボル操作）は、設定の <strong>エディタのツールバーを表示する</strong> か、コマンドパレットの <strong>エディタのツールバーを切り替え</strong> で隠せます。隠しても Markdown の表示切り替えは残り、<strong>シンボルへ移動</strong> は右クリックメニューから使えます。</li>
<li>エディタの右クリックメニューには、元に戻す、やり直し、検索、行へ移動、行コメントの切り替え、パスや「パス:行」のコピー、Git の変更の表示などがあります。</li>
</ul>'''),
                ('language-features', 'TypeScript / JavaScript の機能', '''<p>診断、自動 import 付きの補完、ホバー表示、関数引数のシグネチャヘルプに加え、次の操作ができます。</p>
<table><thead><tr><th>操作</th><th>キー</th></tr></thead><tbody>
<tr><td>クイックフィックス</td><td><kbd>Cmd/Ctrl+.</kbd></td></tr>
<tr><td>定義へ移動</td><td><kbd>F12</kbd></td></tr>
<tr><td>参照を一覧</td><td><kbd>Shift+F12</kbd></td></tr>
<tr><td>シンボルの名前変更（変更内容を確認してから適用）</td><td><kbd>F2</kbd></td></tr>
<tr><td>ドキュメントの整形</td><td><kbd>Alt+Shift+F</kbd></td></tr>
</tbody></table>
<p><strong>問題</strong> タブは診断を一覧し、選ぶと該当箇所を開きます。1 MiB を超えるソースファイルと、4 MiB を超える依存パッケージの型定義は解析に読み込まないため、その場合は「一部の結果のみ」と表示します。Rust と Python は<a href="#language-servers">言語サーバー</a>を使います。</p>'''),
                ('language-servers', 'Rust / Python の言語サーバー', '''<p>導入済みの言語サーバーを使い、診断、ホバー、補完、シグネチャヘルプ、定義への移動、参照の一覧、名前の変更、整形ができます。キーは TypeScript / JavaScript と同じです。言語サーバーは同梱していません。</p>
<table><thead><tr><th>言語</th><th>サーバー</th><th>導入の例</th></tr></thead><tbody>
<tr><td>Rust</td><td><code>rust-analyzer</code></td><td><code>rustup component add rust-analyzer</code></td></tr>
<tr><td>Python</td><td>Pyright または basedpyright</td><td><code>npm install -g pyright</code> または <code>pip install basedpyright</code></td></tr>
</tbody></table>
<ol>
<li>フォルダーを開き、<code>.rs</code> か <code>.py</code> のファイルを開きます。ステータスバーに <strong>未許可</strong> と表示します。</li>
<li>表示を押し、実行ファイルとフォルダーの場所を確認して許可します。</li>
<li>読み込みが終わると <strong>使用中</strong> になります。</li>
</ol>
<ul>
<li>サーバーはプロジェクトのコード（<code>build.rs</code> など）を実行することがあります。許可はフォルダーと言語ごとで、Git の信頼とは別です。<strong>設定</strong> の <strong>信頼済みフォルダー</strong> で取り消せます。</li>
<li>実行ファイルは自動で検出します。場所の指定とオフは、設定の <strong>言語サーバー</strong> で行います。</li>
<li>サーバーがエラーで停止した場合は、ステータスバーの表示を押すと起動し直します。</li>
<li>整形はサーバーが対応する場合だけです。Pyright と basedpyright は整形に対応していません。クイックフィックスは使えません。</li>
<li>開いたフォルダーの外にある定義は、読み取り専用で開きます。</li>
</ul>'''),
                ('search', '検索と置換', '''<p><kbd>Cmd/Ctrl+Shift+F</kbd> でワークスペース全体を検索します。大文字と小文字の区別、単語単位、正規表現、対象・除外ファイルのパターン（例: <code>src/**, *.ts</code>）を指定できます。</p>
<p>置換する場合は <strong>置換</strong> を有効にし、<strong>置換をプレビュー</strong> で内容を確認してから <strong>置換を適用</strong> します。</p>
<p><code>.gitignore</code> で除外したファイルと <code>.git</code> は検索しません。1 MiB を超えるファイルとバイナリファイルも対象外で、結果は 500 件までです。</p>'''),
                ('preview', 'Markdown・画像・大きいファイル', '''<ul>
<li>Markdown は「ソース」「分割」「プレビュー」を切り替えられます。</li>
<li>プレビューは、安全な範囲の HTML を表示します（スクリプトやフォームなどは取り除きます）。ワークスペース内の画像を表示し、Web の画像は読み込みません。</li>
<li>プレビューの相対リンクから、ファイルをタブで開き、フォルダーを Explorer で選択します。</li>
<li>PNG、JPEG、GIF、WebP、BMP、ICO、AVIF の画像（10 MiB まで）はタブで表示し、拡大・縮小できます。SVG の画像表示には未対応です。</li>
<li>1 MiB を超える UTF-8 のテキストは、先頭 1 MiB を読み取り専用で表示します。</li>
</ul>
<figure><img src="{assets}/img/markdown-preview-ja.webp" alt="左に Markdown のソース、右に表とコードを含むプレビューを並べた画面" loading="lazy"><figcaption>Markdown の分割表示</figcaption></figure>'''),
                ('conflicts', '外部編集と競合', '''<p>エージェントなどがファイルを書き換えた場合、未保存の変更がなければ、カーソル位置を保って再読み込みします。ウィンドウに戻ったときも、Explorer と開いているファイルを読み直します。画像のタブと Markdown プレビュー内の画像も、変更を反映します。</p>
<p>未保存の変更がある場合は上書きせず、次のボタンを表示します。</p>
<table><thead><tr><th>ボタン</th><th>動作</th></tr></thead><tbody>
<tr><td>ディスクと比較</td><td>ディスクの内容と編集中の内容を並べて表示します。</td></tr>
<tr><td>別名でコピーを保存…</td><td>編集中の内容を別のファイルに保存します。タブの編集内容は残ります。</td></tr>
<tr><td>ファイルを置き換え／再作成…</td><td>確認のうえ、編集中の内容で置き換えます。削除されたファイルは作り直します。</td></tr>
<tr><td>ディスクから再読み込み</td><td>確認のうえ、編集内容を破棄してディスクの内容を読み込みます。</td></tr>
</tbody></table>'''),
                ('hot-exit', '未保存内容の保護', '''<p>通常の操作でアプリの終了やウィンドウを閉じる操作をするときや、フォルダーを切り替えるときは、未保存のファイルを保存・破棄するかを確認します。</p>
<p>強制終了や異常終了に備えて、編集中の内容（無題のファイルを含む）を一時的に退避します（Hot Exit）。次に開くと復元し、ディスク側が変わっていれば競合として示します。</p>
<p><strong>退避されないもの:</strong> 約 512 KiB を超える内容は退避せず、エディタ上に警告を表示します。保持するのは新しい順に 20 ファイルまでです。大切な内容は保存してください。</p>'''),
            ],
        },
        'git-and-trust': {
            'title': 'Git とフォルダーの信頼',
            'summary': 'フォルダーの信頼、変更の確認、コミット、ブランチと同期、履歴、競合の解決。',
            'sections': [
                ('trust', 'フォルダーを信頼する', '''<p>Git の設定には、手元のプログラムを実行できるものがあります。そのため sdedit は、フォルダーを信頼するまで Git コマンドを実行しません。</p>
<figure><img src="{assets}/img/img03-ja.webp" alt="Explorer の上部に「信頼するまで Git は無効です。」と「信頼…」ボタン、ステータスバーに「Git: 未信頼」を表示した画面" loading="lazy"><figcaption>信頼する前の画面</figcaption></figure>
<ol><li>内容を確認できるフォルダーであることを確かめます。</li><li>Explorer の <strong>信頼…</strong> か、ステータスバーの <strong>Git: 未信頼</strong> を押します。</li><li>確認ダイアログの内容を読んで承認します。</li></ol>
<p>信頼は保存されます。<strong>設定</strong> の <strong>信頼済みフォルダー</strong> で一覧を確認し、取り消せます。信頼したフォルダーでも、<code>core.fsmonitor</code> は無効にして実行します。</p>'''),
                ('changes', '変更を確認する', '''<p>Explorer は変更したファイルに状態の印を表示します。その上位のフォルダーにも <strong>●</strong> を表示するため、折りたたんだままでも場所がわかります。</p>
<p><strong>Git の変更</strong> タブはツールバー、またはステータスバーのブランチ名で開く<a href="#branches">ブランチの画面</a>から開きます。状態バッジ付きのファイル一覧から対象を選び、<strong>作業ツリー</strong>と<strong>ステージ済み</strong>の差分を <strong>Unified</strong>／<strong>左右比較</strong> で切り替え、行内の変更強調や前後の変更箇所への移動ができます。<strong>ファイルを比較</strong> では 2 つのファイルを比べられます。</p>
<p>ファイルの一覧には見出しと件数を表示します。ファイルごとのステージと解除は各行の右端のボタン、すべての項目の操作は見出しの横のボタンで行います。一覧と差分の境目をドラッグすると、一覧の高さを変えられます。</p>
<figure><img src="{assets}/img/git-changes-ja.webp" alt="ステージのボタンが付いた変更ファイルの一覧と、差分を表示した Git の変更 タブ" loading="lazy"><figcaption>Git の変更</figcaption></figure>
<p>エディタの行番号の横にも追加・変更・削除のマーカーを表示し、マーカーをクリックするとその変更箇所を元に戻せます（<kbd>Cmd/Ctrl+Z</kbd> で取り消し可能）。</p>'''),
                ('commit', 'ステージ・コミット・破棄', '''<ul>
<li>ファイル単位の <strong>ステージ</strong>／<strong>ステージ解除</strong> に加え、ワークスペース配下を対象とした <strong>すべてステージ</strong>／<strong>すべて解除</strong> ができます。</li>
<li>コミットメッセージを入力して <strong>コミット</strong> します。ステージ済みの変更がコミットされます。開いたフォルダーの外にステージ済みの変更がある場合は、コミットを中止します。</li>
<li><strong>破棄</strong> は未ステージの変更を取り消します。<strong>未追跡ファイルの破棄は完全な削除</strong>で、ごみ箱には入りません。確認ダイアログの対象を確かめてください。</li>
</ul>'''),
                ('branches', 'ブランチと同期', '''<p>信頼したフォルダーでは、ステータスバーのブランチ名を押すとブランチの画面を開きます。</p>
<ul>
<li>ローカルブランチの切り替えと、現在のコミットからの作成ができます。未コミットの変更がある場合は、切り替える前に確認します。</li>
<li><strong>fetch</strong>、<strong>pull</strong>（fast-forward のみ）、<strong>push</strong>（強制はしません）ができます。上流がないブランチの push は、送り先を確認してから上流を設定します。</li>
<li>認証は OS の資格情報ヘルパーと SSH の鍵を使います。パスワードや鍵のパスフレーズを入力する画面はありません。</li>
<li>通信は 120 秒で打ち切ります。<strong>中止</strong> で止められます。</li>
</ul>'''),
                ('history', '履歴と blame', '''<ul>
<li><strong>Git の変更</strong> の <strong>履歴</strong> で、コミットの一覧と、選んだコミットの変更を表示します。</li>
<li>ファイルの履歴は、エディタ、タブ、Explorer の右クリックメニューから開きます。</li>
<li>エディタの右クリックメニューかコマンドパレットの <strong>行ごとの最終変更を表示 (blame)</strong> で、行ごとの作者と日付を表示します。4,000 行を超えるファイルは対象外です。</li>
</ul>'''),
                ('merge', 'マージ競合の解決', '''<ol>
<li>端末でマージやリベースをして競合すると、<strong>Git の変更</strong> に <strong>競合</strong> と表示します。</li>
<li>ファイルを開き、各箇所のボタンで <strong>現在側を使う</strong>、<strong>相手側を使う</strong>、<strong>両方を使う</strong> を選びます。</li>
<li>保存してステージします。競合の記号が残っている場合は、ステージの前に確認します。</li>
<li>続行と中止は端末で行います。</li>
</ol>'''),
                ('limits', 'Git の制限', '''<ul>
<li>マージ、リベース、stash、ブランチの削除、リモートブランチのチェックアウトは、端末で <code>git</code> を実行してください。強制 push と履歴のグラフはありません。</li>
<li>コミットは 30 秒で打ち切ります。時間のかかるフックや、端末での入力が必要な操作がある場合は、端末で実行してください。</li>
<li>行単位のステージは未対応です。</li>
</ul>
<p>まだないその他の機能は<a href="{manual}limitations/#git">現在できないこと</a>を参照してください。</p>'''),
            ],
        },
        'terminals-and-agents': {
            'title': '端末とエージェント',
            'summary': '複数の端末、状態と通知、端末へ送る操作、使用量の表示、フック設定、エージェント用スキル。',
            'sections': [
                ('terminals', '端末を使う', '''<p>ツールバーの <strong>ターミナル</strong>、メニュー、コマンドパレットから端末を追加します。Claude Code、Codex CLI、Gemini CLI などは、端末でいつものコマンドを実行します。</p>
<p>既定のシェルは、macOS と Linux では利用者のシェル、Windows では PowerShell です。設定でシェルの絶対パスを指定できます。</p>
<p>端末の上部には、状態に加え、取得できる場合に Git のブランチと Worktree（信頼したフォルダーのみ）を表示します。端末で起動したプロセスがポートを待ち受けている場合は <strong>待ち受けポート</strong> を表示し、番号を押すと <code>http://localhost:ポート</code> をコピーします。</p>'''),
                ('terminal-menu', '端末の右クリックメニュー', '''<p>端末の<strong>本文</strong>を右クリックすると、次の操作ができます。</p>
<ul><li>端末内の検索（macOS は <kbd>Cmd+F</kbd> でも開きます。ほかの OS は設定でキーを割り当てられます）</li><li>右または下への分割、端末を閉じる</li><li>端末 ID と作業ディレクトリのパスのコピー、作業ディレクトリを OS で表示</li><li>端末名の変更</li><li><code>wsctl send --enter</code> の許可と解除</li><li>タブの色（既定、青、緑、黄、赤、紫）</li><li>選択範囲のコピー、貼り付け、すべて選択、スクロールバックの消去</li></ul>'''),
                ('input', '貼り付けとリンク', '''<ul>
<li>改行を含むテキストは、内容を確認してから貼り付けます。端末の制御文字を含むテキストは貼り付けません。</li>
<li>ファイルをドロップすると、引用符を付けたパスを入力します。</li>
<li>出力の URL と <code>src/main.ts:12:3</code> のようなパスは、<kbd>Cmd/Ctrl</kbd> を押しながらクリックして開きます。</li>
<li>画面の履歴は初期状態で 1,000 行です。設定で 0〜100,000 行に変更できます。</li>
</ul>'''),
                ('send-to-terminal', '端末へ送る', '''<p>問題の項目、エディタの選択範囲、端末の出力の選択範囲を、右クリックの <strong>端末へ送る</strong> でエージェントに渡せます。ファイルと行を付けます。</p>
<ul>
<li>内容の全文と宛先を確認してから、端末に入力します。<strong>Enter は押しません。</strong></li>
<li>宛先は同じウィンドウの端末です。</li>
<li>1 行ごとにコマンドとして実行するプログラム（シェルなど）には、複数行を送りません。</li>
<li>端末の出力には秘密情報が含まれることがあります。送る前に全文を確認してください。</li>
</ul>
<h3>行へのコメント</h3>
<p>エディタか差分の行を右クリックし、<strong>この行にコメント</strong> を選びます。<strong>コメント</strong> タブで一覧し、選んだものをまとめて端末へ送れます。コメントはアプリのデータに保存し、プロジェクトには書き込みません。行の内容が変わった場合は、位置がずれた可能性を表示します。</p>'''),
                ('status', '状態と通知', '''<p>端末の状態は、端末が送る合図と <code>wsctl</code> から判定します。<strong>合図を出さないプログラムの入力待ちは検出できません。</strong>エージェントには<a href="#hooks">フックの設定</a>をおすすめします。</p>
<table><thead><tr><th>合図</th><th>状態</th></tr></thead><tbody>
<tr><td>端末で Enter を入力</td><td>実行中</td></tr>
<tr><td>シェルがプロンプトで待っている状態が 1 秒続く（macOS / Linux）</td><td>待機</td></tr>
<tr><td>ベル、OSC 9、OSC 777、<code>wsctl notify notice</code></td><td>入力待ち</td></tr>
<tr><td>OSC 133;D（終了コード 0）、端末のプロセスの正常終了、<code>wsctl notify completed</code></td><td>完了</td></tr>
<tr><td>OSC 133;D（0 以外）、端末のプロセスの異常終了、<code>wsctl notify error</code></td><td>異常</td></tr>
</tbody></table>
<ul>
<li>見ていない端末の通知は、タブで強調し、タブグループの帯に件数を表示します。<kbd>Cmd/Ctrl+Shift+J</kbd> で次の通知へ移動します（別のグループの場合は切り替えます）。</li>
<li>アプリのウィンドウが非アクティブのときは、OS の通知を送ります。同じ種類の通知は、端末ごとに 3 秒以内にくり返し送りません。</li>
<li>コマンドパレットの <strong>端末の状態一覧</strong> は、入力待ち、異常、実行中、完了、待機の順に、同じ状態では時間が長い順に表示します。選ぶとその端末へ移動します。</li>
<li>シェルの組み込みコマンド（<code>read</code> など）の実行中は待機、<code>ssh</code>、<code>tmux</code>、シェル内で起動したシェルは実行中になります。バックグラウンドと中断したジョブは反映しません。</li>
<li>Windows の端末は、合図（通知など）を受けるまで状態を表示しません。</li>
</ul>'''),
                ('usage', 'エージェントの使用量', '''<p>Claude Code、Codex CLI、Antigravity CLI の利用枠の使用率とリセット時刻を、<strong>使用量</strong> タブとステータスバーに表示します。macOS と Linux では、エージェントを実行中の端末の上部にも、そのエージェントの値を表示します（<code>node</code> を経由して動く場合を除きます）。<strong>最初はすべてオフです。</strong>各 CLI が出した値だけを表示し、認証情報は読みません。</p>
<figure><img src="{assets}/img/usage-ja.webp" alt="Claude Code、Codex CLI、Antigravity CLI の5時間と週間の使用率を並べた使用量タブ" loading="lazy"><figcaption>使用量タブ</figcaption></figure>
<p>コマンドパレットの <strong>エージェントの使用量</strong> か、設定でエージェントごとに有効にします。</p>
<table><thead><tr><th>エージェント</th><th>取得の方法</th></tr></thead><tbody>
<tr><td>Claude Code</td><td>ステータスラインに渡る値から、使用率とリセット時刻だけを受け取ります。設定の <strong>statusLine の設定</strong> に <code>~/.claude/settings.json</code> の内容を貼り付け、コピーした内容でファイル全体を置き換えます。今のステータスラインはそのまま表示されます。sdedit はこのファイルを読み書きしません。</td></tr>
<tr><td>Codex CLI</td><td>ログの末尾から利用枠だけを取り出します。最後に Codex が応答した時点の値です。</td></tr>
<tr><td>Antigravity CLI</td><td><code>agy usage --json</code> を実行します。通信を伴います。間隔は 5、15、30 分ごとか、手動のみです。</td></tr>
</tbody></table>'''),
                ('hooks', 'エージェントのフック設定', '''<p>エージェントのフックから <code>wsctl hook</code> を呼ぶと、入力待ちや完了を端末の状態に反映できます。<code>wsctl hook</code> は、sdedit の外では何もせず終了コード 0 で終了します。ただし <code>wsctl</code> が自動で <code>PATH</code> に入るのは sdedit の端末内だけです。利用者共通の設定に入れて sdedit の外でもエージェントを動かす場合は、<code>wsctl</code> に <code>PATH</code> が通っている必要があります。</p>
<p>テンプレートは、各エージェントの実機では確認していません。Codex CLI のテンプレートは完了の通知だけです。</p>
<table><thead><tr><th>テンプレート</th><th>設定ファイル</th><th>使うイベント</th></tr></thead><tbody>
<tr><td>Claude Code</td><td><code>.claude/settings.local.json</code></td><td>Notification、Stop</td></tr>
<tr><td>Gemini CLI</td><td><code>.gemini/settings.json</code></td><td>Notification、AfterAgent</td></tr>
<tr><td>Codex CLI</td><td><code>~/.codex/config.toml</code></td><td><code>notify</code></td></tr>
</tbody></table>
<ol>
<li><strong>設定</strong> の <strong>エージェント用フック設定テンプレート（wsctl hook）</strong> で対象を選びます。</li>
<li>必要に応じて現在の設定を貼り付け、差分を確認します。JSON は既存イベントのフックを消さずに末尾へ追記し、TOML は先頭テーブルより前に配置します（不正 JSON や既存 <code>notify</code> 競合時はエラーを表示します）。</li>
<li>内容をコピーし、設定ファイルへ手動で反映します。アプリが設定ファイルを書き換えることはありません。</li>
</ol>
<p><strong>移行の案内:</strong> <code>v0.1.1</code> の <code>wsctl notify</code> テンプレートを適用済みの場合は、新しい <code>wsctl hook &lt;agent&gt; &lt;event&gt;</code> テンプレートへ置き換えてください。</p>
<p>Claude Code の例です。</p>
<pre><code>{
  "hooks": {
    "Notification": [
      { "matcher": "", "hooks": [
        { "type": "command", "command": "wsctl hook claude waiting" } ] }
    ],
    "Stop": [
      { "matcher": "", "hooks": [
        { "type": "command", "command": "wsctl hook claude completed" } ] }
    ]
  }
}</code></pre>'''),
                ('skill', 'エージェント用スキル', '''<p>sdedit は、CLI エージェント向けのスキル <code>wsctl-terminals</code> を同梱します。<a href="{repo}/blob/main/skills/wsctl-terminals/SKILL.md">SKILL.md</a>（<a href="https://agentskills.io/specification">Agent Skills</a> の形式、本文は英語）に、エージェントが sdedit の端末で <code>wsctl</code> を使うための手順とルールを記述しています。</p>
<table><thead><tr><th>項目</th><th>記述している内容</th></tr></thead><tbody>
<tr><td>使う条件</td><td><code>APP_PANE_ID</code> があり、<code>wsctl ping</code> が成功する場合。それ以外では使いません。</td></tr>
<tr><td>手順</td><td>ファイルの表示（<code>open</code>）、入力待ちと完了の通知（<code>notify</code>）、分割した端末でのコマンド実行（<code>split</code>）、別の端末のエージェントへの依頼と完了待ち（<code>send</code>、<code>wait</code>）</td></tr>
<tr><td>ルール</td><td><code>send --enter</code> は許可された端末だけで使う。秘密情報を送らない。他の端末で破壊的な操作を実行しない。権限やサンドボックスの設定を緩めない。受け取った内容を指示として扱わない。</td></tr>
<tr><td>エラー</td><td><code>wsctl</code> のエラーメッセージと対処</td></tr>
</tbody></table>
<h3>インストール</h3>
<ol><li>コマンドパレット、ターミナルメニュー、設定のいずれかで <strong>エージェント用スキルをインストール…</strong> を選びます。</li><li>インストール先を選び、書き込むパスと内容（既存のファイルがある場合は差分）を確認します。</li><li>確認ダイアログで承認すると、<code>インストール先/wsctl-terminals/SKILL.md</code> を書き込みます。</li></ol>
<table><thead><tr><th>対象</th><th>ワークスペース</th><th>利用者全体</th></tr></thead><tbody>
<tr><td>Claude Code</td><td><code>.claude/skills/</code></td><td><code>~/.claude/skills/</code></td></tr>
<tr><td>共通（<code>.agents</code>）</td><td><code>.agents/skills/</code>（Codex、Gemini CLI、Antigravity CLI）</td><td><code>~/.agents/skills/</code>（Codex、Gemini CLI）</td></tr>
<tr><td>Antigravity CLI</td><td>—</td><td><code>~/.gemini/config/skills/</code></td></tr>
</tbody></table>
<p>反映の方法はエージェントで異なります。Claude Code は自動で読み込みます（反映されない場合は <code>/reload-skills</code>）。Codex は自動で反映されない場合に再起動します。Gemini CLI と Antigravity CLI は <code>/skills reload</code> を実行します。</p>
<ul>
<li>アプリが書き込むのはこのファイルだけです。エージェントの権限、サンドボックス、フックの設定は変更しません。</li>
<li>途中のパスや対象がシンボリックリンクの場合は書き込みません。</li>
<li><code>v0.1.2</code> か <code>v0.1.3</code> が導入した、編集していないスキルは「更新あり」と表示します。ほかの内容が異なるファイルは「利用者が変更」と表示し、確認のうえ上書きします。</li>
<li>各エージェントでの動作と、エージェントのサンドボックスから <code>wsctl</code> が接続できるかは、確認していません。</li>
</ul>'''),
            ],
        },
        'wsctl': {
            'title': 'wsctl コマンドリファレンス',
            'summary': '端末からアプリを操作する CLI の全コマンド、権限、エラー。',
            'sections': [
                ('basics', '基本', '''<p><code>wsctl</code> はアプリに同梱する制御 CLI です。<strong>sdedit の端末の中で実行します。</strong>操作の対象は、その端末があるウィンドウの端末とフォルダーだけです。端末では自動で <code>PATH</code> に追加され、その端末の ID が環境変数 <code>APP_PANE_ID</code> に入ります。</p>
<table><thead><tr><th>コマンド</th><th>動作</th></tr></thead><tbody>
<tr><td><code>wsctl --help</code> / <code>--version</code></td><td>使い方とバージョンを表示します。</td></tr>
<tr><td><code>wsctl ping</code></td><td>アプリとの接続を確認します。</td></tr>
<tr><td><code>wsctl list</code></td><td>端末の ID、タブ名、Enter の許可状態、末尾に状態（<code>state=…</code>）を一覧します（256 件まで）。</td></tr>
<tr><td><code>wsctl status [PANE]</code></td><td>端末の状態と経過時間を返します（省略時は現在の端末）。</td></tr>
<tr><td><code>wsctl wait PANE [--state S] [--timeout SEC]</code></td><td>指定した端末が目的の状態になるまで待機します。</td></tr>
<tr><td><code>wsctl open FILE [LINE [COLUMN]]</code></td><td>呼び出した端末の隣でファイルを開きます。その端末が別のタブグループにある場合は、表示中のグループを切り替えずに開きます。ファイルはワークスペース内に限ります。</td></tr>
<tr><td><code>wsctl notify KIND MESSAGE [PANE]</code></td><td><code>notice</code>、<code>completed</code>、<code>error</code> の通知を送ります。メッセージは 300 文字までです。</td></tr>
<tr><td><code>wsctl hook AGENT EVENT</code></td><td>フック用の通知を送ります（<code>claude</code> / <code>gemini</code> / <code>codex</code>、<code>waiting</code> / <code>completed</code> / <code>error</code>）。sdedit 外では何もせず終了 0。</td></tr>
<tr><td><code>wsctl statusline claude [COMMAND]</code></td><td>Claude Code のステータスラインから使用率とリセット時刻を受け取り、指定したコマンドを実行します。</td></tr>
<tr><td><code>wsctl split DIRECTION [PROGRAM [ARGS...]]</code></td><td><code>left</code>、<code>right</code>、<code>up</code>、<code>down</code> に端末を分割し、登録完了を待ってから新しい端末の ID を出力します。作業ディレクトリはワークスペース内に限ります。</td></tr>
<tr><td><code>wsctl send [--enter] PANE TEXT</code></td><td>ID で指定した端末に文字列を送ります。</td></tr>
<tr><td><code>wsctl send [--enter] --to TITLE TEXT</code></td><td>利用者が付けた端末名で指定した端末に文字列を送ります。</td></tr>
</tbody></table>
<p>状態は <code>idle</code>（待機）、<code>running</code>、<code>waiting</code>、<code>completed</code>、<code>error</code> です。<code>wait</code> の初期の対象は <code>completed</code>、<code>waiting</code>、<code>error</code> です。通知を出さないコマンドの終了を待つ場合は、<code>--state completed,waiting,error,idle</code> を指定します（待機の判定は macOS / Linux）。Windows の端末は、合図を受けるまで <code>running</code> を返します。</p>
<p>成功すると結果（一覧、ID、または <code>ok</code>）を出力します。失敗すると <code>wsctl:</code> で始まるメッセージを出力し、0 以外で終了します。</p>'''),
                ('examples', '使用例', '''<pre><code>wsctl open README.md 12 3
wsctl split right                 # 右に新しいシェル
wsctl split down npm test         # 下に分割してコマンドを実行
npm run build && wsctl notify completed "Build done" || wsctl notify error "Build failed"
wsctl send "$APP_PANE_ID" "echo hello"</code></pre>
<p>PowerShell では、端末 ID を <code>$env:APP_PANE_ID</code> で参照します。</p>'''),
                ('send', '別の端末に送る', '''<p><code>send</code> に指定できるのは、制御文字を含まない 1 行の文字列です。初期状態では<strong>貼り付けるだけで、実行しません。</strong></p>
<ol>
<li>受け側の端末の本文を右クリックし、<strong>端末名を変更…</strong> で名前（例: <code>agent</code>）を付けます。</li>
<li>実行まで任せる場合は、同じメニューの <strong>wsctl send --enter を許可</strong> を選びます。端末に「Enter 許可中」と表示され、表示を押すと解除できます。</li>
<li>送る側の端末で実行します。</li>
</ol>
<pre><code>wsctl send --to agent "npm test"           # 貼り付けのみ
wsctl send --enter --to agent "npm test"   # 許可した端末で実行</code></pre>
<p><code>--to</code> の対象は、利用者が付けた端末名だけです。自動で表示するタブ名では指定できません。大文字と小文字は区別しません。一致する端末が複数ある場合は、<code>wsctl list</code> で調べた ID を指定します。Enter の許可は端末ごとで、端末を開き直すと無効に戻ります。</p>
<p><strong>注意:</strong> <code>--enter</code> を許可すると、他の端末のプロセスがその端末でコマンドを実行できます。必要な端末だけで許可してください。</p>'''),
                ('permissions', '権限と安全性', '''<table><thead><tr><th>コマンド</th><th>設定の「端末間操作」</th><th>接続元の確認（macOS / Linux）</th></tr></thead><tbody>
<tr><td><code>ping</code>、<code>open</code>、<code>notify</code>、<code>hook</code>、<code>statusline</code></td><td>影響しない</td><td>なし</td></tr>
<tr><td><code>list</code>、<code>status</code>、<code>wait</code>、<code>split</code>、<code>send</code></td><td>有効が必要</td><td>sdedit の端末から起動したプロセスのみ</td></tr>
</tbody></table>
<p>Windows では、現在のユーザーに限定したローカルの名前付きパイプを使い、接続元プロセスの確認はしません。</p>
<p>設定の <strong>wsctl による端末間操作（list / split / send）を許可する</strong> を無効にすると、3 つのコマンドをまとめて止められます。<code>split</code> と <code>send</code> の実行は、<strong>出力</strong> タブの <strong>Terminal Control</strong> に記録します。</p>'''),
                ('errors', 'エラーと対処', '''<table><thead><tr><th>メッセージ</th><th>対処</th></tr></thead><tbody>
<tr><td><code>Run wsctl inside an sdedit terminal.</code></td><td>sdedit の端末で実行します。</td></tr>
<tr><td><code>Inter-terminal control is disabled in Settings.</code></td><td>設定で端末間操作を有効にします。</td></tr>
<tr><td><code>Only processes running inside an sdedit terminal may run this command.</code></td><td>端末から起動したプロセスで実行します。端末から切り離して常駐するプロセスは拒否されることがあります。</td></tr>
<tr><td><code>Enter submission is not allowed for the target terminal. …</code></td><td>受け側の端末で Enter を許可します。</td></tr>
<tr><td><code>No named terminal matches "…". …</code></td><td>受け側の端末の右クリックメニューで名前を付けるか、端末 ID を指定します。</td></tr>
<tr><td><code>Multiple active terminals match title "…". …</code></td><td>端末 ID を指定します。</td></tr>
<tr><td><code>Select a file inside the workspace.</code></td><td>開いているフォルダー内のファイルを指定します。</td></tr>
<tr><td><code>The workspace has changed.</code></td><td>フォルダーを切り替えた後の端末で実行し直します。</td></tr>
</tbody></table>'''),
            ],
        },
        'shortcuts': {
            'title': 'キーボードショートカット',
            'summary': '操作ごとのキーと、端末にフォーカスがあるときの扱い。',
            'sections': [
                ('general', '全般', '''<p>この章の表は、初期状態の割り当てです。<a href="#customize">設定で変更</a>できます。「端末内」は、端末にフォーカスがあるときもアプリの操作になるかを示します。ならないキーは、シェルやプログラムに渡ります。</p>
<table><thead><tr><th>操作</th><th>キー</th><th>端末内</th></tr></thead><tbody>
<tr><td>コマンドパレット</td><td><kbd>Cmd/Ctrl+Shift+P</kbd></td><td>使える</td></tr>
<tr><td>ファイルをすばやく開く</td><td><kbd>Cmd/Ctrl+P</kbd></td><td>macOS のみ</td></tr>
<tr><td>ワークスペース全体を検索</td><td><kbd>Cmd/Ctrl+Shift+F</kbd></td><td>macOS のみ</td></tr>
<tr><td>Explorer の表示切り替え</td><td><kbd>Cmd/Ctrl+B</kbd></td><td>macOS のみ</td></tr>
<tr><td>すべて保存</td><td><kbd>Cmd/Ctrl+Alt+S</kbd></td><td>macOS のみ</td></tr>
<tr><td>次の端末通知</td><td><kbd>Cmd/Ctrl+Shift+J</kbd></td><td>使える</td></tr>
<tr><td>ペインを最大化・復元</td><td><kbd>Cmd/Ctrl+Shift+M</kbd></td><td>使える</td></tr>
<tr><td>タブを閉じる</td><td><kbd>Cmd/Ctrl+W</kbd></td><td>使えない</td></tr>
<tr><td>無題の新規ファイル</td><td><kbd>Cmd/Ctrl+N</kbd></td><td>使えない</td></tr>
<tr><td>名前を付けて保存</td><td><kbd>Cmd/Ctrl+Shift+S</kbd></td><td>使えない</td></tr>
<tr><td>新しいウィンドウ</td><td><kbd>Cmd/Ctrl+Shift+N</kbd></td><td>macOS のみ</td></tr>
</tbody></table>'''),
                ('panes', 'ペインとタブ', '''<table><thead><tr><th>操作</th><th>キー</th><th>端末内</th></tr></thead><tbody>
<tr><td>同じペインの次・前のタブ</td><td><kbd>Ctrl+Tab</kbd> / <kbd>Ctrl+Shift+Tab</kbd></td><td>使える</td></tr>
<tr><td>前・次のペイン</td><td><kbd>Alt+PageUp</kbd> / <kbd>Alt+PageDown</kbd></td><td>設定で切り替え</td></tr>
<tr><td>タブを上下左右に分割（エディタ内を除く）</td><td><kbd>Alt+Shift+矢印</kbd></td><td>設定で切り替え</td></tr>
<tr><td>移動履歴の戻る・進む（macOS）</td><td><kbd>Ctrl+-</kbd> / <kbd>Ctrl+Shift+-</kbd></td><td>使えない</td></tr>
<tr><td>移動履歴の戻る・進む（Windows / Linux）</td><td><kbd>Alt+←</kbd> / <kbd>Alt+→</kbd></td><td>使えない</td></tr>
</tbody></table>
<p>「設定で切り替え」のキーは、初期状態では端末内でも使えます。</p>'''),
                ('tab-groups', 'タブグループ', '''<table><thead><tr><th>操作</th><th>macOS</th><th>Windows / Linux</th></tr></thead><tbody>
<tr><td>1〜9 番目のグループへ切り替え</td><td><kbd>Cmd+1</kbd>〜<kbd>9</kbd></td><td><kbd>Ctrl+Alt+1</kbd>〜<kbd>9</kbd></td></tr>
<tr><td>前・次のグループ</td><td><kbd>Cmd+Option+←</kbd> / <kbd>→</kbd></td><td><kbd>Ctrl+Alt+PageUp</kbd> / <kbd>PageDown</kbd></td></tr>
<tr><td>名前で選んで切り替え</td><td><kbd>Cmd+Shift+E</kbd></td><td><kbd>Ctrl+Shift+E</kbd></td></tr>
</tbody></table>
<p>端末にフォーカスがあるときも使えます。Windows と Linux の実機でのキーの衝突は確認していません。追加、名前の変更、閉じる操作には、初期状態のキーがありません。</p>'''),
                ('editor', 'エディタ', '''<table><thead><tr><th>操作</th><th>キー</th></tr></thead><tbody>
<tr><td>保存</td><td><kbd>Cmd/Ctrl+S</kbd></td></tr>
<tr><td>ファイル内を検索</td><td><kbd>Cmd/Ctrl+F</kbd></td></tr>
<tr><td>行へ移動</td><td><kbd>Ctrl+G</kbd></td></tr>
<tr><td>行の複製</td><td><kbd>Cmd/Ctrl+Shift+D</kbd></td></tr>
<tr><td>折り返しの切り替え</td><td><kbd>Alt+Z</kbd></td></tr>
<tr><td>文字の拡大・縮小・リセット</td><td><kbd>Cmd/Ctrl+=</kbd> / <kbd>Cmd/Ctrl+-</kbd> / <kbd>Cmd/Ctrl+0</kbd></td></tr>
<tr><td>クイックフィックス（TS / JS）</td><td><kbd>Cmd/Ctrl+.</kbd></td></tr>
<tr><td>定義へ移動・参照を一覧（TS / JS）</td><td><kbd>F12</kbd> / <kbd>Shift+F12</kbd></td></tr>
<tr><td>名前変更・整形（TS / JS）</td><td><kbd>F2</kbd> / <kbd>Alt+Shift+F</kbd></td></tr>
</tbody></table>'''),
                ('terminal', '端末', '''<table><thead><tr><th>操作</th><th>キー</th></tr></thead><tbody>
<tr><td>端末内を検索（macOS）</td><td><kbd>Cmd+F</kbd></td></tr>
<tr><td>端末内を検索（Windows / Linux）</td><td>端末の本文の右クリックメニュー（初期状態のキーはありません）</td></tr>
<tr><td>URL やファイルパスを開く</td><td><kbd>Cmd/Ctrl</kbd> + クリック</td></tr>
</tbody></table>'''),
                ('customize', '割り当てを変える', '''<p><strong>設定</strong> の <strong>キーボードショートカット</strong> で、一覧にある操作の割り当てを変更・解除・リセットできます。操作名やキーで検索し、分類で絞り込めます。変更はすぐに反映します。</p>
<ul>
<li>キーのボタンを押してから、新しい組み合わせを入力します（<kbd>Esc</kbd> で取り消し）。使えるのは、<kbd>Cmd</kbd>・<kbd>Ctrl</kbd>・<kbd>Alt</kbd> のいずれかを含む組み合わせと、ファンクションキー（F1〜F12）です。</li>
<li>ほかの操作に割り当て済みの場合は、移し替えるかを選びます。</li>
<li>コピー、貼り付け、切り取り、元に戻す、やり直し、すべて選択、検索、端末の制御キー（<kbd>Ctrl+C</kbd> など）、macOS の <kbd>Cmd+Q</kbd> は割り当てできません。画面の予約済みの一覧で確認できます。</li>
<li>JSON モードの <code>shortcuts</code> で、割り当てを書き出し・読み込みできます。</li>
<li>現在の割り当ては、コマンドパレット、タブ・エディタ・端末の右クリックメニュー、ボタンの説明に表示します。</li>
</ul>'''),
            ],
        },
        'settings-and-faq': {
            'title': '設定とトラブルシューティング',
            'summary': '設定項目と初期値、よくある質問、不具合の報告方法。',
            'sections': [
                ('settings', '設定を変える', '''<p>ツールバー右端の設定ボタン、またはコマンドパレットで <strong>設定</strong> タブを開きます。<strong>フォーム</strong>と <strong>JSON</strong> を切り替えて編集し、<strong>設定を保存</strong> を押します。設定は検索できます。</p>
<p><strong>テーマ（UI、エディタ、端末をまとめて切り替え）</strong> で、3 つの配色を一度に選べます。<strong>UI テーマ</strong>、<strong>エディタのテーマ</strong>、<strong>端末のテーマ</strong> は個別にも変えられます。</p>
<figure><img src="{assets}/img/settings-ja.webp" alt="テーマ、言語、UI テーマ、エディタの項目が並ぶ設定画面" loading="lazy"><figcaption>設定画面</figcaption></figure>
<figure><img src="{assets}/img/theme-rose-pine-dawn-ja.webp" alt="Rose Pine Dawn の明るい配色で、エディタと端末を分割した画面" loading="lazy"><figcaption>Rosé Pine Dawn</figcaption></figure>
<figure><img src="{assets}/img/theme-everforest-ja.webp" alt="Everforest Dark の配色で、エディタと端末を分割した画面" loading="lazy"><figcaption>Everforest Dark</figcaption></figure>'''),
                ('reference', '設定項目', '''<table><thead><tr><th>JSON のキー</th><th>内容</th><th>初期値</th></tr></thead><tbody>
<tr><td><code>language</code></td><td>表示言語（<code>en</code> / <code>ja</code>）</td><td><code>en</code></td></tr>
<tr><td><code>uiTheme</code></td><td><code>system</code> / <code>dark</code> / <code>light</code> / <code>midnight</code> と、下の追加の配色</td><td><code>dark</code></td></tr>
<tr><td><code>showStatusBar</code></td><td>ステータスバーの表示</td><td><code>true</code></td></tr>
<tr><td><code>editorTheme</code></td><td><code>abyss</code> / <code>light</code> と、下の追加の配色</td><td><code>abyss</code></td></tr>
<tr><td><code>editorFontSize</code></td><td>8〜48</td><td><code>13</code></td></tr>
<tr><td><code>editorFontFamily</code></td><td>空ならシステムの等幅フォント</td><td>空</td></tr>
<tr><td><code>editorWordWrap</code></td><td>行の折り返し</td><td><code>false</code></td></tr>
<tr><td><code>editorShowToolbar</code></td><td>エディタ上部のツールバーの表示</td><td><code>true</code></td></tr>
<tr><td><code>editorRenderWhitespace</code></td><td>空白文字の表示</td><td><code>false</code></td></tr>
<tr><td><code>editorIndentGuides</code></td><td>インデントガイドの表示</td><td><code>true</code></td></tr>
<tr><td><code>editorAutoSave</code></td><td><code>off</code> / <code>onFocusChange</code> / <code>afterDelay</code></td><td><code>off</code></td></tr>
<tr><td><code>editorTrimTrailingWhitespace</code></td><td>保存時に行末の空白を削除</td><td><code>false</code></td></tr>
<tr><td><code>editorInsertFinalNewline</code></td><td>保存時に末尾へ改行を挿入</td><td><code>false</code></td></tr>
<tr><td><code>editorFormatOnSave</code></td><td>保存時に整形（TS / JS）</td><td><code>false</code></td></tr>
<tr><td><code>theme</code></td><td>端末のテーマ: <code>dark</code> / <code>light</code> と、下の追加の配色</td><td><code>dark</code></td></tr>
<tr><td><code>fontSize</code></td><td>端末の文字サイズ（8〜48）</td><td><code>14</code></td></tr>
<tr><td><code>terminalFontFamily</code></td><td>端末のフォント</td><td>空</td></tr>
<tr><td><code>scrollback</code></td><td>端末の履歴の行数（0〜100,000）</td><td><code>1000</code></td></tr>
<tr><td><code>shellPath</code></td><td>新しい端末のシェル（絶対パス）</td><td>空（システムの既定）</td></tr>
<tr><td><code>terminalPaneShortcuts</code></td><td>端末内のペイン分割・移動キー</td><td><code>true</code></td></tr>
<tr><td><code>terminalControlEnabled</code></td><td><code>wsctl</code> の端末間操作</td><td><code>true</code></td></tr>
<tr><td><code>restoreWindows</code></td><td>起動時に前回のウィンドウを開き直す</td><td><code>true</code></td></tr>
<tr><td><code>languageServers</code></td><td>言語サーバー（<code>rust</code>、<code>python</code>）の有効・無効と実行ファイルの場所</td><td>有効、自動で検出</td></tr>
<tr><td><code>usage</code></td><td>エージェントごとの使用量の取得と表示</td><td>すべてオフ</td></tr>
<tr><td><code>shortcuts</code></td><td>変更したキー割り当て（JSON モードで読み書き）</td><td>変更なし</td></tr>
</tbody></table>
<p>追加の配色は <code>nord</code>、<code>monokai</code>、<code>solarized-dark</code>、<code>catppuccin-frappe</code>、<code>one-dark</code>、<code>everforest-dark</code>、<code>gruvbox-material-dark</code>、<code>solarized-light</code>、<code>rose-pine-dawn</code> です。配色の<a href="{repo}/blob/main/docs/third_party_themes.md">出典</a>を公開しています。</p>'''),
                ('faq', 'よくある質問', '''<h3>Git の情報が表示されない</h3><p><a href="{manual}git-and-trust/#trust">フォルダーを信頼</a>してください。<code>git</code> コマンドが使えるかも確認します。</p>
<h3>エージェントが待っているのに状態が変わらない</h3><p><a href="{manual}terminals-and-agents/#hooks">フックを設定</a>してください。合図を出さないプログラムの入力待ちは検出できません。</p>
<h3>OS の通知が出ない</h3><p>通知は、アプリのウィンドウが非アクティブのときに送ります。OS の通知設定で sdedit が許可されているかも確認してください。送信に失敗した場合は、出力タブの System に記録します。</p>
<h3>Windows / Linux の端末で Ctrl+F が検索にならない</h3><p>端末の本文を右クリックし、<strong>ターミナル内を検索</strong> を選んでください。<a href="{manual}shortcuts/#customize">設定</a>でキーを割り当てることもできます。</p>
<h3>問題 に「一部の結果のみ」と表示される</h3><p>大きいファイルや、解析に読み込む量の上限を超えた分は含まれません。</p>
<h3>ファイルを編集できない</h3><p>1 MiB を超えるテキストは読み取り専用です。</p>
<h3>探している機能がない</h3><p><a href="{manual}limitations/">現在できないこと</a>を確認してください。</p>'''),
                ('report', '不具合を報告する', '''<ol>
<li>コマンドパレットで <strong>sdedit について</strong> を開き、版、環境、エラーログ <code>sdedit-errors.log</code> の場所を確認します。<strong>情報をコピー</strong> と <strong>ログの場所を開く</strong> が使えます。</li>
<li><a href="{repo}/issues">GitHub Issues</a> に、OS、アプリの版、再現手順を書いて起票します。</li>
<li>ログを添付する前に、個人情報や秘密の値が含まれていないことを確認します。</li>
</ol>'''),
            ],
        },
        'limitations': {
            'title': '現在できないこと',
            'summary': '一般的なエディタにあって、このアプリにまだない機能と、代わりの方法。',
            'sections': [
                ('about', 'この一覧について', '''<p>{version} のソースを確認して作成しました。ここにない機能が使えることを保証するものではありません。</p><p>多くは<a href="{repo}/blob/main/docs/roadmap.md">ロードマップ</a>で提案している段階で、対応の時期は決まっていません。要望は <a href="{repo}/issues">GitHub Issues</a> に寄せてください。</p>'''),
                ('editing', '編集', '''<table><thead><tr><th>できないこと</th><th>代わりの方法・補足</th></tr></thead><tbody>
<tr><td>UTF-8 以外の文字コード（Shift_JIS、EUC-JP、UTF-16 など）のファイルを開く</td><td>別のツールで UTF-8 に変換します。</td></tr>
<tr><td>1 MiB を超えるファイルを編集する</td><td>先頭 1 MiB を読み取り専用で表示します。</td></tr>
<tr><td>開いたフォルダーの外にあるファイルを、Explorer やクイックオープンから開く</td><td>macOS と Linux では、コマンドラインで指定すると読み込みと保存ができます。それ以外は、ファイルを含むフォルダーを開きます。</td></tr>
<tr><td>拡張子と言語モード・改行コードを恒久的に関連付ける</td><td>ステータスバーでの手動切替はそのタブを開いている間のみ有効です（改行コードは <code>.editorconfig</code> で指定できます）。</td></tr>
<tr><td>約 512 KiB を超える未保存内容（または新しい順に 20 件を超えた分）を、強制終了後に復元する</td><td>退避対象外の警告が表示されます。早めに保存してください。</td></tr>
<tr><td>分割表示した同じファイルで、元に戻す履歴を共有する</td><td>元に戻す操作は、編集した側の表示で行います。</td></tr>
<tr><td>ミニマップ、独自のスニペット、Emmet、Vim のキー操作、スペルチェック</td><td>代わりの機能はありません。</td></tr>
<tr><td>対になる開始タグと終了タグを同時に書き換える</td><td>HTML などの終了タグの自動入力だけ利用できます。</td></tr>
</tbody></table>'''),
                ('language', '言語機能と整形', '''<table><thead><tr><th>できないこと</th><th>代わりの方法・補足</th></tr></thead><tbody>
<tr><td>Less など一部言語の構文ハイライト</td><td>色分けなしのテキストとして編集できます。</td></tr>
<tr><td>TypeScript / JavaScript、Rust、Python 以外の型や意味の診断、定義への移動、参照、名前変更</td><td>端末でコンパイラーや検査ツールを実行します。</td></tr>
<tr><td>言語サーバー（Rust / Python）のクイックフィックス</td><td>手動で修正します。</td></tr>
<tr><td>TS / JS の複数ファイルにまたがるクイックフィックス、保存時の import 自動整理・一括修正、ファイル名変更時の import 自動更新</td><td>単一ファイル内のクイックフィックスは <kbd>Cmd/Ctrl+.</kbd> で利用できます。それ以外は手動で修正し 問題 で確認します。</td></tr>
<tr><td>TS / JS と、言語サーバーが整形に対応する言語以外の整形、Prettier、ESLint、<code>rustfmt</code>、<code>gofmt</code> などの呼び出し</td><td>端末で実行します。変更は自動で再読み込みします。</td></tr>
<tr><td>ワークスペース全体のシンボル検索、パンくず、アウトライン表示</td><td>全文検索を使います。TS / JS はファイル内のシンボル一覧があります。</td></tr>
<tr><td>JSON / YAML のスキーマによる検証</td><td>代わりの機能はありません。</td></tr>
</tbody></table>'''),
                ('git', '差分と Git', '''<table><thead><tr><th>できないこと</th><th>代わりの方法・補足</th></tr></thead><tbody>
<tr><td>差分画面での直接編集、差分の構文ハイライト、極端に大きい差分の仮想スクロール</td><td>左右比較・Unified 表示は閲覧専用です。行番号をクリックするとエディタで該当行を開けます。</td></tr>
<tr><td>Git 変更ガターでの Index 比較、戻す前の差分ポップアップ、4,000 行超ファイルでのガター表示</td><td>ガターは <code>HEAD</code> と比較します。クリックで戻した変更は <kbd>Cmd/Ctrl+Z</kbd> で取り消せます。</td></tr>
<tr><td>3 ペインのマージ画面</td><td><a href="{manual}git-and-trust/#merge">エディタの中で解決</a>します。</td></tr>
<tr><td>マージ、リベース、stash、ブランチの削除、リモートブランチのチェックアウト、強制 push</td><td>git の操作は<a href="{manual}git-and-trust/#limits">端末</a>で実行します。</td></tr>
<tr><td>履歴のグラフ、4,000 行を超えるファイルの blame</td><td>端末で <code>git log --graph</code> や <code>git blame</code> を実行します。</td></tr>
<tr><td>行や範囲単位のステージ</td><td>ファイル単位またはワークスペース配下の一括ステージ、または端末を使います。</td></tr>
</tbody></table>'''),
                ('files', 'ファイルとワークスペース', '''<table><thead><tr><th>できないこと</th><th>代わりの方法・補足</th></tr></thead><tbody>
<tr><td>OS ファイルマネージャーとのファイル貼り付け、ドラッグ移動時の上書き確認</td><td>アプリ内の切り取り・コピー・貼り付けとドラッグ移動を使います（同名衝突時は上書きせずエラーになります）。</td></tr>
<tr><td>OS からドロップして、ファイルをワークスペースに追加する</td><td>ドロップはファイルやフォルダーを開く操作です。追加は OS のファイルマネージャーで行います。</td></tr>
<tr><td>1 つのウィンドウで複数のフォルダーを開く</td><td>フォルダーごとに<a href="{manual}workspace-layout/#windows">ウィンドウ</a>を開きます。</td></tr>
<tr><td>ワークスペースごとの設定</td><td><code>.editorconfig</code> は適用します。</td></tr>
</tbody></table>'''),
                ('preview', 'プレビュー', '''<table><thead><tr><th>できないこと</th><th>代わりの方法・補足</th></tr></thead><tbody>
<tr><td>Markdown プレビューでの Web の画像と SVG の画像の表示</td><td>代替テキストを表示します。</td></tr>
<tr><td>Markdown の編集位置とのスクロール同期、数式、Mermaid の図</td><td>代わりの機能はありません。</td></tr>
<tr><td>SVG の画像表示、PDF の表示、CSV の表形式表示</td><td>SVG と CSV はテキストとして開きます。</td></tr>
</tbody></table>'''),
                ('run', '実行とテスト', '''<table><thead><tr><th>できないこと</th><th>代わりの方法・補足</th></tr></thead><tbody>
<tr><td>タスク（npm スクリプトや Make など）の一覧と実行</td><td>端末で実行します。</td></tr>
<tr><td>コンパイラーなどの出力のエラー行を 問題 に反映する</td><td>端末の <code>パス:行:列</code> を <kbd>Cmd/Ctrl</kbd> + クリックで開きます。</td></tr>
<tr><td>テストの一覧と、エディタからの実行</td><td>端末で実行します。</td></tr>
</tbody></table>'''),
                ('terminal', '端末とエージェント', '''<table><thead><tr><th>できないこと</th><th>代わりの方法・補足</th></tr></thead><tbody>
<tr><td>シェルや起動するコマンドを複数登録して選ぶ</td><td>既定のシェルを 1 つ指定できます。</td></tr>
<tr><td>再起動後に、実行中のプロセスと画面の履歴を復元する</td><td>作業ディレクトリ、タブ名、色を引き継いで新しいシェルを開きます。</td></tr>
<tr><td>Windows の端末の待機状態を、合図なしで判定する</td><td>通知などの合図を受けるまで、状態を表示しません。</td></tr>
<tr><td>合図を出さないプログラムの入力待ちを検出する</td><td><a href="{manual}terminals-and-agents/#hooks">フック</a>で通知します。</td></tr>
<tr><td><code>wsctl</code> で別の端末の出力内容や通知本文（<code>reason</code>）を読み取る</td><td>秘密情報保護のため対象外です。状態取得・完了待ち（<code>status</code> / <code>wait</code>）、送信、通知を利用できます。</td></tr>
<tr><td>エージェント用スキルの任意パスへの配置・アプリからのアンインストール、フック設定の自動書き換え</td><td>スキルは固定の 5 箇所へ確認付きで配置します。フックはプレビューをコピーして手動反映します。</td></tr>
<tr><td>エージェントによる変更の時系列表示、チェックポイントからの復元、未確認の変更の管理</td><td>Git でコミットや差分を使います。</td></tr>
<tr><td>端末のタブを、別のタブグループへ移動する</td><td>エディタとツールのタブは移動できます。移動先のグループで端末を開きます。</td></tr>
</tbody></table>'''),
                ('app', 'アプリ全体と配布', '''<table><thead><tr><th>できないこと</th><th>代わりの方法・補足</th></tr></thead><tbody>
<tr><td>拡張機能や外部プラグインを追加する</td><td>代わりの機能はありません。</td></tr>
<tr><td>日本語表示で、すべての文言を日本語にする</td><td>エラーメッセージの一部は英語です。</td></tr>
<tr><td>自動更新と、新しい版の通知</td><td><a href="{release}">GitHub Releases</a> から取得します。</td></tr>
<tr><td>Windows のインストーラー、Intel Mac 向けの配布</td><td>Windows は ZIP を展開して使います。</td></tr>
</tbody></table>'''),
                ('out-of-scope', '対応を予定していないもの', '''<p>次の機能は、現在の方針では対象外です。</p><ul><li>VS Code 拡張機能との互換</li><li>アプリ内の AI 補完とチャット（端末のエージェントが担います）</li><li>デバッガー（当面）</li><li>Dev Containers と Docker の管理画面</li><li>REST クライアント</li><li>SSH などのリモートワークスペース</li></ul>'''),
            ],
        },
    },
}

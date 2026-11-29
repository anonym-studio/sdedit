# アプリアイコン

| ファイル | 元データ | 使う場所 |
| --- | --- | --- |
| `sdedit.icon/` | Icon Composer で編集 | macOS 26 以降。ビルド時に `actool`（Xcode 26 以降）で `Assets.car` になる |
| `icon.icns` | `sdedit.icon` を書き出した画像 | それより前の macOS |
| `icon.ico`、各 PNG | `assets/img/icon.png` | Windows、Linux、実行中のウィンドウ |

指定は `src-tauri/tauri.conf.json` の `bundle.icon` です。`actool` が古い場合、macOS のビルドは `Assets.car` を作らず、`icon.icns` だけになります。

## 作り直し

リポジトリのルートで実行します。`tauri icon` の出力のうち、上の表のファイルだけをここへコピーします。

```sh
tauri="npm exec --yes --package @tauri-apps/cli@2.12.6 -- tauri"
work=$(mktemp -d)

# Windows と Linux
$tauri icon assets/img/icon.png -o "$work/other"

# macOS（Python の Pillow は使わず、sips で余白を付ける）
ictool="$(xcode-select -p)/../Applications/Icon Composer.app/Contents/Executables/ictool"
"$ictool" "$PWD/src-tauri/icons/sdedit.icon" --export-image --output-file "$work/full.png" \
  --platform macOS --rendition Default --width 1024 --height 1024 --scale 1
sips -z 824 824 "$work/full.png" --out "$work/small.png"
sips -p 1024 1024 "$work/small.png" --out "$work/mac.png"
$tauri icon "$work/mac.png" -o "$work/mac"   # icon.icns を使う
```

`tauri` を変数に入れて実行する書き方は `sh` と `bash` 用です。zsh では `$tauri` を `${=tauri}` にします。

アプリ上部のマーク `src/assets/app-icon.png`（64×64）と、サイトの `site/assets/favicon.png`、`apple-touch-icon.png` も `assets/img/icon.png` から作ります。

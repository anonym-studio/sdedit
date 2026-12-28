#!/bin/sh
# 手動確認の準備と、試験用のアプリの起動（docs/quality/manual_checks_v0.1.6.md）
#
#   sh scripts/manual-check.sh prepare   見本と言語サーバーを一時フォルダーに用意し、試験用のアプリをビルドする
#   sh scripts/manual-check.sh run <フォルダー> <見本の名前>   試験用のアプリで見本を開く
#
# 識別子を変えるため、信頼と許可は /Applications の版と別に保存される。HOME は変えない（Git の認証を確かめるため）。
set -eu
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Darwin ] || { printf '%s\n' 'Run this on macOS.' >&2; exit 1; }

commit() { # フォルダー、件名
  git -C "$1" add -A
  git -C "$1" -c user.name=check -c user.email=check@example.invalid -c commit.gpgsign=false commit -qm "$2"
}

prepare() {
  T=$(mktemp -d "${SDEDIT_CHECK_BASE:-/tmp}/sdedit-check.XXXXXX")
  T=$(cd "$T" && pwd -P)
  mkdir -p "$T/tools" "$T/tmp" "$T/rust/src" "$T/python"

  # 言語サーバー。利用者の環境には導入しない。時間がかかるため、ビルドと同時に取得する
  case $(uname -m) in arm64) cpu=aarch64 ;; *) cpu=x86_64 ;; esac
  (
    curl -fsSL -o "$T/tools/rust-analyzer.gz" \
      "https://github.com/rust-lang/rust-analyzer/releases/latest/download/rust-analyzer-$cpu-apple-darwin.gz"
    gunzip "$T/tools/rust-analyzer.gz"
    chmod +x "$T/tools/rust-analyzer"
  ) & rust_server=$!
  npm install --silent --no-audit --no-fund --prefix "$T/tools" pyright & python_server=$!

  printf '[package]\nname = "sample"\nversion = "0.1.0"\nedition = "2021"\n' > "$T/rust/Cargo.toml"
  printf 'target\nCargo.lock\n' > "$T/rust/.gitignore"
  printf 'pub fn greet(name: &str) -> String {\n    format!("こんにちは {name}")\n}\n' > "$T/rust/src/greeting.rs"
  printf 'mod greeting;\n\nfn main() {\n    let message = greeting::greet("世界");\n    println!("{message}");\n}\n' > "$T/rust/src/main.rs"
  git -C "$T/rust" init -q -b main && commit "$T/rust" initial

  printf 'def greet(name: str) -> str:\n    return f"こんにちは {name}"\n' > "$T/python/greeting.py"
  printf 'from greeting import greet\n\nmessage = greet("世界")\nprint(message)\n' > "$T/python/main.py"
  git -C "$T/python" init -q -b main && commit "$T/python" initial

  # 遠隔の代わりのベアリポジトリ。origin/main は手元より1つ進んでいる
  git init -q --bare -b main "$T/remote.git"
  git clone -q "$T/remote.git" "$T/git" 2>/dev/null
  git -C "$T/git" config user.name check
  git -C "$T/git" config user.email check@example.invalid
  git -C "$T/git" config commit.gpgsign false
  printf 'title\nline 2\nline 3\n' > "$T/git/notes.txt"
  printf 'one\n' > "$T/git/other.txt"
  commit "$T/git" initial && git -C "$T/git" push -q -u origin main
  git -C "$T/git" switch -q -c feature
  printf 'title from feature\nline 2\nline 3\n' > "$T/git/notes.txt" && commit "$T/git" 'Change the title on feature'
  git -C "$T/git" switch -q main
  printf 'title from main\nline 2\nline 3\n' > "$T/git/notes.txt" && commit "$T/git" 'Change the title on main'
  git -C "$T/git" push -q
  git clone -q "$T/remote.git" "$T/colleague"
  printf 'two\n' > "$T/colleague/other.txt" && commit "$T/colleague" 'Change other.txt remotely'
  git -C "$T/colleague" push -q

  npm run build
  TAURI_CONFIG='{"identifier":"studio.anonym.sdedit.check"}' \
    cargo build --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
  cargo build --locked --manifest-path cli/Cargo.toml --target-dir src-tauri/target
  wait "$rust_server" || { printf '%s\n' 'Could not get rust-analyzer.' >&2; exit 1; }
  wait "$python_server" || { printf '%s\n' 'Could not get Pyright.' >&2; exit 1; }
  cp src-tauri/target/debug/sdedit src-tauri/target/debug/wsctl "$T/tools/"

  printf '\nフォルダー: %s\nrust-analyzer: %s\npyright: %s\n起動: sh scripts/manual-check.sh run %s rust\n' \
    "$T" "$T/tools/rust-analyzer" "$T/tools/node_modules/.bin/pyright-langserver" "$T"
}

case ${1:-} in
  prepare) prepare ;;
  run)
    [ -d "${2:-}/${3:-}" ] && [ -n "${3:-}" ] || { printf '%s\n' 'Usage: manual-check.sh run <folder> <rust|python|git>' >&2; exit 1; }
    TMPDIR="$2/tmp" exec "$2/tools/sdedit" "$2/$3" ;;
  *) sed -n '2,7p' "$0"; exit 1 ;;
esac

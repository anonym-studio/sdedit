#!/bin/sh
# Build the v0.2.0 (GPUI) sdedit.app for local use. It is ad-hoc signed only;
# signing and notarization are done separately and never here.
#
#   sh scripts/bundle-native.sh                 # this machine's CPU
#   sh scripts/bundle-native.sh universal       # Apple Silicon and Intel
#
# Needs Zig (ZIG=/path/to/zig if it is not on PATH) and, for TypeScript,
# network access to the npm registry.
set -eu

if [ "$(uname -s)" != Darwin ]; then
  printf '%s\n' 'Run the macOS bundle build on macOS.' >&2
  exit 1
fi

cd "$(dirname "$0")/.."

case "${1:-host}" in
  host) targets=$(rustc --print host-tuple) ;;
  universal) targets='aarch64-apple-darwin x86_64-apple-darwin' ;;
  *) printf 'Unknown target: %s\n' "$1" >&2; exit 2 ;;
esac

# TypeScript 7 (native) is shipped as the TS/JS language server. Update the
# version and both checksums together.
typescript_version=7.1.2
typescript_sha512_arm64='ROVgh8dtipoZEPF/9iT0KXjmSYYqEvJkE0lZ04hCOXuJM7aaZk/cqorkjTTxTg5flNNmgTkinIMKLso7xsqQAA=='
typescript_sha512_x64='M6lYqP/RRk/R7qhC1/1w529Ta9j+xPmPC07VVqJffPRDcSeV6gapFu3z6kpjv8pt5D3ukjjonG7OZ+6laa4A9Q=='

export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-13.0}"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' native/Cargo.toml | head -n 1)
out=native/target/bundle
app="$out/sdedit.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$out/download"

apps='' controls='' compilers='' library=''
for target in $targets; do
  cargo build --release --locked --manifest-path native/Cargo.toml --target "$target"
  cargo build --release --locked --manifest-path cli/Cargo.toml --target "$target"
  apps="$apps native/target/$target/release/sdedit-native"
  controls="$controls cli/target/$target/release/wsctl"

  case "$target" in
    aarch64-*) cpu=arm64 expected=$typescript_sha512_arm64 ;;
    *) cpu=x64 expected=$typescript_sha512_x64 ;;
  esac
  archive="$out/download/typescript-darwin-$cpu-$typescript_version.tgz"
  [ -f "$archive" ] || curl --fail --silent --show-error --location -o "$archive" \
    "https://registry.npmjs.org/@typescript/typescript-darwin-$cpu/-/typescript-darwin-$cpu-$typescript_version.tgz"
  actual=$(openssl dgst -sha512 -binary "$archive" | openssl base64 -A)
  if [ "$actual" != "$expected" ]; then
    printf 'Checksum mismatch: %s\n' "$archive" >&2
    rm -f "$archive"
    exit 1
  fi
  unpacked="$out/download/typescript-$cpu"
  rm -rf "$unpacked"
  mkdir -p "$unpacked"
  tar -xzf "$archive" -C "$unpacked"
  compilers="$compilers $unpacked/package/lib/tsc"
  library="$unpacked/package"
done

# shellcheck disable=SC2086 # the lists are paths without spaces
lipo -create $apps -output "$app/Contents/MacOS/sdedit"
# shellcheck disable=SC2086
lipo -create $controls -output "$app/Contents/MacOS/wsctl"

# The declaration files are the same for both CPUs; only the binary differs.
mkdir -p "$app/Contents/Resources/typescript"
cp -R "$library/lib" "$library/LICENSE" "$library/NOTICE.txt" "$app/Contents/Resources/typescript/"
# shellcheck disable=SC2086
lipo -create $compilers -output "$app/Contents/Resources/typescript/lib/tsc"

cp src-tauri/icons/icon.icns "$app/Contents/Resources/icon.icns"
cp LICENSE "$app/Contents/Resources/LICENSE"
# The Rust dependencies and Ghostty linked into the app, with their license texts.
# shellcheck disable=SC2046 # the paths have no spaces
cargo metadata --locked --format-version 1 --manifest-path native/Cargo.toml |
  node scripts/third-party-licenses.mjs \
    $(find native/target/*/release/build -name 'LICENSE*' -type f -path '*libghostty-vt-sys*/out/src/*') \
    >"$app/Contents/Resources/THIRD_PARTY_LICENSES.txt"

cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>sdedit</string>
  <key>CFBundleDisplayName</key><string>sdedit</string>
  <key>CFBundleIdentifier</key><string>studio.anonym.sdedit</string>
  <key>CFBundleExecutable</key><string>sdedit</string>
  <key>CFBundleIconFile</key><string>icon.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist" >/dev/null

codesign --force --sign - "$app/Contents/Resources/typescript/lib/tsc"
codesign --force --sign - "$app/Contents/MacOS/wsctl"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
printf 'Built %s (ad-hoc signed)\n' "$app"

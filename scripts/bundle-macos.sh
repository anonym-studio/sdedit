#!/bin/sh
# Build sdedit.app.
#
# Without APPLE_SIGNING_IDENTITY the bundle is ad-hoc signed for local use.
# With a "Developer ID Application" identity, sign-macos.sh signs, notarizes
# and staples it. Never write signing values here.
set -eu

if [ "$(uname -s)" != Darwin ]; then
  printf '%s\n' 'Run the macOS bundle build on macOS.' >&2
  exit 1
fi

target=$(rustc --print host-tuple)
npm run build:desktop
cp src-tauri/target/release/wsctl "src-tauri/target/release/wsctl-$target"
npm exec --yes --package @tauri-apps/cli@2.12.6 -- tauri bundle \
  --features custom-protocol --bundles app --no-sign --no-binary-patching \
  --config '{"bundle":{"active":true,"externalBin":["target/release/wsctl"],"icon":["icons/icon.png"]}}'

app=src-tauri/target/release/bundle/macos/sdedit.app
if [ "${APPLE_SIGNING_IDENTITY:--}" != - ]; then
  sh scripts/sign-macos.sh "$app"
else
  codesign --force --sign - "$app/Contents/MacOS/wsctl"
  codesign --force --sign - "$app"
  codesign --verify --deep --strict "$app"
  printf '%s\n' 'Bundle is ad-hoc signed (APPLE_SIGNING_IDENTITY is not set).'
fi

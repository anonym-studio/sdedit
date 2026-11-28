#!/bin/sh
# Build sdedit.app.
#
# Without APPLE_SIGNING_IDENTITY the bundle is ad-hoc signed for local use.
# With a "Developer ID Application" identity it is signed with the hardened
# runtime, and the Tauri CLI notarizes and staples it when either
# APPLE_API_ISSUER, APPLE_API_KEY and APPLE_API_KEY_PATH, or APPLE_ID,
# APPLE_PASSWORD and APPLE_TEAM_ID are set. Never write these values here.
set -eu

if [ "$(uname -s)" != Darwin ]; then
  printf '%s\n' 'Run the macOS bundle build on macOS.' >&2
  exit 1
fi

identity=${APPLE_SIGNING_IDENTITY:--}
notarize=no
if [ "$identity" != - ]; then
  if [ -n "${APPLE_API_ISSUER:-}" ] && [ -n "${APPLE_API_KEY:-}" ] && [ -n "${APPLE_API_KEY_PATH:-}" ]; then
    notarize=yes
  elif [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_PASSWORD:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ]; then
    notarize=yes
  fi
fi

target=$(rustc --print host-tuple)
npm run build:desktop
cp src-tauri/target/release/wsctl "src-tauri/target/release/wsctl-$target"

if [ "$identity" = - ]; then
  set -- --no-sign
else
  set --
fi
npm exec --yes --package @tauri-apps/cli@2.12.6 -- tauri bundle \
  --features custom-protocol --bundles app --no-binary-patching "$@" \
  --config '{"bundle":{"active":true,"externalBin":["target/release/wsctl"],"icon":["icons/icon.png"]}}'

app=src-tauri/target/release/bundle/macos/sdedit.app
if [ "$identity" = - ]; then
  codesign --force --sign - "$app/Contents/MacOS/wsctl"
  codesign --force --sign - "$app"
fi
codesign --verify --deep --strict "$app"

if [ "$identity" = - ]; then
  printf '%s\n' 'Bundle is ad-hoc signed (APPLE_SIGNING_IDENTITY is not set).'
elif [ "$notarize" = yes ]; then
  xcrun stapler validate "$app"
  spctl --assess --type execute "$app"
  printf '%s\n' 'Bundle is signed, notarized and stapled.'
else
  printf '%s\n' 'Bundle is signed but NOT notarized (notarization variables are not set).'
fi

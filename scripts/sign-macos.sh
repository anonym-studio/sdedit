#!/bin/sh
# Sign sdedit.app with a Developer ID certificate, then notarize and staple it.
# Used by bundle-macos.sh and by the release workflow. Needs only Xcode tools.
#
# Required: APPLE_SIGNING_IDENTITY
# Notarization (all three or none): APPLE_API_KEY, APPLE_API_ISSUER, APPLE_API_KEY_PATH
# Set REQUIRE_NOTARIZATION=1 to fail instead of skipping notarization.
set -eu

app=${1:?usage: sign-macos.sh path/to/sdedit.app}
identity=${APPLE_SIGNING_IDENTITY:?APPLE_SIGNING_IDENTITY is not set}

if [ -n "${APPLE_API_KEY:-}" ] && [ -n "${APPLE_API_ISSUER:-}" ] && [ -n "${APPLE_API_KEY_PATH:-}" ]; then
  notarize=yes
elif [ -z "${APPLE_API_KEY:-}${APPLE_API_ISSUER:-}${APPLE_API_KEY_PATH:-}" ] && [ "${REQUIRE_NOTARIZATION:-}" != 1 ]; then
  notarize=no
else
  printf '%s\n' 'Set all of APPLE_API_KEY, APPLE_API_ISSUER and APPLE_API_KEY_PATH.' >&2
  exit 1
fi

# Nested executables must be signed before the bundle that contains them.
for target in "$app/Contents/MacOS/wsctl" "$app"; do
  codesign --force --options runtime --timestamp --sign "$identity" "$target"
done
codesign --verify --deep --strict "$app"

if [ "$notarize" = no ]; then
  printf '%s\n' 'Bundle is signed but NOT notarized (notarization variables are not set).'
  exit 0
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
ditto -c -k --keepParent "$app" "$work/sdedit.zip"

notary() {
  xcrun notarytool "$@" --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER"
}

printf '%s\n' 'Submitting the app to the Apple notary service...'
notary submit "$work/sdedit.zip" --wait --timeout 20m --output-format json >"$work/result.json" || true
status=$(plutil -extract status raw -o - "$work/result.json" 2>/dev/null) || status=unknown
if [ "$status" != Accepted ]; then
  printf 'Notarization failed with status: %s\n' "$status" >&2
  cat "$work/result.json" >&2
  if id=$(plutil -extract id raw -o - "$work/result.json" 2>/dev/null); then
    notary log "$id" >&2 || true
  fi
  exit 1
fi

xcrun stapler staple "$app"
xcrun stapler validate "$app"
spctl --assess --type execute "$app"
printf '%s\n' 'Bundle is signed, notarized and stapled.'

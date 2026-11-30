#!/usr/bin/env bash
# Copy the CLI and manager UI into Zone.app, sign it, and package it in a DMG.
# Usage: package-tauri.sh <version> <arch> <app> <zone-bin> <manager-ui> <outdir>
# Optional env: APPLE_SIGNING_IDENTITY signs with Developer ID instead of ad hoc;
# APPLE_API_KEY, APPLE_API_ISSUER and APPLE_API_KEY_PATH notarize and staple the DMG.
set -euo pipefail

if [[ $# -ne 6 ]]; then
  echo "usage: package-tauri.sh <version> <arch> <app> <zone-bin> <manager-ui> <outdir>" >&2
  exit 2
fi

version=$1
arch=$2
app=$3
zone_bin=$4
manager_ui=$5
outdir=$6

if [[ ! -d $app ]]; then
  echo "missing Zone.app: $app" >&2
  exit 1
fi
if [[ ! -f $manager_ui/index.html ]]; then
  echo "missing manager UI: $manager_ui/index.html" >&2
  exit 1
fi

macos="$app/Contents/MacOS"
resources="$app/Contents/Resources"
mkdir -p "$macos" "$resources/manager"
cp "$zone_bin" "$macos/zone"
chmod 755 "$macos/zone"
if [[ -x $macos/zone-desktop ]]; then
  chmod 755 "$macos/zone-desktop"
fi
cp -R "$manager_ui"/. "$resources/manager/"

if [[ -n ${APPLE_SIGNING_IDENTITY:-} ]]; then
  for binary in "$macos"/*; do
    codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$binary"
  done
  codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$app"
  codesign --verify --strict --verbose=2 "$app"
elif command -v codesign >/dev/null; then
  codesign --force --deep --sign - "$app" >/dev/null
fi

name="Zone-${version}-darwin-${arch}.dmg"
mkdir -p "$outdir"
staging=$(mktemp -d "$outdir/.dmg.XXXXXX")
trap 'rm -rf "$staging"' EXIT
payload="$staging/payload"
image="$staging/$name"
mkdir "$payload"
ditto "$app" "$payload/Zone.app"
ln -s /Applications "$payload/Applications"
hdiutil create -srcfolder "$payload" -volname Zone -format UDZO "$image"

if [[ -n ${APPLE_SIGNING_IDENTITY:-} ]]; then
  codesign --sign "$APPLE_SIGNING_IDENTITY" --timestamp --identifier com.abnegate.zone.dmg "$image"
  codesign --verify --strict "$image"
fi

if [[ -n ${APPLE_SIGNING_IDENTITY:-} && -n ${APPLE_API_KEY_PATH:-} ]]; then
  : "${APPLE_API_KEY:?set APPLE_API_KEY}"
  : "${APPLE_API_ISSUER:?set APPLE_API_ISSUER}"
  xcrun notarytool submit "$image" \
    --key "$APPLE_API_KEY_PATH" \
    --key-id "$APPLE_API_KEY" \
    --issuer "$APPLE_API_ISSUER" \
    --wait
  xcrun stapler staple "$image"
fi

mv -f "$image" "$outdir/$name"
echo "wrote $outdir/$name"

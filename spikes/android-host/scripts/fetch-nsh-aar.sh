#!/usr/bin/env bash
# Downloads nsh.aar from the longbridge/nsh v0.7.2 release into app/libs/ (verified against the release's .sha256).
set -euo pipefail
version=v0.7.2
base="https://github.com/longbridge/nsh/releases/download/$version"
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl -fsSL -o "$work/nsh-embed-android.zip" "$base/nsh-embed-android.zip"
curl -fsSL -o "$work/nsh-embed-android.zip.sha256" "$base/nsh-embed-android.zip.sha256"
(cd "$work" && sha256sum -c nsh-embed-android.zip.sha256)
unzip -q -o "$work/nsh-embed-android.zip" -d "$work/x"
mkdir -p "$here/app/libs"
cp "$work/x/nsh-embed-android/nsh.aar" "$here/app/libs/nsh.aar"

#!/usr/bin/env bash
# Builds the TSX bundle into the APK's assets.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
cd "$here/tsx"
nsh build App.tsx --release --out ../app/src/main/assets/nsh

#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
version=$(jq -r .version app/nsh.json)
core=${version%%[-+]*}
if [[ $core == "$version" ]]; then
  IFS=. read -r major minor patch <<<"$core"
  core="$major.$minor.$((patch + 1))"
fi
echo "$core-dev.$(git rev-list --count HEAD)+g$(git rev-parse --short=7 HEAD)"

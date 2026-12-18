#!/usr/bin/env bash
# The version of a build that is not a release, on stdout:
#   <app/nsh.json version>-dev.<commits since the latest v* tag>+g<short commit>
# e.g. `0.2.0-beta.2-dev.7+g1a8fee9`. The commit is build metadata; the count orders the
# builds of one version. With no v* tag yet, the count is every commit.
# Used by the nightly (nightly.yml) and by a manual test build (release.yml).
set -euo pipefail

cd "$(dirname "$0")/.."
version=$(jq -r .version app/nsh.json)
range=HEAD
if tag=$(git describe --tags --abbrev=0 --match 'v*' 2>/dev/null); then
  range="$tag..HEAD"
fi
echo "$version-dev.$(git rev-list --count "$range")+g$(git rev-parse --short=7 HEAD)"

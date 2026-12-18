#!/usr/bin/env bash
# The version of a build that is not a release, on stdout:
#   <X.Y.Z of app/nsh.json "version">-dev.<git rev-list --count HEAD>+g<short commit>
# e.g. `0.2.0-dev.312+g1a8fee9` while app/nsh.json says 0.2.0-beta.2. The pre-release part of
# the version is dropped, so semver puts the build after that version's betas and before
# 0.2.0 itself; the count is the build number, which only grows along main, so a later
# nightly is always newer, as the app's update check compares them. The commit is build metadata.
# Used by the nightly (nightly.yml) and by a manual test build (release.yml).
set -euo pipefail

cd "$(dirname "$0")/.."
version=$(jq -r .version app/nsh.json)
echo "${version%%-*}-dev.$(git rev-list --count HEAD)+g$(git rev-parse --short=7 HEAD)"

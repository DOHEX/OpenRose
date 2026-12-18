#!/usr/bin/env bash
# The version of a build that is not a release, on stdout:
#   <next X.Y.Z>-dev.<git rev-list --count HEAD>+g<short commit>
# The next X.Y.Z is the one app/nsh.json "version" is heading for: its X.Y.Z while that is a
# beta (0.3.0-beta.2 gives 0.3.0), and the next patch after a stable version (0.3.0 gives
# 0.3.1). So semver always puts a nightly after the last release, whichever it was: after that
# version's betas, after a stable one, and before the next release (0.3.1, or a 0.4.0-beta.1
# that sets app/nsh.json to 0.4.0-beta.1 and so moves the nightlies on to 0.4.0). Only the next
# patch is never overtaken by a release: a minor guess (0.4.0) would fall back to 0.3.2 after a
# 0.3.1 fix. The count is the build number, which only grows along main, so a later nightly is
# always newer, as the app's update check compares them. The commit is build metadata.
# e.g. `0.2.0-dev.179+g2add02e` while app/nsh.json says 0.2.0-beta.2.
# Used by the nightly (nightly.yml) and by a manual test build (release.yml).
set -euo pipefail

cd "$(dirname "$0")/.."
version=$(jq -r .version app/nsh.json)
core=${version%%[-+]*}
if [[ $core == "$version" ]]; then
  IFS=. read -r major minor patch <<<"$core"
  core="$major.$minor.$((patch + 1))"
fi
echo "$core-dev.$(git rev-list --count HEAD)+g$(git rev-parse --short=7 HEAD)"

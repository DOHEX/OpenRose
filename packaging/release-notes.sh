#!/usr/bin/env bash
# The GitHub release notes of one version, on stdout:
#   1. its CHANGELOG.md section, written by hand (highlights, verification, known issues);
#   2. the commits since the previous tag, grouped by git-cliff (cliff.toml), when given;
#   3. the download matrix, built from the files in the dist directory, with install hints.
#
# Usage: packaging/release-notes.sh <version> <dist dir> [changes.md]
# A tag needs the section `## [<version>] - YYYY-MM-DD`. With NOTES_DRAFT=1 (a manual
# workflow run) the `## [Unreleased]` section stands in when that one is missing, and a line
# saying so when it is empty, so a test build's notes still come out.
# Fails on a file in dist that the matrix does not list, so no package goes unlinked.
set -euo pipefail

version=$1
dist=$2
changes=${3:-}
repo=${GITHUB_REPOSITORY:-DOHEX/OpenRose}
base="https://github.com/$repo/releases/download/v$version"

# Prints the body of the section whose heading line is exactly $1.
section() {
  awk -v h="$1" '$0 == h { on = 1; next } on && /^## \[/ { exit } on { print }' CHANGELOG.md
}

heading=$(grep -E "^## \[${version//./\\.}\] - [0-9]{4}-[0-9]{2}-[0-9]{2}$" CHANGELOG.md | head -n1 || true)
if [[ -n "$heading" ]]; then
  body=$(section "$heading")
elif [[ "${NOTES_DRAFT:-}" == 1 ]]; then
  body=$(section "## [Unreleased]")
else
  echo "CHANGELOG.md has no '## [$version] - YYYY-MM-DD' section: date the [Unreleased] one before tagging" >&2
  exit 1
fi
if [[ -z "${body//[[:space:]]/}" ]]; then
  if [[ "${NOTES_DRAFT:-}" != 1 ]]; then
    echo "CHANGELOG.md: the section for $version is empty" >&2
    exit 1
  fi
  body="（CHANGELOG.md 的 [Unreleased] 还是空的。）"
fi

# One cell: "label file" pairs, each linked when dist has the file, joined by " · "; else "—".
cell() {
  local out=""
  while (($# >= 2)); do
    if [[ -f "$dist/$2" ]]; then
      out+="${out:+ · }[$1]($base/$2)"
    fi
    shift 2
  done
  printf '%s' "${out:-—}"
}

v=$version
# A pre-release (`0.2.0-beta.1`) says so first, and points to the stable one.
if [[ "$version" == *-* ]]; then
  cat <<EOF
> [!NOTE]
> 这是测试版，可能还有没发现的问题。遇到问题请用[设备问题模板](https://github.com/$repo/issues/new?template=device-problem.yml)反馈；想要稳定的版本，请下载[最新正式版](https://github.com/$repo/releases/latest)。

EOF
fi
printf '%s\n' "$body"
if [[ -n "$changes" && -s "$changes" ]]; then
  printf '\n### 变更\n\n'
  cat "$changes"
  printf '\n'
fi

# Rows are platforms, columns processor architectures.
rows=""
row() { rows+="| $1 | $2 | $3 | $4 | $5 |"$'\n'; }
row "**Android**" \
  "$(cell apk "OpenRose-$v-android-x86_64.apk")" \
  "$(cell apk "OpenRose-$v-android-arm64.apk")" \
  "$(cell apk "OpenRose-$v-android-arm32.apk")" \
  "$(cell apk "OpenRose-$v-android-universal.apk")"
row "**macOS**" \
  "$(cell dmg "OpenRose-$v-macos-x86_64.dmg" zip "OpenRose-$v-macos-x86_64.zip")" \
  "$(cell dmg "OpenRose-$v-macos-arm64.dmg" zip "OpenRose-$v-macos-arm64.zip")" \
  "—" \
  "$(cell dmg "OpenRose-$v-macos-universal.dmg" zip "OpenRose-$v-macos-universal.zip")"
linux() {
  cell AppImage "OpenRose-$v-linux-$1.AppImage" deb "OpenRose-$v-linux-$1.deb" \
    rpm "OpenRose-$v-linux-$1.rpm" tar.gz "OpenRose-$v-linux-$1.tar.gz"
}
row "**Linux**" "$(linux x86_64)" "$(linux arm64)" "—" "—"
row "**Windows**" \
  "$(cell 安装版 "OpenRose-$v-windows-x86_64-setup.exe" 便携版 "OpenRose-$v-windows-x86_64.zip")" \
  "—" "—" "—"
row "**命令行** macOS" \
  "$(cell tar.gz "openrose-cli-$v-macos-x86_64.tar.gz")" \
  "$(cell tar.gz "openrose-cli-$v-macos-arm64.tar.gz")" \
  "—" \
  "$(cell tar.gz "openrose-cli-$v-macos-universal.tar.gz")"
row "**命令行** Linux" \
  "$(cell tar.gz "openrose-cli-$v-linux-x86_64.tar.gz")" \
  "$(cell tar.gz "openrose-cli-$v-linux-arm64.tar.gz")" \
  "—" "—"
row "**命令行** Windows" \
  "$(cell zip "openrose-cli-$v-windows-x86_64.zip")" \
  "—" "—" "—"

for file in "$dist"/*; do
  name=${file##*/}
  [[ "$name" == SHA256SUMS ]] && continue
  if [[ "$rows" != *"/$name)"* ]]; then
    echo "$name is in $dist but not in the download matrix: add it to packaging/release-notes.sh" >&2
    exit 1
  fi
done

cat <<EOF

### 下载

|  | x86_64 | arm64 | arm32 | universal |
|---|---|---|---|---|
$rows
- **Android**：不确定就下载 universal，它包含全部架构；近几年的手机都是 arm64。HyperOS 增强功能（超级岛、系统耳机页）需要在 LSPosed 管理器里启用 OpenRose 模块，然后重启手机。
- **macOS**：universal 同时支持 Apple 芯片和 Intel。dmg 打开后把 OpenRose 拖进"应用程序"；zip 解压即得 OpenRose.app。安装包没有经过 Apple 公证，第一次打开时请右键点应用，选"打开"。
- **Linux**：AppImage 下载后执行 \`chmod +x\` 就能运行；Debian / Ubuntu 用 deb，Fedora / openSUSE 用 rpm。
- **Windows**：安装版可以从开始菜单打开和卸载，便携版解压即用。安装包没有代码签名，SmartScreen 拦截时点"更多信息 → 仍要运行"。
- 每个文件的 SHA-256 在 [\`SHA256SUMS\`]($base/SHA256SUMS) 里。
EOF

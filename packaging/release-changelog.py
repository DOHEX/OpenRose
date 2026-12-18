#!/usr/bin/env python3
"""Turns CHANGELOG.md's `## [Unreleased]` section into the section of a release, in place.

Usage: packaging/release-changelog.py <version> <YYYY-MM-DD>

A beta (`0.3.0-beta.2`) takes the Unreleased entries as they are under
`## [0.3.0-beta.2] - <date>`. A stable version (`0.3.0`) folds the Unreleased entries and
every `## [0.3.0-beta.N]` section into one `## [0.3.0] - <date>` section, the entries of each
`### ` group together (newest first, groups in the order they first appear), and deletes the
beta headings. Either way a fresh, empty `## [Unreleased]` goes above it.
.github/workflows/release-prepare.yml runs it; the PR it opens is where the section is tidied.
Fails when the version is malformed, already has a section, or would get an empty one.
"""

import re
import sys
from pathlib import Path

VERSION = re.compile(r"^(\d+)\.(\d+)\.(\d+)(-beta\.(\d+))?$")
DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
UNRELEASED = "## [Unreleased]"


def fail(message: str) -> None:
    print(f"release-changelog: {message}", file=sys.stderr)
    sys.exit(1)


def split_sections(lines: list[str]) -> tuple[list[str], list[tuple[str, list[str]]]]:
    preamble: list[str] = []
    sections: list[tuple[str, list[str]]] = []
    for line in lines:
        if line.startswith("## ["):
            sections.append((line, []))
        elif sections:
            sections[-1][1].append(line)
        else:
            preamble.append(line)
    return preamble, sections


def trimmed(lines: list[str]) -> list[str]:
    start, end = 0, len(lines)
    while start < end and not lines[start].strip():
        start += 1
    while end > start and not lines[end - 1].strip():
        end -= 1
    return lines[start:end]


def join_chunks(chunks: list[list[str]]) -> list[str]:
    out: list[str] = []
    for chunk in chunks:
        if not chunk:
            continue
        if out and not (out[-1].startswith("- ") and chunk[0].startswith("- ")):
            out.append("")
        out.extend(chunk)
    return out


def fold(bodies: list[list[str]]) -> list[str]:
    intros: list[list[str]] = []
    groups: dict[str, list[list[str]]] = {}
    for body in bodies:
        heading = None
        current: list[str] = []
        for line in body + ["### "]:
            if line.startswith("### "):
                if heading is None:
                    intros.append(trimmed(current))
                else:
                    groups.setdefault(heading, []).append(trimmed(current))
                heading, current = line.rstrip(), []
            else:
                current.append(line)
    out = join_chunks(intros)
    for heading, chunks in groups.items():
        items = join_chunks(chunks)
        if not items:
            continue
        if out:
            out.append("")
        out += [heading, ""] + items
    return out


def main() -> None:
    if len(sys.argv) != 3:
        fail("usage: release-changelog.py <version> <YYYY-MM-DD>")
    version, date = sys.argv[1], sys.argv[2]
    match = VERSION.match(version)
    if not match:
        fail(f"{version!r} is neither X.Y.Z nor X.Y.Z-beta.N")
    if not DATE.match(date):
        fail(f"{date!r} is not YYYY-MM-DD")

    path = Path(__file__).resolve().parent.parent / "CHANGELOG.md"
    preamble, sections = split_sections(path.read_text(encoding="utf-8").splitlines())

    if any(heading.startswith(f"## [{version}]") for heading, _ in sections):
        fail(f"CHANGELOG.md already has a section for {version}")
    try:
        at = next(i for i, (heading, _) in enumerate(sections) if heading.rstrip() == UNRELEASED)
    except StopIteration:
        fail(f"CHANGELOG.md has no '{UNRELEASED}' section")

    unreleased = sections[at][1]
    if match.group(4):
        body = trimmed(unreleased)
        kept = [s for i, s in enumerate(sections) if i != at]
        insert = at
    else:
        beta = re.compile(rf"^## \[{re.escape(version)}-beta\.\d+\] - ")
        betas = [i for i, (heading, _) in enumerate(sections) if beta.match(heading)]
        body = fold([unreleased] + [sections[i][1] for i in betas])
        dropped = {at, *betas}
        kept = [s for i, s in enumerate(sections) if i not in dropped]
        insert = sum(1 for i in range(at) if i not in dropped)
    if not any(line.strip() for line in body):
        fail(f"the section for {version} would be empty: add entries under '{UNRELEASED}' first")

    kept[insert:insert] = [(UNRELEASED, [""]), (f"## [{version}] - {date}", [""] + body + [""])]
    out = trimmed(preamble) + [""]
    for heading, lines in kept:
        out += [heading] + lines
    path.write_text("\n".join(trimmed(out)) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()

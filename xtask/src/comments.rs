//! The comment ratchet: source code carries no comments. That bans `//` and
//! `/* */` in Rust, TypeScript, JavaScript, Java, Kotlin script, Astro and CSS
//! (CSS has no `//`), `#` in shell and Python, and `<!-- -->` in XML, HTML,
//! SVG and Astro templates. Doc comments (`///`, `//!`, `/** */`, `/*! */`
//! outside CSS), shebangs, `// SAFETY:` proofs, tool directives and generated
//! files are exempt. Files that still hold comments are listed in [`BASELINE`]
//! with their comment line counts; a count may only fall, and the baseline
//! must follow it down.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use crate::Result;

/// Per-file comment line counts the ratchet allows, relative to the repository root.
pub const BASELINE: &str = "xtask/comment-baseline.txt";

const SKIPPED_DIRS: &[&str] = &[".agents/", ".claude/"];
const DIRECTIVES: &[&str] = &[
    "SAFETY:",
    "@ts-",
    "eslint-",
    "biome-ignore",
    "prettier-ignore",
    "shellcheck ",
    "noqa",
    "type: ignore",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lang {
    Rust,
    Kotlin,
    Script,
    Astro,
    Css,
    Markup,
    Shell,
    Python,
}

impl Lang {
    fn of(path: &str) -> Option<Self> {
        Some(match path.rsplit_once('.')?.1 {
            "rs" => Self::Rust,
            "kts" => Self::Kotlin,
            "ts" | "tsx" | "js" | "mjs" | "java" => Self::Script,
            "astro" => Self::Astro,
            "css" => Self::Css,
            "xml" | "html" | "svg" => Self::Markup,
            "sh" => Self::Shell,
            "py" => Self::Python,
            _ => return None,
        })
    }

    const fn nests_block_comments(self) -> bool {
        matches!(self, Self::Rust | Self::Kotlin)
    }

    const fn has_line_comments(self) -> bool {
        !matches!(self, Self::Css)
    }

    const fn has_doc_comments(self) -> bool {
        !matches!(self, Self::Css)
    }

    const fn has_template_strings(self) -> bool {
        matches!(self, Self::Script | Self::Astro)
    }
}

/// A banned comment: its first and last line (1-based), whether nothing but
/// whitespace shares those lines, and its text.
#[derive(Debug, PartialEq, Eq)]
pub struct Comment {
    pub first: usize,
    pub last: usize,
    pub own_lines: bool,
    pub text: String,
}

/// What `cargo xtask comments` does.
#[derive(Clone, Copy)]
pub enum Mode {
    Check,
    Update,
    List,
}

/// `cargo xtask comments`: checks the ratchet, rewrites [`BASELINE`], or
/// prints every banned comment as `path:line: text`.
pub fn run(root: &Path, mode: Mode) -> Result<()> {
    let found = scan(root)?;
    match mode {
        Mode::List => {
            for (path, comments) in &found {
                for c in comments {
                    let text = c.text.replace('\n', "\n    ");
                    println!("{path}:{}: {text}", c.first);
                }
            }
            Ok(())
        }
        Mode::Update => {
            let current = counts(&found);
            let growth = growth(&read_baseline(root)?, &current);
            if !growth.is_empty() {
                bail!("comment ratchet: --update only lowers {BASELINE}:\n{}", growth.join("\n"));
            }
            fs::write(root.join(BASELINE), render(&current))?;
            println!("xtask: {BASELINE} rewritten; {}", summary(&found));
            Ok(())
        }
        Mode::Check => {
            let baseline = read_baseline(root)?;
            let current = counts(&found);
            let mut problems = growth(&baseline, &current);
            if shrunk(&baseline, &current) {
                problems.push(format!(
                    "  comments were deleted: run `cargo xtask comments --update` to lower {BASELINE}"
                ));
            }
            if !problems.is_empty() {
                bail!("comment ratchet:\n{}", problems.join("\n"));
            }
            println!("xtask: comment ratchet holds; {}", summary(&found));
            Ok(())
        }
    }
}

fn scan(root: &Path) -> Result<BTreeMap<String, Vec<Comment>>> {
    let out = Command::new("git")
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .current_dir(root)
        .output()?;
    if !out.status.success() {
        bail!("git ls-files failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let mut found = BTreeMap::new();
    for path in String::from_utf8(out.stdout)?.split('\0') {
        let Some(lang) = Lang::of(path) else { continue };
        if SKIPPED_DIRS.iter().any(|dir| path.starts_with(dir)) {
            continue;
        }
        let Ok(source) = fs::read_to_string(root.join(path)) else { continue };
        if source.lines().next().is_some_and(|l| l.contains("@generated")) {
            continue;
        }
        let comments = comments(&source, lang);
        if !comments.is_empty() {
            found.insert(path.to_owned(), comments);
        }
    }
    Ok(found)
}

fn counts(found: &BTreeMap<String, Vec<Comment>>) -> BTreeMap<String, usize> {
    found.iter().map(|(path, comments)| (path.clone(), comment_lines(comments))).collect()
}

fn comment_lines(comments: &[Comment]) -> usize {
    let mut lines: Vec<usize> = comments.iter().flat_map(|c| c.first..=c.last).collect();
    lines.dedup();
    lines.len()
}

fn summary(found: &BTreeMap<String, Vec<Comment>>) -> String {
    let all = found.values().map(|c| comment_lines(c)).sum::<usize>();
    let own = found
        .values()
        .flatten()
        .filter(|c| c.own_lines)
        .map(|c| c.last - c.first + 1)
        .sum::<usize>();
    format!("{all} comment lines in {} files, {own} of them lines of their own", found.len())
}

fn render(counts: &BTreeMap<String, usize>) -> String {
    counts.iter().fold(String::new(), |mut s, (path, n)| {
        writeln!(s, "{n}\t{path}").unwrap();
        s
    })
}

fn read_baseline(root: &Path) -> Result<BTreeMap<String, usize>> {
    parse(&fs::read_to_string(root.join(BASELINE))?)
}

fn parse(baseline: &str) -> Result<BTreeMap<String, usize>> {
    baseline
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (n, path) =
                l.split_once('\t').ok_or_else(|| format!("{BASELINE}: bad line {l:?}"))?;
            Ok((path.to_owned(), n.parse()?))
        })
        .collect()
}

fn growth(baseline: &BTreeMap<String, usize>, current: &BTreeMap<String, usize>) -> Vec<String> {
    current
        .iter()
        .filter_map(|(path, &n)| {
            let allowed = baseline.get(path).copied().unwrap_or(0);
            (n > allowed).then(|| {
                format!(
                    "  {path}: {n} comment lines, {allowed} allowed; put the why in docs/adr/ \
                     or docs/architecture.md, or in names and types"
                )
            })
        })
        .collect()
}

fn shrunk(baseline: &BTreeMap<String, usize>, current: &BTreeMap<String, usize>) -> bool {
    baseline.iter().any(|(path, &n)| current.get(path).copied().unwrap_or(0) < n)
}

/// Every banned comment in `source`.
fn comments(source: &str, lang: Lang) -> Vec<Comment> {
    match lang {
        Lang::Markup => markup_comments(source),
        Lang::Shell | Lang::Python => hash_comments(source, lang),
        Lang::Rust | Lang::Kotlin | Lang::Script | Lang::Astro | Lang::Css => {
            slash_comments(source, lang)
        }
    }
}

/// The comment spanning `source[start..end]`.
fn span(source: &str, start: usize, end: usize) -> Comment {
    let line_of = |i: usize| 1 + source.as_bytes()[..i].iter().filter(|&&c| c == b'\n').count();
    let before = source[..start].rsplit('\n').next().unwrap_or("");
    let after = source[end..].split('\n').next().unwrap_or("");
    Comment {
        first: line_of(start),
        last: line_of(end.saturating_sub(1).max(start)),
        own_lines: before.trim().is_empty() && after.trim().is_empty(),
        text: source[start..end].to_owned(),
    }
}

fn is_directive(body: &str) -> bool {
    DIRECTIVES.iter().any(|d| body.trim_start().starts_with(d))
}

fn line_end(source: &str, i: usize) -> usize {
    source[i..].find('\n').map_or(source.len(), |n| i + n)
}

fn markup_end(source: &str, start: usize) -> usize {
    source[start + 4..].find("-->").map_or(source.len(), |n| start + 4 + n + 3)
}

fn markup_comments(source: &str) -> Vec<Comment> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(n) = source[from..].find("<!--") {
        let start = from + n;
        from = markup_end(source, start);
        found.push(span(source, start, from));
    }
    found
}

fn slash_comments(source: &str, lang: Lang) -> Vec<Comment> {
    let b = source.as_bytes();
    let mut found = Vec::new();
    let mut directive_end = None;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') && lang.has_line_comments() => {
                let end = line_end(source, i);
                let text = &source[i..end];
                let doc = (text.starts_with("///") && !text.starts_with("////"))
                    || text.starts_with("//!");
                let continues = directive_end.is_some_and(|e: usize| {
                    let gap = &source[e..i];
                    gap.trim().is_empty() && gap.matches('\n').count() == 1
                });
                let directive = continues || is_directive(&text[2..]);
                directive_end = directive.then_some(end);
                if !doc && !directive {
                    found.push(span(source, i, end));
                }
                i = end;
            }
            b'<' if lang == Lang::Astro && source[i..].starts_with("<!--") => {
                let end = markup_end(source, i);
                found.push(span(source, i, end));
                i = end;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let nests = lang.nests_block_comments();
                let mut depth = 1;
                let mut j = i + 2;
                while j < b.len() && depth > 0 {
                    if b[j] == b'*' && b.get(j + 1) == Some(&b'/') {
                        depth -= 1;
                        j += 2;
                    } else if nests && b[j] == b'/' && b.get(j + 1) == Some(&b'*') {
                        depth += 1;
                        j += 2;
                    } else {
                        j += 1;
                    }
                }
                let text = &source[i..j];
                let doc = lang.has_doc_comments()
                    && ((text.starts_with("/**") && !text.starts_with("/**/"))
                        || text.starts_with("/*!"));
                if !doc {
                    found.push(span(source, i, j));
                }
                i = j;
            }
            b'\\' => i += 2,
            b'"' => i = skip_quoted(b, i, b'"', lang == Lang::Rust),
            b'`' if lang.has_template_strings() => i = skip_quoted(b, i, b'`', true),
            b'\'' if lang == Lang::Rust => i = skip_rust_quote(source, i),
            b'\'' => i = skip_quoted(b, i, b'\'', false),
            b'r' if lang == Lang::Rust && raw_string_start(b, i) => i = skip_raw_string(b, i),
            _ => i += 1,
        }
    }
    found
}

/// `#` comments in shell or Python. A shebang on the first line is exempt.
/// Shell starts a comment only where a word starts, and skips heredoc bodies.
fn hash_comments(source: &str, lang: Lang) -> Vec<Comment> {
    let b = source.as_bytes();
    let shell = lang == Lang::Shell;
    let mut found = Vec::new();
    let mut heredocs = Vec::new();
    let mut i = if source.starts_with("#!") { line_end(source, 0) } else { 0 };
    while i < b.len() {
        match b[i] {
            b'#' if !shell || starts_shell_word(b, i) => {
                let end = line_end(source, i);
                if !is_directive(&source[i + 1..end]) {
                    found.push(span(source, i, end));
                }
                i = end;
            }
            b'\\' => i += 2,
            b'\n' => {
                i += 1;
                for (tag, strip_tabs) in heredocs.drain(..) {
                    i = skip_heredoc(source, i, tag, strip_tabs);
                }
            }
            b'<' if shell => match heredoc_start(source, i) {
                Some((tag, strip_tabs, next)) => {
                    heredocs.push((tag, strip_tabs));
                    i = next;
                }
                None => i += 1,
            },
            q @ (b'"' | b'\'') if !shell && b[i..].starts_with(&[q; 3]) => {
                i = skip_triple_quoted(b, i, q);
            }
            b'"' => i = skip_quoted(b, i, b'"', shell),
            b'\'' if shell && i > 0 && b[i - 1] == b'$' => i = skip_quoted(b, i, b'\'', true),
            b'\'' if shell => i = skip_verbatim(b, i, b'\''),
            b'\'' => i = skip_quoted(b, i, b'\'', false),
            b'`' if shell => i = skip_quoted(b, i, b'`', true),
            _ => i += 1,
        }
    }
    found
}

fn starts_shell_word(b: &[u8], i: usize) -> bool {
    i == 0 || matches!(b[i - 1], b' ' | b'\t' | b'\n' | b';' | b'&' | b'|' | b'(' | b')')
}

/// The tag of a heredoc opened at `i` (`<<TAG`, `<<-'TAG'`, `<<"TAG"`), whether
/// its lines may be indented with tabs, and the index past the tag.
fn heredoc_start(source: &str, i: usize) -> Option<(&str, bool, usize)> {
    let rest = source[i..].strip_prefix("<<")?;
    if rest.starts_with('<') || source[..i].ends_with('<') {
        return None;
    }
    let strip_tabs = rest.starts_with('-');
    let word = rest.strip_prefix('-').unwrap_or(rest).trim_start_matches([' ', '\t']);
    let (tag, len) = match word.chars().next()? {
        q @ ('\'' | '"') => {
            let close = word[1..].find(q)?;
            (&word[1..=close], close + 2)
        }
        c if c.is_ascii_alphabetic() || c == '_' => {
            let n =
                word.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(word.len());
            (&word[..n], n)
        }
        _ => return None,
    };
    Some((tag, strip_tabs, source.len() - word.len() + len))
}

/// Index past the line that closes a heredoc whose body starts at `start`.
fn skip_heredoc(source: &str, start: usize, tag: &str, strip_tabs: bool) -> usize {
    let mut i = start;
    while i < source.len() {
        let end = line_end(source, i);
        let line = &source[i..end];
        let line = if strip_tabs { line.trim_start_matches('\t') } else { line };
        i = (end + 1).min(source.len());
        if line == tag {
            return i;
        }
    }
    source.len()
}

/// Index past a Python `"""` or `'''` string opened at `i`.
fn skip_triple_quoted(b: &[u8], i: usize, quote: u8) -> usize {
    let mut j = i + 3;
    while j < b.len() {
        if b[j] == b'\\' {
            j += 2;
        } else if b[j..].starts_with(&[quote; 3]) {
            return j + 3;
        } else {
            j += 1;
        }
    }
    b.len()
}

/// Index past a string opened by `quote` at `i` that has no escapes, as shell's `'…'`.
fn skip_verbatim(b: &[u8], i: usize, quote: u8) -> usize {
    b[i + 1..].iter().position(|&c| c == quote).map_or(b.len(), |n| i + n + 2)
}

/// Index past the string opened by `quote` at `i`; a string that cannot span
/// lines also ends at the newline, so a stray apostrophe costs one line at most.
fn skip_quoted(b: &[u8], i: usize, quote: u8, multiline: bool) -> usize {
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'\n' if !multiline => return j,
            c if c == quote => return j + 1,
            _ => j += 1,
        }
    }
    b.len()
}

/// Index past a Rust char literal at `i`, or past the `'` of a lifetime or label.
fn skip_rust_quote(source: &str, i: usize) -> usize {
    let rest = &source[i + 1..];
    if rest.starts_with('\\') {
        return rest.get(2..).and_then(|r| r.find('\'')).map_or(i + 1, |n| i + 4 + n);
    }
    match rest.chars().next() {
        Some(c) if rest[c.len_utf8()..].starts_with('\'') => i + 2 + c.len_utf8(),
        _ => i + 1,
    }
}

fn raw_string_start(b: &[u8], i: usize) -> bool {
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let prefix_ok = match i.checked_sub(1).map(|p| b[p]) {
        None => true,
        Some(b'b' | b'c') => i < 2 || !ident(b[i - 2]),
        Some(c) => !ident(c),
    };
    let hashes = b[i + 1..].iter().take_while(|&&c| c == b'#').count();
    prefix_ok && b.get(i + 1 + hashes) == Some(&b'"')
}

fn skip_raw_string(b: &[u8], i: usize) -> usize {
    let hashes = b[i + 1..].iter().take_while(|&&c| c == b'#').count();
    let body = i + 2 + hashes;
    let close: Vec<u8> = std::iter::once(b'"').chain(std::iter::repeat_n(b'#', hashes)).collect();
    b[body..]
        .windows(close.len())
        .position(|w| w == close)
        .map_or(b.len(), |n| body + n + close.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(source: &str, lang: Lang) -> Vec<(usize, bool)> {
        comments(source, lang).iter().map(|c| (c.first, c.own_lines)).collect()
    }

    #[test]
    fn finds_line_and_block_comments_but_not_docs_or_directives() {
        let rust = "//! crate\n/// item\nfn f() {} // trailing\n// own\n/* block\n */\n//// plain\n// SAFETY: ok\n";
        assert_eq!(lines(rust, Lang::Rust), [(3, false), (4, true), (5, true), (7, true)]);
        let ts = "/** doc */\n/**/ x;\n// @ts-expect-error\ny;\n";
        assert_eq!(lines(ts, Lang::Script), [(2, false)]);
    }

    #[test]
    fn a_safety_comment_keeps_its_continuation_lines() {
        let rust =
            "    // SAFETY: the pointer\n    // stays valid.\n    unsafe { f() }\n    // own\n";
        assert_eq!(lines(rust, Lang::Rust), [(4, true)]);
    }

    #[test]
    fn ignores_comment_markers_inside_literals() {
        let rust = concat!(
            "let a = \"http://x /* y */\";\n",
            "let b = r#\"// \"quoted\" \"#;\n",
            "let c = '/'; let d: &'a str = e; // real\n",
            "let f = b'\"'; // after byte char\n",
        );
        assert_eq!(lines(rust, Lang::Rust), [(3, false), (4, false)]);
        let ts = "const u = `${a}//x`; const r = /^https?:\\/\\//; const s = 'it//s';\n";
        assert!(lines(ts, Lang::Script).is_empty());
    }

    #[test]
    fn rust_block_comments_nest_and_count_every_line() {
        let source = "/* a /* b */ still */ x\n/* one\ntwo */\n";
        let found = comments(source, Lang::Rust);
        assert_eq!(found[0].text, "/* a /* b */ still */");
        assert_eq!(comment_lines(&found), 3);
    }

    #[test]
    fn picks_the_comment_syntax_by_extension() {
        assert_eq!(Lang::of("packaging/dev-version.sh"), Some(Lang::Shell));
        assert_eq!(Lang::of("packaging/release-changelog.py"), Some(Lang::Python));
        assert_eq!(Lang::of("site/src/styles/global.css"), Some(Lang::Css));
        assert_eq!(Lang::of("android/rose-host/lint.xml"), Some(Lang::Markup));
        assert_eq!(Lang::of("site/src/layouts/Base.astro"), Some(Lang::Astro));
        assert_eq!(Lang::of("android/gradlew"), None);
        assert_eq!(Lang::of("docs/protocol.md"), None);
    }

    #[test]
    fn shell_comments_start_a_word_outside_quotes_and_heredocs() {
        let shell = concat!(
            "#!/usr/bin/env bash\n",
            "# own\n",
            "n=$# m=${#a} p=${f##*/} # trailing\n",
            "echo '#' \"#\" a#b $'\\'#' '\\' \\#\n",
            "cat <<EOF\n# heading\nEOF\n",
            "cat <<-'END' # after the tag\n\t# body\n\tEND\n",
            "tr <<< '# here' # after a here-string\n",
            "# shellcheck disable=SC2086\n",
        );
        assert_eq!(lines(shell, Lang::Shell), [(2, true), (3, false), (8, false), (11, false)]);
    }

    #[test]
    fn python_comments_sit_outside_strings_and_docstrings() {
        let python = concat!(
            "#!/usr/bin/env python3\n",
            "\"\"\"Doc # not a comment.\n\"\"\"\n",
            "x = '#' + \"#\"  # trailing\n",
            "y = r'\\'#'#tight\n",
            "# own\n",
            "z = 1  # noqa: E501\n",
        );
        assert_eq!(lines(python, Lang::Python), [(4, false), (5, false), (6, true)]);
    }

    #[test]
    fn css_has_block_comments_only_and_no_doc_comments() {
        let css = "/* own */\na { background: url(https://x/y.png); }\n/** plain */\n";
        assert_eq!(lines(css, Lang::Css), [(1, true), (3, true)]);
    }

    #[test]
    fn markup_comments_count_every_line_and_astro_has_both_kinds() {
        let xml = concat!(
            "<?xml version=\"1.0\"?>\n",
            "<!-- one\n     two -->\n",
            "<a href=\"https://x\">it's // text</a> <!-- trailing -->\n",
        );
        assert_eq!(lines(xml, Lang::Markup), [(2, true), (4, false)]);
        assert_eq!(comment_lines(&comments(xml, Lang::Markup)), 3);
        let astro = "---\nconst a = 1; // front\n---\n<!-- template -->\n<p>{a}</p>\n";
        assert_eq!(lines(astro, Lang::Astro), [(2, false), (4, true)]);
    }

    #[test]
    fn ratchet_rejects_growth_and_new_files_and_notices_deletions() {
        let baseline = parse("3\ta.rs\n2\tb.rs\n").unwrap();
        let grown = BTreeMap::from([("a.rs".into(), 4), ("b.rs".into(), 2), ("c.rs".into(), 1)]);
        let problems = growth(&baseline, &grown);
        assert!(problems[0].starts_with("  a.rs: 4 comment lines, 3 allowed"));
        assert!(problems[1].starts_with("  c.rs: 1 comment lines, 0 allowed"));
        assert_eq!(problems.len(), 2);
        let fewer = BTreeMap::from([("a.rs".into(), 3)]);
        assert!(growth(&baseline, &fewer).is_empty());
        assert!(shrunk(&baseline, &fewer));
        assert!(!shrunk(&baseline, &baseline));
    }
}

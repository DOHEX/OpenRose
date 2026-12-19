---
name: delete-comment
description: Sort the comments in a scope into tautology, stale, excuse, decision record or fact; delete them; move their knowledge out; then lower the comment ratchet.
disable-model-invocation: true
---

# Delete comments

Scope is the path prefix the user gives (`crates/rose-proto`, `app/src/report.ts`), else the whole repository. The ratchet is `cargo xtask comments` (`xtask/src/comments.rs`). It bans comments in source, script and markup files and counts what's left per file in `xtask/comment-baseline.txt`; the module doc of `xtask/src/comments.rs` lists the file types and syntaxes it reads. Doc comments (`///`, `//!`, `/** */`), shebangs, `// SAFETY:` proofs, tool directives and generated files are exempt: leave them alone.

## Steps

1. **Inventory**: `cargo xtask comments --list | grep '^<scope>'`. Every line `path:line: text` is one comment to sort. Done when you've taken in the whole list.
2. **Sort** every comment into one bucket. Check its claim against the current code before you call it a tautology or stale:
   - **Tautology**: the code already says it (dividers, labels, narration of the next line). If the knowledge belongs in the code, put it in a name, a named constant or a test name, with behaviour unchanged; a script's usage line becomes `${1:?$usage}`.
   - **Stale**: it names code, files or behaviour that no longer exist or no longer hold.
   - **Excuse**: it justifies a hack the code would not need if it were built properly ("for now", "workaround", "good enough", magic numbers, swallowed errors, duplicated logic).
   - **Decision record**: a deliberate choice that passes the ADR bar: hard to reverse, surprising without context, the result of a real trade-off.
   - **Fact**: reverse-engineered protocol bytes, firmware or model quirks, platform behaviour, test-vector provenance. Knowledge that is neither a decision nor visible in the code.
3. **Act** on each bucket:
   - Tautology, stale: delete.
   - Excuse: delete, then file one issue per hack: `gh issue create --label tech-debt --title "<imperative>" --body …`. The body names the symbol and file, quotes the deleted comment verbatim, says why it's a hack, and gives the proposed fix and its acceptance criterion.
   - Decision record: delete, then write `docs/adr/NNNN-slug.md` (the next number in `docs/adr/`). Write it in Chinese, as the rest of `docs/` is: a title, then 1–3 sentences giving the context, the decision and the reason. Add 考虑过的方案 only when a rejected option is worth remembering.
   - Fact: delete, then merge it into the matching section of `docs/protocol.md` (wire values, model quirks, test-vector provenance) or `docs/architecture.md` (platform behaviour), in Chinese and in that document's style. Hardware evidence goes to `docs/hardware-log.md` with device, firmware, date and result (AGENTS.md). Screens, copy and motion go to `app/DESIGN.md`, in English. When a fact is already in the doc, say so and add nothing.
   When a deleted line leaves a doubled blank line or a blank line after `{`, delete that too. Run `cargo fmt --all`, and `cargo fmt` in `app/ext/openrose`.
4. **Lower the ratchet**: `cargo xtask comments --update`. It only lowers counts. `git diff xtask/comment-baseline.txt` should show only falling counts and removed lines. Done when `cargo xtask comments --list | grep '^<scope>'` prints nothing.
5. **Verify**: `cargo xtask check` passes.
6. **Report**: a tally per bucket, the physical lines deleted, the ADRs and architecture sections touched, and the issue URLs.

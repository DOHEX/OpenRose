# OpenRose

Cross-platform client for ROSE / ROSESELSA headphones: Rust core crates (`crates/`, `cli/`), an NSH app (`app/`, TSX + Rust `nshm` in `app/ext/openrose`), and an Android Java/LSPosed library (`android/rose-host`) merged into the APK.

## Build and verification

- **Full check**: run `cargo xtask check` (or `--fast`, `--rust`, `--app` to run one stage). `app/ext/openrose` has its own `[workspace]`, so root `cargo test --workspace` skips the NSH module, its `aarch64-linux-android` clippy target, and `app/` TSX checks/tests. `--fast` also checks for case-insensitive path and TS/JS module stem collisions.
- **Android APK**: run `cargo xtask android [--dev] [<nsh package flags>]`, which builds `rose-host` with Gradle first; bare `nsh package` packages whatever AARs already sit in `android/rose-host/build/outputs/aar/`. Default packages `app/App.tsx` (release/nightly, zero sandbox code); `--dev` packages `app/sandbox/Dev.tsx` (single APK with runtime demo mode toggled by tapping the About version row 5 times).
- **NSH version pin**: bump `nsh` in `.mise.toml` together with `nsh-core` and the exact `nsh-platform-android` pin in `app/ext/openrose/Cargo.toml`; `nsh package` rejects a mismatch, and a stale `nsh-platform-android` links a second nsh-core on Android.
- **Release bundle**: `cargo xtask check` also runs `nsh build --release`, so minified-bundle issues are caught before packaging.
- **Generated workspace locks**: `app/.nsh/rust/Cargo.lock` and `app/.nsh/rust-describe/Cargo.lock` are committed. `nsh-icon` asks for `nsh-core >=0.7`, so a cold resolve takes the newest nsh-core next to the pinned one and the build fails on two cores; the locks keep every crate on the pinned NSH. Commit them when nsh changes them, and after bumping NSH update them with `cargo update --manifest-path app/.nsh/<dir>/Cargo.toml`.
- **Website**: `site/` (Astro + Starlight, Bun) sits outside `cargo xtask check`. It reads `fixtures/models.toml`, `app/locales/app.yml`, `app/theme.json` and `CHANGELOG.md` at build time, so after changing any of them or `site/`, run `bun run check && bun run build` in `site/`.
- **Hardware-free UI check**: `cargo xtask sandbox` (`--mobile`, `--tui`, `--android`, or `--apk`) runs `app/sandbox/Sandbox.tsx` directly in demo mode; for single-app Android testing alongside real headphones, use `cargo xtask android --dev --run`.

## Invariants and gotchas

- **Live by default, fixed on report**: every capability a model's configuration offers is enabled, with no per-capability verification levels or experimental marking. Problems arrive as user reports (`app/src/state/report.ts` offers one when a write ends `mismatch` or `unconfirmed`; `.github/ISSUE_TEMPLATE/device-problem.yml`); fix them from the attached raw log.
- **Android library packaging**: write `android/rose-host` in Java 17, never Kotlin. `nsh package` ships no `kotlin-stdlib` and resolves no Maven transitives; copy a runtime AAR into `android/rose-host/build/outputs/aar/` and list it in `app/nsh.json` `android.libraries`.
- **Single control owner on HyperOS**: OpenRose's foreground service owns the sole control link and sends every notification; LSPosed hooks in `android/rose-host/.../xposed/` only wake OpenRose, intercept Xiaomi's MMA connections, or spoof headset identity.
- **Components before layout**: build UI from `nsh-miuix` parts (`Card`, `SmallTitle`, `Button`, `Switch`, `SwitchPreference`, `CheckboxPreference`, `DropdownPreference`, `BasicComponent`, `ArrowPreference`, `NavigationBar`, `NavigationRail`, `ScrollArea`, `SearchBar`, `Dialog`, `TabRow`, `DropdownMenu`, …) and `app/src/ui/` helpers (`Section`, `Alert`, `StatusBadge`, …) before hand-made rows and buttons (`app/DESIGN.md`).
- **Code without comments**: carry intent in names, types and tests; a decision goes to `docs/adr/`, a protocol fact to `docs/protocol.md`, a platform or architecture fact to `docs/architecture.md`. `cargo xtask comments` ratchets the remaining comments down in source, scripts and markup (`//`, `/* */`, `#` in shell and Python, `<!-- -->`; doc comments, shebangs and `// SAFETY:` are exempt; workflows and TOML keep theirs); after deleting some, run `cargo xtask comments --update`. For bulk cleanup, use `/delete-comment`.
- **Hardware evidence log**: when device tests or reverse-engineering settle a `[待验证]` item or reveal platform/handoff behavior, record device, firmware, date, and observed result in `docs/hardware-log.md`, and rewrite the affected statement in `docs/architecture.md` or `docs/protocol.md`. Keep work logs (test counts, what was added when) out of `docs/`.
- **Changelog with the change**: a change users can notice adds its entry under `## [Unreleased]` in `CHANGELOG.md` in the same commit, in Chinese and from the user's side (what changed for them, any step they must take). Leave out refactors, CI, tests and internal docs: the release notes list commits on their own. Releasing only dates the heading and tidies the section; a stable release folds its betas' sections (`0.2.0-beta.1`) into its own.
- **Pull requests and Conventional Commits**: every change reaches `main` through a pull request that the maintainer squash-merges (the only merge the repo allows), so the PR title becomes the commit on `main` and the PR's own commits are dropped. Write the title as `type(scope): description`, because git-cliff (`cliff.toml`) builds each GitHub release's "变更" list from these and drops any message that isn't one; `pr-title.yml` runs `cog verify` (`cog.toml`) on it and fails otherwise. Types are `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci` and `chore`; only `feat`, `fix` and `perf` reach the release notes. The scope is optional and names the area (`app`, `android`, `session`, `proto`, `platform`, `handoff`, `site`, `xtask`, `deps`, `release`, `agents`, …); mark a breaking change with `!` before the colon. Write the description in English, in the past tense, starting lowercase with no full stop, e.g. `fix(session): kept the case battery the way RoseLink does, across connections`; a release PR is `chore(release): 0.2.0`. A change across several areas keeps the title short and lists `- area: …` lines in the PR description. `lefthook install` sets up the pre-commit rustfmt and comment-ratchet checks.
- **Versions and build numbers**: `app/nsh.json` `version` is the one version (the CLI reads it in `cli/build.rs`); a pre-release suffix (`-beta.N`) drafts a GitHub pre-release. The build number (`versionCode`, `CFBundleVersion`) is `git rev-list --count HEAD`, passed as `--build` by release.yml and `cargo xtask android`; keep `build` out of `nsh.json`.
- **Releases and nightly**: release by running `release-prepare.yml` from main (`gh workflow run release-prepare.yml -f version=0.3.0`, or `0.3.0-beta.N`); it sets the version, turns `[Unreleased]` into the version's section with `packaging/release-changelog.py` (folding a stable version's betas in), and opens the `chore(release): <version>` PR. Merging it makes `release-tag.yml` push `v<version>` and run `release.yml` on the tag, which drafts the release to publish by hand. Every push to main replaces the `nightly` pre-release (`nightly.yml`, version from `packaging/dev-version.sh`: the coming X.Y.Z, the beta's or the next patch after a stable one, `-dev.<commit count>+g<commit>`; notes only from git-cliff), which the site never offers. Both build through `build.yml`; change the packages there.
- **Workflows**: pin every action to a full commit SHA with its version as a comment (`uses: actions/checkout@<sha> # v7.0.1`; Dependabot updates both), check out with `persist-credentials: false` unless a later step pushes (then `true`, said outright), pass a reusable workflow only the secrets it reads, never `secrets: inherit`, and give every job a `timeout-minutes`. check.yml's `fast-checks` job runs zizmor (`.github/zizmor.yml`) and `actionlint` and fails on any finding; run `zizmor .github` and `actionlint` before pushing a workflow change.
- **Upstream reports**: file an NSH or `nsh-miuix` defect upstream rather than patch around it in the app. Before drafting, read that repo's `CONTRIBUTING.md` and `.github/ISSUE_TEMPLATE/`, confirm `main` still has the defect, and reproduce it on a device with the template's smallest `App.tsx`.

## References

- **Session, platforms, HyperOS hooks, notifications, or handoff** → read `docs/architecture.md`.
- **Model table or wire values of a protocol family** → read `docs/protocol.md`.
- **Device test results, or settling a `[待验证]` item** → read `docs/hardware-log.md`.
- **App screens, model-driven controls, navigation, `nsh-miuix` wrappers, copy and locales, Sandbox, or motion** → read `app/DESIGN.md`.
- **Models or capabilities changed, or the model table codegen (`xtask/src/codegen.rs`)** → read `fixtures/README.md`.

## Agent skills

### Issue tracker

GitHub Issues in `DOHEX/OpenRose` via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role vocabulary (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context (`GLOSSARY.md` and `docs/adr/` at the repo root). See `docs/agents/domain.md`.

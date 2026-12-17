# OpenRose

Cross-platform client for ROSE / ROSESELSA headphones: Rust core crates (`crates/`, `cli/`), an NSH app (`app/`, TSX + Rust `nshm` in `app/ext/openrose`), and an Android Java/LSPosed library (`android/rose-host`) merged into the APK.

## Build and verification

- **Full check**: run `cargo xtask check`. `app/ext/openrose` has its own `[workspace]`, so root `cargo test --workspace` skips the NSH module, its `aarch64-linux-android` clippy target, and `app/` TSX checks/tests.
- **Android APK**: run `cargo xtask android [<nsh package flags>]`, which builds `rose-host` with Gradle first; bare `nsh package` packages whatever AARs already sit in `android/rose-host/build/outputs/aar/`.
- **NSH version pin**: bump `nsh` in `.mise.toml` together with `nsh-core` and the exact `nsh-platform-android` pin in `app/ext/openrose/Cargo.toml`; `nsh package` rejects a mismatch, and a stale `nsh-platform-android` links a second nsh-core on Android.
- **Release bundle**: `cargo xtask check` also runs `nsh build --release`, because only the minified bundle can fail. QuickJS reads `of/` as a regular expression when it looks ahead past a `(`, so the release build fails with `invalid number literal` whenever the minifier happens to name a variable `of` that is divided. Which variable gets that name shifts with the bundle's imports (e.g. `app/src/pages/ScanPair.tsx` imports `nsh-scanner` as a namespace for this); change the import shape until it passes, and go back to named imports once [longbridge/nsh#6350](https://github.com/longbridge/nsh/issues/6350) is fixed.
- **Generated workspace locks**: `app/.nsh/rust/Cargo.lock` and `app/.nsh/rust-describe/Cargo.lock` are committed. `nsh-icon` asks for `nsh-core >=0.7`, so a cold resolve takes the newest nsh-core next to the pinned one and the build fails on two cores; the locks keep every crate on the pinned NSH. Commit them when nsh changes them, and after bumping NSH update them with `cargo update --manifest-path app/.nsh/<dir>/Cargo.toml`.
- **Website**: `site/` (Astro + Starlight, Bun) sits outside `cargo xtask check`. It reads `fixtures/models.toml`, `app/locales/app.yml` and `CHANGELOG.md` at build time, so after changing any of them or `site/`, run `bun run check && bun run build` in `site/`.
- **Hardware-free UI check**: `nsh run Sandbox.tsx` in `app/` (`--target tui` over SSH) exercises every model, stage, and write outcome without a headset.

## Invariants and gotchas

- **Live by default, fixed on report**: every capability a model's configuration offers is enabled, with no per-capability verification levels or experimental marking. Problems arrive as user reports (`app/src/report.ts` offers one when a write ends `mismatch` or `unconfirmed`; `.github/ISSUE_TEMPLATE/device-problem.yml`); fix them from the attached raw log.
- **Android library packaging**: write `android/rose-host` in Java 17 classes without `record`s, never Kotlin. `nsh package` ships no `kotlin-stdlib`, resolves no Maven transitives, and cannot dex `record` classes; copy a runtime AAR into `android/rose-host/build/outputs/aar/` and list it in `app/nsh.json` `android.libraries`.
- **Single control owner on HyperOS**: OpenRose's foreground service owns the sole control link and sends every notification; LSPosed hooks in `android/rose-host/.../xposed/` only wake OpenRose, intercept Xiaomi's MMA connections, or spoof headset identity.
- **Components before layout**: build UI from `shadcn-nsh` parts (`Item`, `Dialog` / `DialogClose`, `Field`, `Status`, …) before hand-made rows and buttons; inside a card an `Item` takes `style={cardRow}` (`app/DESIGN.md`).
- **Code without comments**: carry intent in names, types and tests; a decision goes to `docs/adr/`, a protocol fact to `docs/protocol.md`, a platform or architecture fact to `docs/architecture.md`. `cargo xtask comments` ratchets the remaining `//` and `/* */` comments down (doc comments and `// SAFETY:` are exempt); after deleting some, run `cargo xtask comments --update`. For bulk cleanup, use `/delete-comment`.
- **Hardware evidence log**: when device tests or reverse-engineering settle a `[待验证]` item or reveal platform/handoff behavior, record device, firmware, date, and observed result in `docs/hardware-log.md`, and rewrite the affected statement in `docs/architecture.md` or `docs/protocol.md`. Keep work logs (test counts, what was added when) out of `docs/`.
- **Changelog with the change**: a change users can notice adds its entry under `## [Unreleased]` in `CHANGELOG.md` in the same commit, in Chinese and from the user's side (what changed for them, any step they must take). Leave out refactors, CI, tests and internal docs: the release notes list commits on their own. Releasing only dates the heading and tidies the section; a stable release folds its betas' sections (`0.2.0-beta.1`) into its own.
- **Versions and build numbers**: `app/nsh.json` `version` is the one version (the CLI reads it in `cli/build.rs`); a pre-release suffix (`-beta.N`) drafts a GitHub pre-release. The build number (`versionCode`, `CFBundleVersion`) is `git rev-list --count HEAD`, passed as `--build` by release.yml and `cargo xtask android`; keep `build` out of `nsh.json`.
- **Upstream reports**: file an NSH or `shadcn-nsh` defect upstream rather than patch around it in the app. Before drafting, read that repo's `CONTRIBUTING.md` and `.github/ISSUE_TEMPLATE/`, confirm `main` still has the defect, and reproduce it on a device with the template's smallest `App.tsx`.

## References

- **Session, platforms, HyperOS hooks, notifications, or handoff** → read `docs/architecture.md`.
- **Model table or wire values of a protocol family** → read `docs/protocol.md`.
- **Device test results, or settling a `[待验证]` item** → read `docs/hardware-log.md`.
- **App screens, model-driven controls, navigation, `shadcn-nsh` wrappers, copy and locales, Sandbox, or motion** → read `app/DESIGN.md`.
- **Models or capabilities changed, or the model table codegen (`xtask/src/codegen.rs`)** → read `fixtures/README.md`.

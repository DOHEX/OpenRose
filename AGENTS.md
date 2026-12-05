# OpenRose

Cross-platform client for ROSE / ROSESELSA headphones: Rust core crates (`crates/`, `cli/`), an NSH app (`app/`, TSX + Rust `nshm` in `app/ext/openrose`), and an Android Java/LSPosed library (`android/rose-host`) merged into the APK.

## Build and verification

- **Full check**: run `cargo xtask check`. `app/ext/openrose` has its own `[workspace]`, so root `cargo test --workspace` skips the NSH module, its `aarch64-linux-android` clippy target, and `app/` TSX checks/tests.
- **Android APK**: run `cargo xtask android [<nsh package flags>]`, which builds `rose-host` with Gradle first; bare `nsh package` packages whatever AARs already sit in `android/rose-host/build/outputs/aar/`.
- **NSH version pin**: bump `nsh` in `.mise.toml` together with `nsh-core` in `app/ext/openrose/Cargo.toml`; `nsh package` rejects a mismatch.
- **Website**: `site/` (Astro + Starlight, Bun) sits outside `cargo xtask check`. It reads `fixtures/validation.toml`, `app/locales/app.yml` and `CHANGELOG.md` at build time, so after changing any of them or `site/`, run `bun run check && bun run build` in `site/`.
- **Hardware-free UI check**: `nsh run Sandbox.tsx` in `app/` (`--target tui` over SSH) exercises every model, stage, and write outcome without a headset.

## Invariants and gotchas

- **Truthful verification levels**: `fixtures/validation.toml` levels (`static` → `read` → `written` → `confirmed`) advance monotonically on real-hardware evidence only; a protocol ACK is `written`, a read-back or observable effect `confirmed`.
- **Android library packaging**: write `android/rose-host` in Java 17 classes without `record`s, never Kotlin. `nsh package` ships no `kotlin-stdlib`, resolves no Maven transitives, and cannot dex `record` classes; copy a runtime AAR into `android/rose-host/build/outputs/aar/` and list it in `app/nsh.json` `android.libraries`.
- **Single control owner on HyperOS**: OpenRose's foreground service owns the sole control link and sends every notification; LSPosed hooks in `android/rose-host/.../xposed/` only wake OpenRose, intercept Xiaomi's MMA connections, or spoof headset identity.
- **Hardware evidence log**: when device tests or reverse-engineering settle a `[待验证]` item or reveal platform/handoff behavior, record device, firmware, date, and observed result in `docs/architecture.md`.
- **Upstream reports**: file an NSH or `shadcn-nsh` defect upstream rather than patch around it in the app. Before drafting, read that repo's `CONTRIBUTING.md` and `.github/ISSUE_TEMPLATE/`, confirm `main` still has the defect, and reproduce it on a device with the template's smallest `App.tsx`.

## References

- **Protocol, session, handoff, HyperOS hooks, notifications, or `[待验证]` hardware logs** → read `docs/architecture.md`.
- **App screens, model-driven controls, navigation, `shadcn-nsh` wrappers, copy and locales, Sandbox, or motion** → read `app/DESIGN.md`.
- **Verification levels, models or capabilities changed, or registry codegen (`xtask/src/codegen.rs`)** → read `fixtures/README.md`.

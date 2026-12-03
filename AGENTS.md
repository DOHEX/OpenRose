# OpenRose

Cross-platform client for ROSE / ROSESELSA headphones: Rust core crates (`crates/`, `cli/`), an NSH app (`app/`, TSX + Rust `nshm` in `app/ext/openrose`), and an Android Java/LSPosed library (`android/rose-host`) merged into the APK.

## Build and verification

- **Full check**: run `cargo xtask check`. `app/ext/openrose` has its own `[workspace]`, so root `cargo test --workspace` skips the NSH module, its `aarch64-linux-android` clippy target, and `app/` TSX checks/tests.
- **Android APK**: run `cargo xtask android [<nsh package flags>]`. `nsh package` reads prebuilt AARs from `android/rose-host/build/outputs/aar/` and does not invoke Gradle.
- **NSH CLI pin**: `.mise.toml` pins `nsh` to the exact `nsh-core` version in `app/ext/openrose/Cargo.toml`; `nsh package` rejects a version mismatch.
- **Hardware-free UI check**: run `nsh run Sandbox.tsx` in `app/` (`--target tui` over SSH) to test every registered model, stage, and write outcome without a headset; its `模拟耳机` backend (Ctrl+K) runs the real Rust session on simulated ZT headphones. Keep `sandbox/` dev-only and isolated from `App.tsx`.

## Invariants and gotchas

- **Generated registry**: edit `xtask/src/codegen.rs` and regenerate `crates/rose-registry/src/generated.rs` with `cargo xtask gen-registry` (reads `../rose_reverse` or `ROSE_REVERSE_DIR`). Run `cargo xtask gen-validation` when models or capabilities change.
- **Truthful verification levels**: `fixtures/validation.toml` levels (`static` → `read` → `written` → `confirmed`) advance monotonically on real-hardware evidence only. Keep protocol ACK (`written`) distinct from read-back/observable effect (`confirmed`); UI marks `static` writes experimental.
- **Model-driven UI and copy**: drive controls, option lists, and coupling notices in `app/` from `ModelView` capabilities and flags instead of branching on model IDs. Keep `app/locales/app.yml` complete in `zh-CN` (default) and `en`.
- **Android library packaging**: write `android/rose-host` in standard Java 17 classes (avoid Kotlin and Java `record`s). `nsh package` ships no `kotlin-stdlib`, resolves no Maven transitives, and fails to dex `record` classes; copy any runtime AAR into `android/rose-host/build/outputs/aar/` and list it in `app/nsh.json` `android.libraries`.
- **Single control owner on HyperOS**: OpenRose's foreground service owns the sole control link and sends every notification; LSPosed hooks in `android/rose-host/.../xposed/` only wake OpenRose, intercept Xiaomi's MMA connections, or spoof headset identity.
- **Hardware evidence log**: when device tests or reverse-engineering settle a `[待验证]` item or reveal platform/handoff behavior, record device, firmware, date, and observed result in `docs/architecture.md`.

## References

- **Protocol, session, handoff, HyperOS hooks, notifications, or `[待验证]` hardware logs** → read `docs/architecture.md`.
- **App screens, navigation, `shadcn-nsh` wrappers, copy, Sandbox, or motion** → read `app/DESIGN.md`.
- **Verification levels (`static`–`confirmed`) or registry codegen** → read `fixtures/README.md`.

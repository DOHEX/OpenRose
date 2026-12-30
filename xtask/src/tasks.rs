//! The build steps NSH leaves to the repository: the Android package, whose
//! Java component library Gradle builds first, and the checks of every part.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Result;

const DEV_ENTRY: &str = "sandbox/Dev.tsx";
const SANDBOX_ENTRY: &str = "sandbox/Sandbox.tsx";
const SANDBOX_APP_ID: &str = "io.github.dohex.openrose.sandbox";
const SANDBOX_APP_NAME: &str = "OpenRose Sandbox";
const SANDBOX_MOBILE_VIEWPORT: &str = "390x844";

/// Target mode for `cargo xtask sandbox`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxMode {
    Desktop,
    Mobile,
    Tui,
    Android,
    Apk { run: bool },
}

/// Builds `rose-host` with Gradle, then packages the APK that takes its AARs
/// (`app/nsh.json` `android.libraries`). `nsh_args` go to `nsh package`
/// (`--abi arm64-v8a`, `--run`, `--keystore …`). When `dev` is true, packages
/// `app/sandbox/Dev.tsx` (with the runtime version-tap demo mode toggle) and defaults to
/// `--abi arm64-v8a`. Without `--build`, the build number (`versionCode`) is
/// the commit count, as build.yml's, so a local APK installs over a released one.
pub fn android(root: &Path, dev: bool, nsh_args: Vec<String>) -> Result<()> {
    let sdk = android_sdk()?;
    let mut nsh_args = if dev { dev_android_args(nsh_args) } else { nsh_args };
    if !has_flag(&nsh_args, "--build") {
        nsh_args.extend(["--build".into(), commit_count(root)?]);
    }
    let gradle = gradle_rose_host(root);
    let mut package = Command::new("nsh");
    package.args(["package", "--target", "android"]).args(&nsh_args).current_dir(root.join("app"));
    for mut step in [gradle, package] {
        run(step.env("ANDROID_HOME", &sdk))?;
    }
    Ok(())
}

/// Runs or packages `app/sandbox/Sandbox.tsx` on desktop, mobile viewport, TUI, or Android.
pub fn sandbox(root: &Path, mode: SandboxMode, nsh_args: Vec<String>) -> Result<()> {
    match mode {
        SandboxMode::Apk { run: launch } => {
            android(root, false, sandbox_apk_args(launch, nsh_args))
        }
        SandboxMode::Android => {
            let sdk = android_sdk()?;
            let gradle = gradle_rose_host(root);
            let mut dev = Command::new("nsh");
            dev.args(sandbox_run_args(mode, nsh_args)).current_dir(root.join("app"));
            for mut step in [gradle, dev] {
                run(step.env("ANDROID_HOME", &sdk))?;
            }
            Ok(())
        }
        SandboxMode::Desktop | SandboxMode::Mobile | SandboxMode::Tui => {
            let mut dev = Command::new("nsh");
            dev.args(sandbox_run_args(mode, nsh_args)).current_dir(root.join("app"));
            run(&mut dev)
        }
    }
}

fn dev_android_args(nsh_args: Vec<String>) -> Vec<String> {
    let mut args = vec![DEV_ENTRY.to_owned()];
    if !has_flag(&nsh_args, "--abi") {
        args.extend(["--abi".to_owned(), "arm64-v8a".to_owned()]);
    }
    args.extend(nsh_args);
    args
}

fn gradle_rose_host(root: &Path) -> Command {
    let gradlew = if cfg!(windows) { "android/gradlew.bat" } else { "android/gradlew" };
    let mut gradle = Command::new(root.join(gradlew));
    gradle.arg(":rose-host:assembleRelease").current_dir(root.join("android"));
    gradle
}

fn has_flag(args: &[String], flag: &str) -> bool {
    let prefix = format!("{flag}=");
    args.iter().any(|a| a == flag || a.starts_with(&prefix))
}

fn sandbox_run_args(mode: SandboxMode, nsh_args: Vec<String>) -> Vec<String> {
    let mut args = vec!["run".to_owned(), SANDBOX_ENTRY.to_owned()];
    match mode {
        SandboxMode::Mobile if !has_flag(&nsh_args, "--window-size") => {
            args.extend(["--window-size".to_owned(), SANDBOX_MOBILE_VIEWPORT.to_owned()]);
        }
        SandboxMode::Tui if !has_flag(&nsh_args, "--target") => {
            args.extend(["--target".to_owned(), "tui".to_owned()]);
        }
        SandboxMode::Android if !has_flag(&nsh_args, "--target") => {
            args.extend(["--target".to_owned(), "android".to_owned()]);
        }
        _ => {}
    }
    args.extend(nsh_args);
    args
}

fn sandbox_apk_args(launch: bool, nsh_args: Vec<String>) -> Vec<String> {
    let mut args = vec![SANDBOX_ENTRY.to_owned()];
    if !has_flag(&nsh_args, "--abi") {
        args.extend(["--abi".to_owned(), "arm64-v8a".to_owned()]);
    }
    if !has_flag(&nsh_args, "--id") {
        args.extend(["--id".to_owned(), SANDBOX_APP_ID.to_owned()]);
    }
    if !has_flag(&nsh_args, "--name") {
        args.extend(["--name".to_owned(), SANDBOX_APP_NAME.to_owned()]);
    }
    if launch && !has_flag(&nsh_args, "--run") {
        args.push("--run".to_owned());
    }
    args.extend(nsh_args);
    args
}

/// `git rev-list --count HEAD`: the build number of every package.
fn commit_count(root: &Path) -> Result<String> {
    let out =
        Command::new("git").args(["rev-list", "--count", "HEAD"]).current_dir(root).output()?;
    if !out.status.success() {
        bail!("git rev-list --count HEAD failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

/// Checks the comment ratchet and formatting, then lints and tests the
/// workspace, the app's nshm on the host and on Android, and the TSX app.
/// Stops at the first failure.
pub fn check(root: &Path) -> Result<()> {
    crate::comments::run(root, crate::comments::Mode::Check)?;
    let ext = root.join("app/ext/openrose");
    let app = root.join("app");
    let cargo_bin = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let cargo = |dir: &Path, args: &[&str]| {
        let mut c = Command::new(&cargo_bin);
        c.args(args).current_dir(dir);
        c
    };
    let lint = ["clippy", "--all-targets", "--", "-D", "warnings"];
    let mut android_lint =
        cargo(&ext, &["clippy", "--target", "aarch64-linux-android", "--", "-D", "warnings"]);
    let clang = if cfg!(windows) {
        "aarch64-linux-android24-clang.cmd"
    } else {
        "aarch64-linux-android24-clang"
    };
    let ar = if cfg!(windows) { "llvm-ar.exe" } else { "llvm-ar" };
    let android_vars = [
        ("CC_aarch64_linux_android", clang),
        ("AR_aarch64_linux_android", ar),
        ("CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER", clang),
    ];
    if android_vars.iter().any(|(var, _)| env::var_os(var).is_none()) {
        let bin = ndk_bin(&android_sdk()?)?;
        for (var, tool) in android_vars {
            if env::var_os(var).is_none() {
                android_lint.env(var, bin.join(tool));
            }
        }
    }
    let mut nsh_check = Command::new("nsh");
    nsh_check.arg("check").current_dir(&app);
    let mut nsh_test = Command::new("nsh");
    nsh_test.arg("test").current_dir(&app);
    let mut nsh_release = Command::new("nsh");
    nsh_release.args(["build", "--release"]).current_dir(&app);
    let steps = [
        cargo(root, &["fmt", "--all", "--check"]),
        cargo(&ext, &["fmt", "--check"]),
        cargo(root, &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]),
        cargo(
            root,
            &[
                "clippy",
                "-p",
                "rose-platform",
                "-p",
                "openrose-cli",
                "--target",
                "aarch64-apple-darwin",
                "--",
                "-D",
                "warnings",
            ],
        ),
        cargo(
            root,
            &[
                "clippy",
                "-p",
                "rose-platform",
                "-p",
                "openrose-cli",
                "--target",
                "x86_64-pc-windows-msvc",
                "--",
                "-D",
                "warnings",
            ],
        ),
        cargo(root, &["test", "--workspace"]),
        cargo(&ext, &lint),
        android_lint,
        cargo(&ext, &["test"]),
        nsh_check,
        nsh_test,
        nsh_release,
    ];
    for mut step in steps {
        run(&mut step)?;
    }
    println!("xtask: every check passed");
    Ok(())
}

fn run(command: &mut Command) -> Result<()> {
    let line = format!(
        "{} {} (in {})",
        command.get_program().to_string_lossy(),
        command.get_args().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" "),
        command.get_current_dir().map_or_else(|| ".".into(), |d| d.display().to_string()),
    );
    println!("xtask: {line}");
    let status = command.status().map_err(|e| format!("{line}: {e}"))?;
    if !status.success() {
        bail!("{line}: {status}");
    }
    Ok(())
}

/// `ANDROID_HOME`, `ANDROID_SDK_ROOT`, or where Android Studio installs the SDK.
fn android_sdk() -> Result<PathBuf> {
    if let Some(sdk) = env::var_os("ANDROID_HOME").or_else(|| env::var_os("ANDROID_SDK_ROOT")) {
        return Ok(sdk.into());
    }
    let sdk = match env::consts::OS {
        "macos" => {
            PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?).join("Library/Android/sdk")
        }
        "windows" => PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?)
            .join("Android/Sdk"),
        _ => PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?).join("Android/Sdk"),
    };
    if !sdk.is_dir() {
        bail!("no Android SDK: set ANDROID_HOME (looked in {})", sdk.display());
    }
    Ok(sdk)
}

/// The LLVM tools of `ANDROID_NDK_HOME`, or of the newest NDK in the SDK.
fn ndk_bin(sdk: &Path) -> Result<PathBuf> {
    let ndk = match env::var_os("ANDROID_NDK_HOME") {
        Some(ndk) => PathBuf::from(ndk),
        None => {
            let dir = sdk.join("ndk");
            let version = |p: &PathBuf| -> Vec<u64> {
                let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                name.split('.').map(|n| n.parse().unwrap_or(0)).collect()
            };
            std::fs::read_dir(&dir)
                .map_err(|e| format!("no NDK in {}: {e}", dir.display()))?
                .filter_map(|e| Some(e.ok()?.path()))
                .max_by_key(version)
                .ok_or_else(|| format!("no NDK in {}", dir.display()))?
        }
    };
    let host = match env::consts::OS {
        "linux" => "linux-x86_64",
        "macos" => "darwin-x86_64",
        "windows" => "windows-x86_64",
        os => bail!("no NDK host tools known for {os}"),
    };
    Ok(ndk.join("toolchains/llvm/prebuilt").join(host).join("bin"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_android_args_selects_dev_entry_and_defaults_arm64_abi() {
        assert_eq!(
            dev_android_args(vec!["--run".into()]),
            vec!["sandbox/Dev.tsx", "--abi", "arm64-v8a", "--run"]
        );
        assert_eq!(
            dev_android_args(vec!["--abi=arm64-v8a,armeabi-v7a".into()]),
            vec!["sandbox/Dev.tsx", "--abi=arm64-v8a,armeabi-v7a"]
        );
    }

    #[test]
    fn sandbox_run_args_adds_mode_defaults_without_duplicating_overrides() {
        assert_eq!(
            sandbox_run_args(SandboxMode::Mobile, vec!["--fps".into()]),
            vec!["run", "sandbox/Sandbox.tsx", "--window-size", "390x844", "--fps"]
        );
        assert_eq!(
            sandbox_run_args(SandboxMode::Mobile, vec!["--window-size=412x915".into()]),
            vec!["run", "sandbox/Sandbox.tsx", "--window-size=412x915"]
        );
        assert_eq!(
            sandbox_run_args(SandboxMode::Android, vec!["--device".into(), "abc".into()]),
            vec!["run", "sandbox/Sandbox.tsx", "--target", "android", "--device", "abc"]
        );
        assert_eq!(
            sandbox_run_args(SandboxMode::Tui, vec![]),
            vec!["run", "sandbox/Sandbox.tsx", "--target", "tui"]
        );
    }

    #[test]
    fn sandbox_apk_args_uses_coinstallable_defaults_and_respects_overrides() {
        assert_eq!(
            sandbox_apk_args(true, vec![]),
            vec![
                "sandbox/Sandbox.tsx",
                "--abi",
                "arm64-v8a",
                "--id",
                "io.github.dohex.openrose.sandbox",
                "--name",
                "OpenRose Sandbox",
                "--run",
            ]
        );
        assert_eq!(
            sandbox_apk_args(
                false,
                vec!["--abi=arm64-v8a,armeabi-v7a".into(), "--id".into(), "custom.id".into()]
            ),
            vec![
                "sandbox/Sandbox.tsx",
                "--name",
                "OpenRose Sandbox",
                "--abi=arm64-v8a,armeabi-v7a",
                "--id",
                "custom.id",
            ]
        );
    }
}

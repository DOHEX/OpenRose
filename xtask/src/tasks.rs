//! The build steps NSH leaves to the repository: the Android package, whose
//! Java component library Gradle builds first, and the checks of every part.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Result;

/// Builds `rose-host` with Gradle, then packages the APK that takes its AARs
/// (`app/nsh.json` `android.libraries`). `nsh_args` go to `nsh package`
/// (`--abi arm64-v8a`, `--run`, `--keystore …`). Without `--build`, the build
/// number (`versionCode`) is the commit count, as release.yml's, so a local APK
/// installs over a released one.
pub fn android(root: &Path, mut nsh_args: Vec<String>) -> Result<()> {
    let sdk = android_sdk()?;
    if !nsh_args.iter().any(|a| a == "--build" || a.starts_with("--build=")) {
        nsh_args.extend(["--build".into(), commit_count(root)?]);
    }
    let gradlew = if cfg!(windows) { "android/gradlew.bat" } else { "android/gradlew" };
    let mut gradle = Command::new(root.join(gradlew));
    gradle.arg(":rose-host:assembleRelease").current_dir(root.join("android"));
    let mut package = Command::new("nsh");
    package.args(["package", "--target", "android"]).args(&nsh_args).current_dir(root.join("app"));
    for mut step in [gradle, package] {
        run(step.env("ANDROID_HOME", &sdk))?;
    }
    Ok(())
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

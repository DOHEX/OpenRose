//! Repository automation (`cargo xtask <command>`).
//!
//! ```text
//! cargo xtask gen-models     [--source <rose_reverse>]
//! cargo xtask android        [--dev] [<nsh package flags>]
//! cargo xtask sandbox        [--mobile | --tui | --android | --apk [--no-run]] [<nsh flags>]
//! cargo xtask check          [--fast | --rust | --app]
//! cargo xtask comments       [--update | --list]
//! cargo xtask completions    <shell> [--bin-name <name>]
//! ```

use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, CommandFactory, Parser, Subcommand, ValueHint};
use clap_complete::Shell;

pub(crate) type Result<T, E = Box<dyn std::error::Error>> = std::result::Result<T, E>;

macro_rules! bail {
    ($($t:tt)*) => { return Err(format!($($t)*).into()) };
}

mod codegen;
mod comments;
mod tasks;

#[derive(Parser)]
#[command(name = "cargo-xtask", bin_name = "cargo xtask", about = "OpenRose repository automation")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Rewrite crates/rose-proto/src/models/generated.rs and fixtures/models.toml from the
    /// research repository.
    GenModels(SourceArgs),
    /// Build rose-host with Gradle, then package the Android APK with `nsh package`.
    Android {
        /// Package `app/sandbox/Dev.tsx` (enables the version-tap demo mode toggle; defaults to `--abi arm64-v8a`).
        #[arg(long)]
        dev: bool,
        /// Extra flags forwarded verbatim to `nsh package --target android`.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, value_name = "NSH_FLAG")]
        nsh_args: Vec<String>,
    },
    /// Run or package the hardware-free UI sandbox (`app/sandbox/Sandbox.tsx`).
    Sandbox(SandboxArgs),
    /// Check the comment ratchet, case collisions and formatting, then run clippy and tests for
    /// the workspace, app/ext/openrose (host + Android), and the TSX app.
    Check(CheckArgs),
    /// Check the comment ratchet against xtask/comment-baseline.txt.
    Comments {
        /// Rewrite the baseline to the current comment counts.
        #[arg(long, conflicts_with = "list")]
        update: bool,
        /// Print every banned comment as `path:line: text`.
        #[arg(long)]
        list: bool,
    },
    /// Print a shell completion script to stdout.
    Completions {
        /// Target shell.
        #[arg(value_enum)]
        shell: Shell,
        /// Binary name in the generated completion script.
        /// Defaults to `cargo-xtask`, which zsh's `_cargo` loads for `cargo xtask <TAB>`.
        #[arg(long, default_value = "cargo-xtask")]
        bin_name: String,
    },
}

#[derive(Args)]
struct SandboxArgs {
    /// Run on the host desktop with a phone-sized viewport (`390x844`).
    #[arg(long, conflicts_with_all = ["tui", "android", "apk"])]
    mobile: bool,
    /// Run in the terminal (`nsh run sandbox/Sandbox.tsx --target tui`).
    #[arg(long, conflicts_with_all = ["mobile", "android", "apk"])]
    tui: bool,
    /// Run with live reload on a connected Android device (`nsh run sandbox/Sandbox.tsx --target android`).
    #[arg(long, conflicts_with_all = ["mobile", "tui", "apk"])]
    android: bool,
    /// Package a standalone co-installable Android Sandbox APK (`io.github.dohex.openrose.sandbox`).
    #[arg(long, conflicts_with_all = ["mobile", "tui", "android"])]
    apk: bool,
    /// With `--apk`, build the APK without installing and launching it.
    #[arg(long, requires = "apk")]
    no_run: bool,
    /// Extra flags forwarded verbatim to `nsh run` or `nsh package`.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, value_name = "NSH_FLAG")]
    nsh_args: Vec<String>,
}

impl SandboxArgs {
    fn mode(&self) -> tasks::SandboxMode {
        if self.mobile {
            tasks::SandboxMode::Mobile
        } else if self.tui {
            tasks::SandboxMode::Tui
        } else if self.android {
            tasks::SandboxMode::Android
        } else if self.apk {
            tasks::SandboxMode::Apk { run: !self.no_run }
        } else {
            tasks::SandboxMode::Desktop
        }
    }
}

#[derive(Args)]
struct CheckArgs {
    /// Run only the fast checks (comment ratchet, case-collision check, rustfmt).
    #[arg(long, conflicts_with_all = ["rust", "app"])]
    fast: bool,
    /// Run only the Rust checks (clippy across every target and Rust tests).
    #[arg(long, conflicts_with_all = ["fast", "app"])]
    rust: bool,
    /// Run only the TSX app checks (`nsh check`, `nsh test`, `nsh build --release`).
    #[arg(long, conflicts_with_all = ["fast", "rust"])]
    app: bool,
}

impl CheckArgs {
    fn scope(&self) -> tasks::CheckScope {
        if self.fast {
            tasks::CheckScope::Fast
        } else if self.rust {
            tasks::CheckScope::Rust
        } else if self.app {
            tasks::CheckScope::App
        } else {
            tasks::CheckScope::All
        }
    }
}

#[derive(Args)]
struct SourceArgs {
    /// Path to the `rose_reverse` research repository (defaults to sibling `../rose_reverse`).
    #[arg(long, env = "ROSE_REVERSE_DIR", value_name = "PATH", value_hint = ValueHint::DirPath)]
    source: Option<PathBuf>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask sits in the repository");
    match cli.cmd {
        Cmd::GenModels(args) => codegen::gen_models(root, &resolve_source(root, args.source)),
        Cmd::Android { dev, nsh_args } => tasks::android(root, dev, nsh_args),
        Cmd::Sandbox(args) => tasks::sandbox(root, args.mode(), args.nsh_args),
        Cmd::Check(args) => tasks::check(root, args.scope()),
        Cmd::Comments { update, list } => comments::run(
            root,
            match (update, list) {
                (true, _) => comments::Mode::Update,
                (_, true) => comments::Mode::List,
                _ => comments::Mode::Check,
            },
        ),
        Cmd::Completions { shell, bin_name } => {
            let mut cmd = Cli::command();
            clap_complete::generate(shell, &mut cmd, bin_name, &mut io::stdout());
            Ok(())
        }
    }
}

fn resolve_source(root: &Path, explicit: Option<PathBuf>) -> PathBuf {
    explicit.unwrap_or_else(|| {
        root.parent()
            .map_or_else(|| root.join("../rose_reverse"), |parent| parent.join("rose_reverse"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn android_forwards_nsh_flags_without_separator() {
        let cli =
            Cli::try_parse_from(["cargo-xtask", "android", "--abi", "arm64-v8a", "--run"]).unwrap();
        match cli.cmd {
            Cmd::Android { dev, nsh_args } => {
                assert!(!dev);
                assert_eq!(nsh_args, vec!["--abi", "arm64-v8a", "--run"]);
            }
            _ => panic!("expected Android subcommand"),
        }
    }

    #[test]
    fn android_dev_flag_parses_and_forwards_remaining_flags() {
        let cli = Cli::try_parse_from(["cargo-xtask", "android", "--dev", "--run"]).unwrap();
        match cli.cmd {
            Cmd::Android { dev, nsh_args } => {
                assert!(dev);
                assert_eq!(nsh_args, vec!["--run"]);
            }
            _ => panic!("expected Android subcommand"),
        }
    }

    #[test]
    fn android_forwards_help_after_double_dash() {
        let cli = Cli::try_parse_from(["cargo-xtask", "android", "--", "--help"]).unwrap();
        match cli.cmd {
            Cmd::Android { dev, nsh_args } => {
                assert!(!dev);
                assert_eq!(nsh_args, vec!["--help"]);
            }
            _ => panic!("expected Android subcommand"),
        }
    }

    #[test]
    fn gen_models_accepts_equals_source_and_fallback() {
        let cli = Cli::try_parse_from(["cargo-xtask", "gen-models", "--source=/tmp/rev"]).unwrap();
        match cli.cmd {
            Cmd::GenModels(args) => assert_eq!(args.source, Some(PathBuf::from("/tmp/rev"))),
            _ => panic!("expected GenModels subcommand"),
        }
        let fallback = resolve_source(Path::new("/work/OpenRose"), None);
        assert_eq!(fallback, PathBuf::from("/work/rose_reverse"));
    }

    #[test]
    fn check_rejects_extra_args() {
        assert!(Cli::try_parse_from(["cargo-xtask", "check", "--bogus"]).is_err());
        assert!(Cli::try_parse_from(["cargo-xtask", "check", "--fast", "--rust"]).is_err());
        let cli = Cli::try_parse_from(["cargo-xtask", "check", "--rust"]).unwrap();
        match cli.cmd {
            Cmd::Check(args) => assert_eq!(args.scope(), tasks::CheckScope::Rust),
            _ => panic!("expected Check subcommand"),
        }
    }

    #[test]
    fn completions_generates_zsh_for_cargo_xtask() {
        let mut cmd = Cli::command();
        let mut out = Vec::new();
        clap_complete::generate(Shell::Zsh, &mut cmd, "cargo-xtask", &mut out);
        let script = String::from_utf8(out).unwrap();
        assert!(script.contains("#compdef cargo-xtask"));
        assert!(script.contains("gen-models"));
        assert!(script.contains("sandbox"));
        assert!(script.contains("completions"));
    }

    #[test]
    fn sandbox_defaults_to_desktop_and_forwards_flags() {
        let cli = Cli::try_parse_from(["cargo-xtask", "sandbox", "--fps", "--trace"]).unwrap();
        match cli.cmd {
            Cmd::Sandbox(args) => {
                assert_eq!(args.mode(), tasks::SandboxMode::Desktop);
                assert_eq!(args.nsh_args, vec!["--fps", "--trace"]);
            }
            _ => panic!("expected Sandbox subcommand"),
        }
    }

    #[test]
    fn sandbox_modes_are_mutually_exclusive_and_no_run_requires_apk() {
        assert!(Cli::try_parse_from(["cargo-xtask", "sandbox", "--mobile", "--android"]).is_err());
        assert!(Cli::try_parse_from(["cargo-xtask", "sandbox", "--no-run"]).is_err());
        let cli = Cli::try_parse_from([
            "cargo-xtask",
            "sandbox",
            "--apk",
            "--no-run",
            "--device",
            "emulator-5554",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Sandbox(args) => {
                assert_eq!(args.mode(), tasks::SandboxMode::Apk { run: false });
                assert_eq!(args.nsh_args, vec!["--device", "emulator-5554"]);
            }
            _ => panic!("expected Sandbox subcommand"),
        }
    }
}

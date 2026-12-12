//! Repository automation (`cargo xtask <command>`).
//!
//! ```text
//! cargo xtask gen-registry   [--source <rose_reverse>]
//! cargo xtask android        [<nsh package flags>]
//! cargo xtask check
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
    /// Rewrite crates/rose-registry/src/generated.rs and fixtures/models.toml from the
    /// research repository.
    GenRegistry(SourceArgs),
    /// Build rose-host with Gradle, then package the Android APK with `nsh package`.
    Android {
        /// Extra flags forwarded verbatim to `nsh package --target android`.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, value_name = "NSH_FLAG")]
        nsh_args: Vec<String>,
    },
    /// Check the comment ratchet and formatting, then run clippy and tests for the
    /// workspace, app/ext/openrose (host + Android), and the TSX app.
    Check,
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
        Cmd::GenRegistry(args) => codegen::gen_registry(root, &resolve_source(root, args.source)),
        Cmd::Android { nsh_args } => tasks::android(root, nsh_args),
        Cmd::Check => tasks::check(root),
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
            Cmd::Android { nsh_args } => {
                assert_eq!(nsh_args, vec!["--abi", "arm64-v8a", "--run"]);
            }
            _ => panic!("expected Android subcommand"),
        }
    }

    #[test]
    fn android_forwards_help_after_double_dash() {
        let cli = Cli::try_parse_from(["cargo-xtask", "android", "--", "--help"]).unwrap();
        match cli.cmd {
            Cmd::Android { nsh_args } => assert_eq!(nsh_args, vec!["--help"]),
            _ => panic!("expected Android subcommand"),
        }
    }

    #[test]
    fn gen_registry_accepts_equals_source_and_fallback() {
        let cli =
            Cli::try_parse_from(["cargo-xtask", "gen-registry", "--source=/tmp/rev"]).unwrap();
        match cli.cmd {
            Cmd::GenRegistry(args) => assert_eq!(args.source, Some(PathBuf::from("/tmp/rev"))),
            _ => panic!("expected GenRegistry subcommand"),
        }
        let fallback = resolve_source(Path::new("/work/OpenRose"), None);
        assert_eq!(fallback, PathBuf::from("/work/rose_reverse"));
    }

    #[test]
    fn check_rejects_extra_args() {
        assert!(Cli::try_parse_from(["cargo-xtask", "check", "--bogus"]).is_err());
    }

    #[test]
    fn completions_generates_zsh_for_cargo_xtask() {
        let mut cmd = Cli::command();
        let mut out = Vec::new();
        clap_complete::generate(Shell::Zsh, &mut cmd, "cargo-xtask", &mut out);
        let script = String::from_utf8(out).unwrap();
        assert!(script.contains("#compdef cargo-xtask"));
        assert!(script.contains("gen-registry"));
        assert!(script.contains("completions"));
    }
}

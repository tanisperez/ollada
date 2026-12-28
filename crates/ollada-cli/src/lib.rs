//! The command line of Ollada: the commands that run in the terminal and exit instead of opening
//! the window. No `gpui`, so everything is unit tested without a window.
//!
//! [`start`] reads every argument: `-h`/`--help` and `-V`/`--version` print and exit, an unknown
//! option is a usage error, and everything else is something to open (after `--`, even what starts
//! with a dash).

pub mod info;

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;
use std::sync::LazyLock;

use telaio_app::AppIdentity;

pub use info::Info;

/// Who Ollada is, for every piece of `telaio-app`.
pub const IDENTITY: AppIdentity = AppIdentity {
    name: "Ollada",
    slug: "ollada",
    app_id: "codes.tanis.ollada",
    version: env!("CARGO_PKG_VERSION"),
    env_prefix: "OLLADA",
    repository: "https://github.com/tanisperez/ollada",
};

/// The short git commit this build was made from, captured by `build.rs` (or taken from the
/// `OLLADA_COMMIT` environment variable at build time). `None` outside a repository.
pub const COMMIT: Option<&str> = option_env!("OLLADA_COMMIT");

/// The suffix of the versions between two releases, whose builds show their commit.
const DEV_SUFFIX: &str = "-dev";

/// The version as shown to people: `0.4.0-dev (4e74e2d)` for a development build with a known
/// commit, the bare version otherwise.
pub fn format_version_label(version: &str, commit: Option<&str>) -> String {
    match commit {
        Some(commit) if version.ends_with(DEV_SUFFIX) => format!("{version} ({commit})"),
        _ => version.to_string(),
    }
}

/// [`format_version_label`] of this build.
pub fn version_label() -> &'static str {
    static LABEL: LazyLock<&'static str> = LazyLock::new(|| {
        let label = format_version_label(IDENTITY.version, COMMIT);
        // `AppIdentity` wants a `&'static str`: leaked once, for the life of the process.
        Box::leak(label.into_boxed_str())
    });
    *LABEL
}

/// [`IDENTITY`] with the version label, for what only displays the version.
pub fn display_identity() -> AppIdentity {
    AppIdentity {
        version: version_label(),
        ..IDENTITY
    }
}

/// A command that runs without opening the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `-h`/`--help` and `-V`/`--version`.
    Info(Info),
    /// An option Ollada does not know: a usage error.
    Unknown(String),
}

impl Command {
    /// The command asked by one argument, or `None` when it is something to open.
    pub fn parse(arg: &str) -> Option<Self> {
        if let Some(info) = Info::parse(arg) {
            return Some(Command::Info(info));
        }
        // A lone `-` is a file name, as for most tools.
        (arg.starts_with('-') && arg != "-").then(|| Command::Unknown(arg.to_string()))
    }

    /// Runs the command and returns the process exit code.
    pub fn run(self) -> ExitCode {
        let code = match self {
            Command::Info(info) => info.run(),
            Command::Unknown(option) => {
                let _ = std::io::stderr().write_all(unknown_option(&option).as_bytes());
                telaio_app::cli::EXIT_USAGE
            }
        };
        ExitCode::from(code)
    }
}

/// The message of an unknown option, on stderr.
fn unknown_option(option: &str) -> String {
    format!("error: unknown option '{option}'\nRun 'ollada --help' to see the options.\n")
}

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    /// Print something and exit.
    Command(Command),
    /// Open the window with these paths.
    Open(Vec<OsString>),
}

/// Reads the arguments (without the program name). The first command found wins; `--` ends the
/// options, so `ollada -- -photo.jpg` opens a file named `-photo.jpg`.
pub fn parse_args(args: impl IntoIterator<Item = OsString>) -> Launch {
    let mut paths = Vec::new();
    let mut options = true;
    for arg in args {
        if options {
            if arg == "--" {
                options = false;
                continue;
            }
            if let Some(command) = arg.to_str().and_then(Command::parse) {
                return Launch::Command(command);
            }
        }
        paths.push(arg);
    }
    Launch::Open(paths)
}

/// Handles the command line before anything else is set up: runs a command and returns its exit
/// code as the error, or returns what the app opens.
pub fn start(args: impl IntoIterator<Item = OsString>) -> Result<Vec<OsString>, ExitCode> {
    match parse_args(args) {
        Launch::Open(paths) => Ok(paths),
        Launch::Command(command) => Err(command.run()),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn only_a_development_build_shows_its_commit() {
        let label = |version| format_version_label(version, Some("4e74e2d"));
        assert_eq!(label("0.4.0-dev"), "0.4.0-dev (4e74e2d)");
        assert_eq!(label("0.4.0"), "0.4.0");
        assert_eq!(format_version_label("0.4.0-dev", None), "0.4.0-dev");
        assert!(version_label().starts_with(IDENTITY.version));
    }

    #[test]
    fn paths_in_order_and_commands_anywhere() {
        let open = |list: &[&str]| Launch::Open(args(list));
        assert_eq!(parse_args(args(&[])), open(&[]));
        assert_eq!(parse_args(args(&["a.jpg", "-"])), open(&["a.jpg", "-"]));
        assert_eq!(parse_args(args(&["--", "-h"])), open(&["-h"]));
        assert_eq!(
            parse_args(args(&["a.jpg", "--version"])),
            Launch::Command(Command::Info(Info::Version))
        );
        assert_eq!(
            parse_args(args(&["--foo"])),
            Launch::Command(Command::Unknown("--foo".to_string()))
        );
        assert!(unknown_option("--foo").contains("ollada --help"));
    }
}

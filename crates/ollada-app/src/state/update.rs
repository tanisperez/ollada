//! The in-app updater, as Postino's: Ollada's [`SETUP`] for telaio-app's `Updater`, which runs
//! the checks, the downloads and the installs (`views/update.rs` holds the glue).
//!
//! The feature exists only in builds made with `OLLADA_UPDATER=github` (the release CI sets it for
//! Windows and Linux) on a platform `telaio-update` knows. On Linux, a copy the install script
//! installed in a prefix the user can write (`~/.local` by default) downloads and installs updates
//! like Windows. The others (the tarball, the script under `/usr/local`) only announce them.

use ollada_cli::IDENTITY;
use telaio_app::update::UpdaterSetup;
use telaio_update::UpdaterConfig;

/// Ollada's updater: releases of `tanisperez/ollada`, `OLLADA_UPDATE_URL` to test an update between
/// pre-releases (`docs/releasing.md`).
pub const UPDATER: UpdaterConfig = UpdaterConfig {
    owner: "tanisperez",
    repo: "ollada",
    app_name: IDENTITY.name,
    dir_name: IDENTITY.slug,
    url_env: "OLLADA_UPDATE_URL",
    version: env!("CARGO_PKG_VERSION"),
};

/// The command that installs Ollada on Linux and, run again, updates it.
pub const INSTALL_COMMAND: &str = "curl -fsSL https://ollada.tanis.codes/install.sh | bash";

/// What Ollada tells telaio-app's `Updater`.
pub static SETUP: UpdaterSetup = UpdaterSetup {
    config: UPDATER,
    build_flag: option_env!("OLLADA_UPDATER"),
    install_command: INSTALL_COMMAND,
};

#[cfg(test)]
mod tests {
    use super::*;

    /// The updater looks for `share/<dir_name>/installed-files`, which the install script writes.
    #[test]
    fn the_install_script_uses_the_folder_the_updater_looks_in() {
        let script = include_str!("../../../../site/install.sh");
        let name = script.lines().find_map(|line| line.strip_prefix("name="));
        assert_eq!(name, Some(UPDATER.dir_name));
        assert!(script.contains("$prefix/share/$name/installed-files"));
    }
}

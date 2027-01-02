//! The size of the window, remembered in `<config dir>/ollada/window.toml`. The position is left to
//! the window manager (Wayland does not allow choosing it). Errors are only logged.

use std::fs;
use std::path::Path;

use telaio_app::window::SavedSize;

use super::config::config_dir;

const WINDOW_FILE: &str = "window.toml";

/// Loads the saved window, `None` the first time or when the file is unreadable.
pub fn load() -> Option<SavedSize> {
    read(&config_dir()?)
}

/// Saves the window, when it closes.
pub fn save(state: &SavedSize) {
    if let Some(base) = config_dir() {
        write(&base, state);
    }
}

fn read(base: &Path) -> Option<SavedSize> {
    let content = fs::read_to_string(base.join(WINDOW_FILE)).ok()?;
    toml::from_str::<SavedSize>(&content)
        .map_err(|error| log::warn!("ignoring {WINDOW_FILE}: {error}"))
        .ok()
        .filter(|state| state.is_usable())
}

fn write(base: &Path, state: &SavedSize) {
    let result = toml::to_string(state)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            fs::create_dir_all(base).map_err(|error| error.to_string())?;
            fs::write(base.join(WINDOW_FILE), text).map_err(|error| error.to_string())
        });
    if let Err(error) = result {
        log::warn!("cannot save {WINDOW_FILE}: {error}");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn state(width: f32, height: f32) -> SavedSize {
        SavedSize {
            width,
            height,
            maximized: false,
        }
    }

    #[test]
    fn round_trip_through_the_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path()), None);
        write(dir.path(), &state(1100.5, 700.0));
        assert_eq!(read(dir.path()), Some(state(1100.5, 700.0)));
        write(dir.path(), &state(-16.0, -8.0));
        assert_eq!(read(dir.path()), None, "a minimized window");
    }
}

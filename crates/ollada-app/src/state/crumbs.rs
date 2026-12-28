//! The path of a folder as the buttons of the status bar.

use std::path::{Path, PathBuf};

/// How many parts show. The ones in the middle go first.
const MAX: usize = 5;

/// One part of the path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crumb {
    pub name: String,
    pub path: PathBuf,
    pub home: bool,
    /// Whether some parts before it do not show.
    pub after_gap: bool,
}

/// The parts of `folder`, from the home folder when it is inside.
pub fn crumbs(folder: &Path, home: Option<&Path>) -> Vec<Crumb> {
    let home = home.filter(|home| folder.starts_with(home));
    let mut parts: Vec<Crumb> = folder
        .ancestors()
        .take_while(|path| home.is_none_or(|home| path.starts_with(home)))
        .filter(|path| !path.as_os_str().is_empty())
        .map(|path| Crumb {
            name: name_of(path),
            path: path.to_path_buf(),
            home: home == Some(path),
            after_gap: false,
        })
        .collect();
    parts.reverse();
    if parts.len() > MAX {
        // The first one stays: it says where this is.
        parts.drain(1..=parts.len() - MAX);
        parts[1].after_gap = true;
    }
    parts
}

/// The last part of a path, or the whole of a root (`/`, `C:\`).
pub fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// `~/Pictures` for a path inside the home folder.
pub fn short(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(inside) if inside.as_os_str().is_empty() => "~".into(),
        Some(inside) => Path::new("~").join(inside).display().to_string(),
        None => path.display().to_string(),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn names(folder: &str) -> Vec<String> {
        crumbs(Path::new(folder), Some(Path::new("/home/ana")))
            .into_iter()
            .map(|crumb| crumb.name)
            .collect()
    }

    #[test]
    fn the_path_starts_at_the_home_folder() {
        assert_eq!(
            names("/home/ana/Pictures/Coast"),
            ["ana", "Pictures", "Coast"]
        );
        assert_eq!(names("/media/usb"), ["/", "media", "usb"]);
        assert_eq!(names("/a/b/c/d/e/f"), ["/", "c", "d", "e", "f"]);
        assert_eq!(names("/home/anabel"), ["/", "home", "anabel"]);
    }

    #[test]
    fn a_path_is_shortened() {
        let home = Some(Path::new("/home/ana"));
        assert_eq!(short(Path::new("/home/ana/Pictures"), home), "~/Pictures");
        assert_eq!(short(Path::new("/home/ana"), home), "~");
        assert_eq!(short(Path::new("/media"), home), "/media");
    }
}

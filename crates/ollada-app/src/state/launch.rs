//! What the command line, a dialog or a drop asks to open.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// Something to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// An image, with the others of its folder.
    Image(PathBuf),
    /// Several images, only them.
    Images(Vec<PathBuf>),
    Folder(PathBuf),
}

/// Reads paths, the relative ones from `current`. The first folder wins over the images. What does
/// not exist opens as an image, and its place on screen says so.
pub fn target(paths: &[PathBuf], current: &Path) -> Option<Target> {
    let mut paths: Vec<PathBuf> = paths
        .iter()
        .map(|path| without_dots(&current.join(path)))
        .collect();
    if let Some(folder) = paths.iter().find(|path| path.is_dir()) {
        return Some(Target::Folder(folder.clone()));
    }
    match paths.len() {
        0 => None,
        1 => paths.pop().map(Target::Image),
        _ => Some(Target::Images(paths)),
    }
}

/// The paths of the arguments. Other applications may pass `file:///home/ana/My%20photo.jpg`.
pub fn paths(arguments: &[OsString]) -> Vec<PathBuf> {
    arguments
        .iter()
        .map(
            |argument| match argument.to_string_lossy().strip_prefix("file://") {
                Some(url) => from_url(url),
                None => PathBuf::from(argument),
            },
        )
        .collect()
}

/// The path of a file URL without `file://`. Its host, if any, is this computer.
fn from_url(url: &str) -> PathBuf {
    let path = url.find('/').map_or("/", |slash| &url[slash..]);
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [first, tail @ ..] = rest {
        let code = (*first == b'%')
            .then(|| std::str::from_utf8(tail.get(..2)?).ok())
            .flatten()
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = match code {
            Some(_) => &tail[2..],
            None => tail,
        };
    }
    let decoded = String::from_utf8_lossy(&bytes).into_owned();
    #[cfg(windows)]
    let decoded = decoded.trim_start_matches('/').replace('/', "\\");
    PathBuf::from(decoded)
}

/// Takes out `.` and `..` without following links, so `ollada .` has a name to show.
fn without_dots(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            part => clean.push(part),
        }
    }
    clean
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn images_folders_and_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        let open = |list: &[&str]| {
            let list: Vec<PathBuf> = list.iter().map(PathBuf::from).collect();
            target(&list, dir.path())
        };
        let at = |name: &str| dir.path().join(name);
        assert_eq!(open(&[]), None);
        assert_eq!(open(&["."]), Some(Target::Folder(dir.path().into())));
        assert_eq!(open(&["x/../a.png"]), Some(Target::Image(at("a.png"))));
        assert_eq!(
            open(&["a.png", "b.png"]),
            Some(Target::Images(vec![at("a.png"), at("b.png")]))
        );
        assert_eq!(
            open(&["a.png", "."]),
            Some(Target::Folder(dir.path().into()))
        );
    }

    #[test]
    fn a_file_address_is_a_path() {
        let read = |text: &str| paths(&[text.into()]).remove(0);
        assert_eq!(
            read("file:///a/My%20photo.jpg"),
            Path::new("/a/My photo.jpg")
        );
        assert_eq!(
            read("file://localhost/a/100%.jpg"),
            Path::new("/a/100%.jpg")
        );
        assert_eq!(read("a.jpg"), Path::new("a.jpg"));
    }
}

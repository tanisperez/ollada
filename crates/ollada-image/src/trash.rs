//! The system trash. Nothing is ever deleted for good.

use std::path::{Path, PathBuf};

/// The trash refused something, with its own explanation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct TrashError(String);

impl From<trash::Error> for TrashError {
    fn from(error: trash::Error) -> Self {
        TrashError(error.to_string())
    }
}

/// Moves each file to the trash and returns the ones that could not go, with the reason.
pub fn send(paths: &[PathBuf]) -> Vec<(PathBuf, TrashError)> {
    paths
        .iter()
        .filter_map(|path| trash::delete(path).err().map(|e| (path.clone(), e.into())))
        .collect()
}

/// Puts files back where they were: for each one, the last that was deleted from there. It
/// overwrites nothing, and fails when a place is taken.
#[cfg(any(windows, target_os = "linux"))]
pub fn restore(paths: &[PathBuf]) -> Result<(), TrashError> {
    let items = trash::os_limited::list()?;
    let found = paths
        .iter()
        .filter_map(|path| {
            newest(items.iter(), path, |item| {
                (item.original_path(), item.time_deleted)
            })
        })
        .cloned()
        .collect::<Vec<_>>();
    if found.len() < paths.len() {
        return Err(TrashError("the file is no longer in the trash".into()));
    }
    Ok(trash::os_limited::restore_all(found)?)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn restore(_: &[PathBuf]) -> Result<(), TrashError> {
    Err(TrashError("this system cannot restore files".into()))
}

/// The last of `items` deleted from `path`.
#[cfg(any(windows, target_os = "linux"))]
fn newest<'a, T>(
    items: impl Iterator<Item = &'a T>,
    path: &Path,
    place: impl Fn(&T) -> (PathBuf, i64),
) -> Option<&'a T> {
    items
        .filter(|item| place(item).0 == path)
        .max_by_key(|item| place(item).1)
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;

    /// The real trash is never touched in a test.
    #[test]
    fn the_last_one_deleted_comes_back() {
        let items = [("/a", 1), ("/a", 5), ("/a", 3), ("/b", 9)];
        let place = |item: &(&str, i64)| (PathBuf::from(item.0), item.1);
        let found = newest(items.iter(), Path::new("/a"), place);
        assert_eq!(found, Some(&("/a", 5)));
        assert_eq!(newest(items.iter(), Path::new("/c"), place), None);
    }
}

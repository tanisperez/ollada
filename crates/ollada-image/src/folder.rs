//! Reading a folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ollada_core::{Format, Item};

/// A folder inside the one on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    pub name: String,
    /// The images right inside it.
    pub images: usize,
}

/// What a folder has for Ollada.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contents {
    pub images: Vec<Item>,
    pub folders: Vec<Folder>,
}

/// The images of `folder`, in no order, and the folders inside it that have some, by name. What is
/// hidden does not show.
pub fn read(folder: &Path) -> io::Result<Contents> {
    let mut contents = Contents::default();
    for entry in fs::read_dir(folder)?.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if Format::of(&path).is_some() {
            contents.images.extend(item(&path).ok());
        } else if path.is_dir() {
            let images = count(&path);
            if images > 0 {
                contents.folders.push(Folder { path, name, images });
            }
        }
    }
    contents
        .folders
        .sort_by(|a, b| ollada_core::gallery::natural(&a.name, &b.name));
    Ok(contents)
}

/// One image file, following a link.
pub fn item(path: &Path) -> io::Result<Item> {
    let data = fs::metadata(path)?;
    if !data.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(Item {
        path: path.to_path_buf(),
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        bytes: data.len(),
        modified: data.modified().ok(),
    })
}

fn count(folder: &Path) -> usize {
    fs::read_dir(folder).map_or(0, |entries| {
        entries
            .flatten()
            .filter(|entry| Format::of(&entry.path()).is_some())
            .count()
    })
}

/// Gives an image another name in its folder. It never overwrites.
pub fn rename(path: &Path, name: &str) -> io::Result<PathBuf> {
    let valid = !name.trim().is_empty()
        && !matches!(name, "." | "..")
        && !name.contains(|letter: char| {
            letter == '/'
                || letter.is_control()
                || (cfg!(windows) && r#"\:*?"<>|"#.contains(letter))
        });
    if !valid {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let target = path.with_file_name(name);
    if target == path {
        return Ok(target);
    }
    if fs::symlink_metadata(&target).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(path, &target)?;
    Ok(target)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn only_images_and_the_folders_with_some() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        for folder in ["Drone", "Documents", ".cache"] {
            fs::create_dir(at(folder)).unwrap();
        }
        for file in [
            "b.JPG",
            "a.txt",
            ".hidden.png",
            "Drone/1.png",
            ".cache/1.png",
        ] {
            fs::write(at(file), "12345").unwrap();
        }
        let contents = read(dir.path()).unwrap();
        assert_eq!(contents.images.len(), 1);
        assert_eq!(contents.images[0].name, "b.JPG");
        assert_eq!(contents.images[0].bytes, 5);
        let folders: Vec<_> = contents
            .folders
            .iter()
            .map(|folder| (folder.name.as_str(), folder.images))
            .collect();
        assert_eq!(folders, [("Drone", 1)]);
    }

    #[test]
    fn a_rename_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.png"), dir.path().join("b.png"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let kind = |name: &str| rename(&a, name).unwrap_err().kind();
        assert_eq!(kind("b.png"), io::ErrorKind::AlreadyExists);
        assert_eq!(kind("../c.png"), io::ErrorKind::InvalidInput);
        assert_eq!(kind(" "), io::ErrorKind::InvalidInput);
        assert_eq!(rename(&a, "c.png").unwrap(), dir.path().join("c.png"));
        assert_eq!(fs::read_to_string(b).unwrap(), "b");
    }
}

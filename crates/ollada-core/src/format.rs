//! The types of image Ollada opens, told by the extension of the file.

use std::path::Path;

/// A type of image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Jpeg,
    Png,
    Gif,
    WebP,
    Svg,
    Tiff,
    Bmp,
    Ico,
}

impl Format {
    /// In the order of the settings.
    pub const ALL: [Format; 8] = [
        Format::Jpeg,
        Format::Png,
        Format::Gif,
        Format::WebP,
        Format::Svg,
        Format::Tiff,
        Format::Bmp,
        Format::Ico,
    ];

    /// The type of a file by its extension, `None` when it is not an image Ollada opens.
    pub fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|format| format.extensions().contains(&extension.as_str()))
    }

    /// Its extensions in lowercase, the usual one first.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Format::Jpeg => &["jpg", "jpeg", "jpe", "jfif"],
            Format::Png => &["png", "apng"],
            Format::Gif => &["gif"],
            Format::WebP => &["webp"],
            Format::Svg => &["svg", "svgz"],
            Format::Tiff => &["tif", "tiff"],
            Format::Bmp => &["bmp", "dib"],
            Format::Ico => &["ico"],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Format::Jpeg => "JPEG",
            Format::Png => "PNG",
            Format::Gif => "GIF",
            Format::WebP => "WebP",
            Format::Svg => "SVG",
            Format::Tiff => "TIFF",
            Format::Bmp => "BMP",
            Format::Ico => "ICO",
        }
    }

    /// Whether an edited image can be written in this format without losing what makes it special:
    /// the frames of a GIF, the sizes of an ICO or the shapes of an SVG.
    pub fn writable(self) -> bool {
        matches!(
            self,
            Format::Jpeg | Format::Png | Format::WebP | Format::Tiff | Format::Bmp
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_tells_the_format() {
        assert_eq!(Format::of(Path::new("/a/B.JPG")), Some(Format::Jpeg));
        assert_eq!(Format::of(Path::new("drawing.svg")), Some(Format::Svg));
        assert_eq!(Format::of(Path::new("notes.txt")), None);
        assert_eq!(Format::of(Path::new("png")), None);
    }

    /// The packages register the images Ollada opens by hand, in their own formats.
    #[test]
    fn the_windows_installer_registers_every_extension() {
        let script = include_str!("../../../packaging/windows/ollada.iss");
        let mut registered: Vec<&str> = script
            .lines()
            .filter_map(|line| {
                line.split_once("Software\\Classes\\.")?
                    .1
                    .split('\\')
                    .next()
            })
            .collect();
        let mut expected = Format::ALL.map(Format::extensions).concat();
        registered.sort_unstable();
        expected.sort_unstable();
        assert_eq!(registered, expected);
    }
}

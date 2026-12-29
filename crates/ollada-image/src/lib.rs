//! What Ollada does with the files, without gpui. Everything here blocks: the app calls it from a
//! background thread.
//!
//! - `cache`: the thumbnails on disk that the applications of a Linux desktop share.
//! - [`clipboard`]: copying an image or its files.
//! - [`folder`]: the images and the folders inside a folder.
//! - [`cut`]: the pieces of an image for the graphics card.
//! - [`decode`]: the pixels of an image, turned as the camera was held and in the colors of the
//!   screen.
//! - [`info`]: the camera data and the color profile.
//! - [`save`]: writing the changes without ever leaving a file half written.
//! - [`trash`]: the system trash and taking a file back from it.

#[cfg(target_os = "linux")]
mod cache;
pub mod clipboard;
pub mod cut;
pub mod decode;
mod exif_edit;
pub mod folder;
pub mod info;
pub mod save;
pub mod trash;

pub use decode::{Frame, Loaded, Want, load};
pub use folder::Folder;
pub use info::Info;

/// The pixels of an image: red, green, blue and alpha.
pub type Pixels = image::RgbaImage;

/// An image that would need more memory than this is not read.
const MAX_MEMORY: u64 = 1536 * 1024 * 1024;

/// The picture of an image at most `side` pixels wide and high. On Linux it comes from the
/// thumbnails of the desktop, or goes there the first time. Only an image as it is in its file and in
/// the colors of the screen does: that is what the other applications expect to find.
pub fn thumbnail(
    path: &std::path::Path,
    side: u32,
    edit: &ollada_core::Edit,
    color: bool,
) -> Result<Loaded, ImageError> {
    #[cfg(target_os = "linux")]
    if edit.is_none()
        && color
        // A drawing says its size only once it is read.
        && ollada_core::Format::of(path) != Some(ollada_core::Format::Svg)
        && let Some(cache) = cache::Cache::of_user()
    {
        return cache.thumbnail(path, side);
    }
    decode::thumbnail(path, side, edit, color)
}

/// Why an image cannot be read or written.
#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    #[error("the file is not an image Ollada can read")]
    Unsupported,
    /// The file ends too early.
    #[error("the file is incomplete")]
    Incomplete,
    #[error("the image is too large")]
    TooLarge,
    #[error("{0}")]
    Damaged(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl From<image::ImageError> for ImageError {
    fn from(error: image::ImageError) -> Self {
        match error {
            image::ImageError::IoError(error)
                if error.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                ImageError::Incomplete
            }
            image::ImageError::IoError(error) => ImageError::Io(error),
            image::ImageError::Unsupported(_) => ImageError::Unsupported,
            image::ImageError::Limits(_) => ImageError::TooLarge,
            error => ImageError::Damaged(error.to_string()),
        }
    }
}

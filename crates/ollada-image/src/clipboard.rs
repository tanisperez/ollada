//! Copying an image, or its files, for the other applications. It can wait for the system, so it
//! goes in the background.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use arboard::{Clipboard, ImageData};

use crate::Pixels;

/// Kept while the app runs: on X11 and Wayland what was copied is served from this process.
static CLIPBOARD: Mutex<Option<Clipboard>> = Mutex::new(None);

fn with(run: impl FnOnce(&mut Clipboard) -> Result<(), arboard::Error>) -> bool {
    let mut clipboard = CLIPBOARD.lock().unwrap_or_else(PoisonError::into_inner);
    let result = match &mut *clipboard {
        Some(clipboard) => run(clipboard),
        empty => Clipboard::new().and_then(|new| run(empty.insert(new))),
    };
    result
        .map_err(|error| log::warn!("nothing went to the clipboard: {error}"))
        .is_ok()
}

/// Copies the pixels. `false` when the system did not take them.
pub fn copy_pixels(pixels: &Pixels) -> bool {
    with(|clipboard| {
        clipboard.set_image(ImageData {
            width: pixels.width() as usize,
            height: pixels.height() as usize,
            bytes: Cow::Borrowed(pixels.as_raw()),
        })
    })
}

/// Copies files, for a file manager to paste.
pub fn copy_files(paths: &[PathBuf]) -> bool {
    with(|clipboard| clipboard.set().file_list(paths))
}

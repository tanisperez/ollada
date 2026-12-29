//! The colors of what is drawn over a photo, where no theme applies: they have to be read over any
//! picture, in the light themes too.

use gpui_kit::{Hsla, black, hsla, white};

/// What surrounds the image in full screen.
pub fn full_screen() -> Hsla {
    black()
}

/// The round buttons over the image.
pub fn button() -> Hsla {
    hsla(0.0, 0.0, 0.05, 0.62)
}

pub fn button_hover() -> Hsla {
    hsla(0.0, 0.0, 0.18, 0.8)
}

pub fn button_pressed() -> Hsla {
    hsla(0.0, 0.0, 0.28, 0.9)
}

pub fn text() -> Hsla {
    white()
}

/// The bar and the caption of the full screen, always dark.
pub fn controls() -> Hsla {
    hsla(0.0, 0.0, 0.118, 0.92)
}

pub fn controls_text() -> Hsla {
    hsla(0.0, 0.0, 0.93, 1.0)
}

pub fn controls_muted() -> Hsla {
    hsla(0.0, 0.0, 0.78, 1.0)
}

pub fn controls_line() -> Hsla {
    hsla(0.0, 0.0, 1.0, 0.12)
}

pub fn controls_hover() -> Hsla {
    hsla(0.0, 0.0, 1.0, 0.1)
}

pub fn controls_pressed() -> Hsla {
    hsla(0.0, 0.0, 1.0, 0.18)
}

/// The ring of an image that is being read, on the white of the settings or on black.
pub fn spinner(on_white: bool) -> Hsla {
    hsla(0.0, 0.0, if on_white { 0.4 } else { 0.64 }, 1.0)
}

/// What a crop leaves out.
pub fn cropped_out() -> Hsla {
    hsla(0.0, 0.0, 0.04, 0.66)
}

/// The frame of a crop.
pub fn frame() -> Hsla {
    white()
}

/// The thirds inside the frame.
pub fn thirds() -> Hsla {
    hsla(0.0, 0.0, 1.0, 0.45)
}

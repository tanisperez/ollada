//! Where everything goes in the strip of thumbnails. The view draws only the ones on screen.

use std::ops::Range;

use crate::theme::metrics::{FILM_CELL_WIDTH, FILM_GAP, FILM_PADDING};

const STEP: f32 = FILM_CELL_WIDTH + FILM_GAP;

/// The left side of an image in the strip.
pub fn place(index: usize) -> f32 {
    FILM_PADDING + index as f32 * STEP
}

pub fn width(count: usize) -> f32 {
    2.0 * FILM_PADDING + count as f32 * STEP - FILM_GAP
}

/// The images of a strip `room` wide scrolled by `offset`, with one more at each side.
pub fn on_screen(offset: f32, room: f32, count: usize) -> Range<usize> {
    // gpui takes away what passes the ends, but after the view has chosen what to draw.
    let offset = offset.clamp(0.0, (width(count) - room).max(0.0));
    let first = ((offset - FILM_PADDING) / STEP).floor().max(1.0) as usize - 1;
    let last = ((offset + room) / STEP).ceil().max(0.0) as usize + 1;
    first.min(count)..last.min(count)
}

/// The offset that leaves an image in the middle.
pub fn centered(index: usize, room: f32, count: usize) -> f32 {
    let middle = place(index) + FILM_CELL_WIDTH / 2.0;
    (middle - room / 2.0).clamp(0.0, (width(count) - room).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_images_on_screen_are_drawn() {
        assert_eq!(on_screen(0.0, 1200.0, 5), 0..5);
        let far = on_screen(9000.0, 1200.0, 100_000);
        assert!(far.len() < 17 && far.contains(&95), "{far:?}");
        assert_eq!(on_screen(0.0, 1200.0, 0), 0..0);
        assert!(
            on_screen(90_000.0, 1200.0, 100).contains(&99),
            "past the end"
        );
    }

    #[test]
    fn the_image_goes_to_the_middle_except_at_the_ends() {
        assert_eq!(centered(0, 1200.0, 100), 0.0);
        assert_eq!(centered(2, 1200.0, 3), 0.0, "everything fits");
        assert_eq!(centered(99, 1200.0, 100), width(100) - 1200.0);
        let offset = centered(50, 1200.0, 100);
        assert_eq!(place(50) + FILM_CELL_WIDTH / 2.0 - offset, 600.0);
    }
}

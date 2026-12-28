//! Which copy of an image to draw, and when to read a better one.

use ollada_image::Want;

/// A copy may be this much smaller than what is drawn: it does not show.
const TOLERANCE: f32 = 1.01;

/// The place of the copy to draw at `scale`: the smallest that has a pixel for each one of the
/// screen, or the largest there is. `widths` go from the largest, for an image `width` wide.
pub fn best(widths: impl Iterator<Item = u32>, width: u32, scale: f32) -> usize {
    let needed = width as f32 * scale;
    widths
        .enumerate()
        .take_while(|(index, copy)| *index == 0 || *copy as f32 * TOLERANCE >= needed)
        .map(|(index, _)| index)
        .last()
        .unwrap_or(0)
}

/// Whether a copy `copy` pixels wide is enough to draw an image `width` wide at `scale`.
pub fn enough(copy: u32, width: u32, scale: f32) -> bool {
    copy as f32 * TOLERANCE >= width as f32 * scale
}

/// What to read for `scale`. It grows by doubling, so that a drawing is not drawn again at every
/// step of the wheel.
pub fn wanted(scale: f32) -> Want {
    Want::Zoom(scale.max(1.0).log2().ceil().exp2())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_copy_that_is_enough() {
        let at = |scale| best([4000, 2000, 1000].into_iter(), 4000, scale);
        assert_eq!(at(1.0), 0);
        assert_eq!(at(0.5), 1);
        assert_eq!(at(0.51), 0);
        assert_eq!(at(0.3), 1);
        assert_eq!(at(0.01), 2);
        assert_eq!(at(8.0), 0, "nothing better");
    }

    #[test]
    fn a_reduced_copy_is_enough_until_the_zoom_passes_it() {
        assert!(enough(1000, 4000, 0.25));
        assert!(!enough(1000, 4000, 0.3));
        assert_eq!(wanted(0.3), Want::Zoom(1.0));
        assert_eq!(wanted(2.5), Want::Zoom(4.0));
    }
}

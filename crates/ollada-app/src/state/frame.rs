//! The frame of a crop on the screen, and what the pointer takes of it. Everything is in device
//! pixels.

use ollada_core::{Handle, Rect};

/// Left, top, width and height.
pub type Area = (f32, f32, f32, f32);

/// Where a part of an image of `size` shows, when the whole of it shows in `image`.
pub fn on_screen(part: Rect, size: (u32, u32), image: Area) -> Area {
    let (across, down) = scales(size, image);
    (
        image.0 + part.x as f32 * across,
        image.1 + part.y as f32 * down,
        part.width as f32 * across,
        part.height as f32 * down,
    )
}

/// A move of the pointer, in pixels of the image.
pub fn to_image(by: (f32, f32), size: (u32, u32), image: Area) -> (f64, f64) {
    let (across, down) = scales(size, image);
    (f64::from(by.0 / across), f64::from(by.1 / down))
}

fn scales(size: (u32, u32), image: Area) -> (f32, f32) {
    let scale = |shown: f32, size: u32| (shown / size.max(1) as f32).max(f32::MIN_POSITIVE);
    (scale(image.2, size.0), scale(image.3, size.1))
}

/// What of the frame is under the pointer: a corner, a side, the inside or nothing. `reach` is how
/// far from a side it still counts.
pub fn handle_at(frame: Area, at: (f32, f32), reach: f32) -> Option<Handle> {
    let axis = |at: f32, start: f32, size: f32| {
        // The nearest side wins in a tiny frame.
        let (from_start, from_end) = ((at - start).abs(), (at - start - size).abs());
        if from_start.min(from_end) <= reach {
            Some(if from_start < from_end { -1 } else { 1 })
        } else {
            (at > start && at < start + size).then_some(0)
        }
    };
    Some(Handle {
        x: axis(at.0, frame.0, frame.2)?,
        y: axis(at.1, frame.1, frame.3)?,
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_frame_follows_the_image() {
        let part = Rect {
            x: 100,
            y: 50,
            width: 200,
            height: 100,
        };
        let image = (10.0, 20.0, 200.0, 100.0);
        assert_eq!(
            on_screen(part, (400, 200), image),
            (60.0, 45.0, 100.0, 50.0)
        );
        assert_eq!(to_image((5.0, -5.0), (400, 200), image), (10.0, -10.0));
    }

    #[test]
    fn corners_sides_and_the_inside() {
        let at = |x, y| handle_at((100.0, 100.0, 200.0, 100.0), (x, y), 8.0);
        assert_eq!(at(97.0, 104.0), Some(Handle { x: -1, y: -1 }));
        assert_eq!(at(302.0, 150.0), Some(Handle { x: 1, y: 0 }));
        assert_eq!(at(200.0, 150.0), Some(Handle::MOVE));
        assert_eq!(at(200.0, 250.0), None);
        assert_eq!(at(80.0, 150.0), None);
    }
}

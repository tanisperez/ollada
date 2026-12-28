//! The frame of a crop, in pixels of the image.

/// A part of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn whole((width, height): (u32, u32)) -> Self {
        Rect {
            x: 0,
            y: 0,
            width,
            height,
        }
    }
}

/// The proportions of the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ratio {
    #[default]
    Free,
    /// The ones of the image.
    Original,
    Of(u32, u32),
}

impl Ratio {
    pub const ALL: [Ratio; 6] = [
        Ratio::Free,
        Ratio::Original,
        Ratio::Of(1, 1),
        Ratio::Of(4, 3),
        Ratio::Of(3, 2),
        Ratio::Of(16, 9),
    ];

    /// The width for each pixel of height, `None` when it is free. A portrait image takes the
    /// proportions upright.
    pub fn value(self, image: (u32, u32)) -> Option<f64> {
        match self {
            Ratio::Free => None,
            Ratio::Original => Some(f64::from(image.0) / f64::from(image.1.max(1))),
            Ratio::Of(across, down) => {
                let ratio = f64::from(across) / f64::from(down);
                Some(match image.0 >= image.1 {
                    true => ratio,
                    false => 1.0 / ratio,
                })
            }
        }
    }
}

/// What the pointer drags. `x` and `y` are -1 for the left or the top side, 1 for the right or the
/// bottom one and 0 for none; with both at 0 the frame moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle {
    pub x: i8,
    pub y: i8,
}

impl Handle {
    pub const MOVE: Handle = Handle { x: 0, y: 0 };
    /// The corners and the sides.
    pub const ALL: [Handle; 8] = [
        Handle { x: -1, y: -1 },
        Handle { x: 0, y: -1 },
        Handle { x: 1, y: -1 },
        Handle { x: -1, y: 0 },
        Handle { x: 1, y: 0 },
        Handle { x: -1, y: 1 },
        Handle { x: 0, y: 1 },
        Handle { x: 1, y: 1 },
    ];
}

/// The largest frame with these proportions, with the same middle as `frame`.
pub fn with_ratio(frame: Rect, ratio: Ratio, image: (u32, u32)) -> Rect {
    let Some(ratio) = ratio.value(image) else {
        return frame;
    };
    let (max_width, max_height) = (f64::from(image.0), f64::from(image.1));
    let width = max_width.min(max_height * ratio);
    sized(frame, width, width / ratio, image)
}

/// The frame with another size and the same middle, moved inside the image.
pub fn sized(frame: Rect, width: f64, height: f64, image: (u32, u32)) -> Rect {
    let middle = (
        f64::from(frame.x) + f64::from(frame.width) / 2.0,
        f64::from(frame.y) + f64::from(frame.height) / 2.0,
    );
    let axis = |middle: f64, size: f64, whole: u32| {
        let size = (size.round() as u32).clamp(1, whole.max(1));
        let start = (middle - f64::from(size) / 2.0).round().max(0.0) as u32;
        (start.min(whole - size.min(whole)), size)
    };
    let (x, width) = axis(middle.0, width, image.0);
    let (y, height) = axis(middle.1, height, image.1);
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// The frame after dragging `handle` by `by` pixels of the image from where `frame` was.
pub fn drag(
    frame: Rect,
    handle: Handle,
    by: (f64, f64),
    ratio: Option<f64>,
    image: (u32, u32),
) -> Rect {
    let (max_x, max_y) = (f64::from(image.0), f64::from(image.1));
    let (mut left, mut top) = (f64::from(frame.x), f64::from(frame.y));
    let (mut right, mut bottom) = (left + f64::from(frame.width), top + f64::from(frame.height));
    if handle == Handle::MOVE {
        let x = by.0.clamp(-left, max_x - right);
        let y = by.1.clamp(-top, max_y - bottom);
        return rounded(left + x, top + y, right + x, bottom + y, image);
    }
    // At least a pixel, on the side that does not move.
    match handle.x {
        -1 => left = (left + by.0).clamp(0.0, right - 1.0),
        1 => right = (right + by.0).clamp(left + 1.0, max_x),
        _ => {}
    }
    match handle.y {
        -1 => top = (top + by.1).clamp(0.0, bottom - 1.0),
        1 => bottom = (bottom + by.1).clamp(top + 1.0, max_y),
        _ => {}
    }
    if let Some(ratio) = ratio {
        let (width, height) = (right - left, bottom - top);
        // A side changes the other one, and a corner follows the longest drag.
        let wanted = match (handle.x, handle.y) {
            (0, _) => height * ratio,
            (_, 0) => width,
            _ => width.max(height * ratio),
        };
        let middle = ((left + right) / 2.0, (top + bottom) / 2.0);
        let room = |handle: i8, start: f64, middle: f64, end: f64, max: f64| match handle {
            -1 => end,
            1 => max - start,
            _ => 2.0 * middle.min(max - middle),
        };
        let width = wanted
            .min(room(handle.x, left, middle.0, right, max_x))
            .min(room(handle.y, top, middle.1, bottom, max_y) * ratio);
        let height = width / ratio;
        (left, right) = placed(handle.x, left, middle.0, right, width);
        (top, bottom) = placed(handle.y, top, middle.1, bottom, height);
    }
    rounded(left, top, right, bottom, image)
}

/// The start and the end of a side of `size`, from the one that does not move.
fn placed(handle: i8, start: f64, middle: f64, end: f64, size: f64) -> (f64, f64) {
    match handle {
        -1 => (end - size, end),
        1 => (start, start + size),
        _ => (middle - size / 2.0, middle + size / 2.0),
    }
}

fn rounded(left: f64, top: f64, right: f64, bottom: f64, image: (u32, u32)) -> Rect {
    let axis = |start: f64, end: f64, max: u32| {
        let start = (start.round().max(0.0) as u32).min(max.saturating_sub(1));
        let end = (end.round().max(0.0) as u32).clamp(start + 1, max.max(start + 1));
        (start, end - start)
    };
    let (x, width) = axis(left, right, image.0);
    let (y, height) = axis(top, bottom, image.1);
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const PHOTO: (u32, u32) = (400, 300);
    const CORNER: Handle = Handle { x: 1, y: 1 };
    const LEFT: Handle = Handle { x: -1, y: 0 };

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn the_proportions_take_the_largest_frame() {
        let frame = with_ratio(Rect::whole(PHOTO), Ratio::Of(1, 1), PHOTO);
        assert_eq!(frame, rect(50, 0, 300, 300));
        let upright = with_ratio(Rect::whole((300, 400)), Ratio::Of(4, 3), (300, 400));
        assert_eq!(upright, rect(0, 0, 300, 400));
        assert_eq!(with_ratio(frame, Ratio::Free, PHOTO), frame);
    }

    #[test]
    fn the_frame_moves_inside_the_image() {
        let frame = rect(100, 100, 100, 100);
        let moved = drag(frame, Handle::MOVE, (900.0, -900.0), None, PHOTO);
        assert_eq!(moved, rect(300, 0, 100, 100));
    }

    #[test]
    fn a_handle_stops_at_the_other_side_and_at_the_edge() {
        let frame = rect(100, 100, 100, 100);
        assert_eq!(
            drag(frame, LEFT, (500.0, 0.0), None, PHOTO),
            rect(199, 100, 1, 100)
        );
        assert_eq!(
            drag(frame, CORNER, (999.0, 999.0), None, PHOTO),
            rect(100, 100, 300, 200)
        );
    }

    #[test]
    fn a_fixed_proportion_holds_in_every_handle() {
        let frame = rect(100, 100, 100, 100);
        for handle in Handle::ALL {
            for by in [(70.0, 20.0), (-90.0, -300.0), (999.0, 999.0)] {
                let new = drag(frame, handle, by, Some(1.0), PHOTO);
                assert!(new.width.abs_diff(new.height) <= 1, "{handle:?} {new:?}");
                assert!(new.x + new.width <= 400 && new.y + new.height <= 300);
            }
        }
    }

    #[test]
    fn a_typed_size_keeps_the_middle() {
        assert_eq!(
            sized(rect(100, 100, 100, 100), 50.0, 20.0, PHOTO),
            rect(125, 140, 50, 20)
        );
        assert_eq!(
            sized(rect(0, 0, 10, 10), 900.0, 20.0, PHOTO),
            rect(0, 0, 400, 20)
        );
    }
}

//! What the wheel of the mouse and the touchpad do over the image and the grid.

use ollada_core::zoom::STEP;

use super::settings::Wheel;

/// How far two fingers go to pass an image, in logical pixels.
const SWIPE: f32 = 90.0;
/// How far they go to make the image `e` times larger.
const PINCH: f32 = 260.0;

/// The lines gpui gives for each notch of the wheel.
pub const NOTCH: f32 = 3.0;

/// A turn of the wheel or a move of two fingers. Down and right are negative, as gpui gives them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scroll {
    Notches(f32, f32),
    /// In logical pixels.
    Fingers(f32, f32),
}

/// What to do with it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Nothing,
    /// Multiplies the zoom.
    Zoom(f32),
    /// Images to go forward or, when negative, back.
    Step(isize),
    /// Logical pixels to move the image.
    Pan(f32, f32),
}

/// Reads the wheel, adding up the moves too small to pass an image.
#[derive(Debug, Clone, Copy, Default)]
pub struct Reader {
    left: f32,
}

impl Reader {
    /// `ctrl` does the opposite of the setting. `overflows` is whether part of the image is outside
    /// the window: two fingers then move it.
    pub fn read(&mut self, scroll: Scroll, setting: Wheel, ctrl: bool, overflows: bool) -> Act {
        let zooms = (setting == Wheel::Zoom) != ctrl;
        match scroll {
            Scroll::Notches(_, y) if zooms => Act::Zoom(STEP.powf(y)),
            Scroll::Notches(x, y) => self.step(x + y, 1.0),
            Scroll::Fingers(x, y) if overflows && !ctrl => Act::Pan(x, y),
            Scroll::Fingers(_, y) if zooms => Act::Zoom((y / PINCH).exp()),
            Scroll::Fingers(x, y) => self.step(x + y, SWIPE),
        }
    }

    /// The columns a grid gains or, when negative, loses: up makes its images larger.
    pub fn columns(&mut self, scroll: Scroll) -> isize {
        let act = match scroll {
            Scroll::Notches(_, y) => self.step(y, 1.0),
            Scroll::Fingers(_, y) => self.step(y, SWIPE),
        };
        match act {
            Act::Step(by) => by,
            _ => 0,
        }
    }

    fn step(&mut self, by: f32, size: f32) -> Act {
        // A change of direction starts again.
        if self.left * by < 0.0 {
            self.left = 0.0;
        }
        self.left += by;
        let steps = (self.left / size).trunc();
        self.left -= steps * size;
        match steps as isize {
            0 => Act::Nothing,
            steps => Act::Step(-steps),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn ctrl_does_the_opposite() {
        let read =
            |setting, ctrl| Reader::default().read(Scroll::Notches(0.0, 1.0), setting, ctrl, false);
        assert_eq!(read(Wheel::Zoom, false), Act::Zoom(STEP));
        assert_eq!(read(Wheel::Zoom, true), Act::Step(-1));
        assert_eq!(read(Wheel::Step, false), Act::Step(-1));
        assert_eq!(read(Wheel::Step, true), Act::Zoom(STEP));
    }

    #[test]
    fn two_fingers_move_a_large_image() {
        let mut reader = Reader::default();
        let fingers = Scroll::Fingers(3.0, -40.0);
        assert_eq!(
            reader.read(fingers, Wheel::Zoom, false, true),
            Act::Pan(3.0, -40.0)
        );
        let Act::Zoom(factor) = reader.read(fingers, Wheel::Zoom, false, false) else {
            panic!("it zooms");
        };
        assert!(factor < 1.0);
    }

    #[test]
    fn up_leaves_fewer_columns() {
        let mut reader = Reader::default();
        assert_eq!(reader.columns(Scroll::Notches(0.0, 1.0)), -1);
        assert_eq!(reader.columns(Scroll::Notches(0.0, -2.0)), 2);
        assert_eq!(reader.columns(Scroll::Fingers(0.0, -60.0)), 0);
        assert_eq!(reader.columns(Scroll::Fingers(0.0, -60.0)), 1);
    }

    #[test]
    fn small_moves_add_up() {
        let mut reader = Reader::default();
        let mut read = |y| reader.read(Scroll::Fingers(0.0, y), Wheel::Step, false, false);
        assert_eq!(read(-50.0), Act::Nothing);
        assert_eq!(read(-50.0), Act::Step(1));
        assert_eq!(read(30.0), Act::Nothing, "the other way");
        assert_eq!(read(70.0), Act::Step(-1));
    }
}

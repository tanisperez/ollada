//! The changes of an image that are not saved yet: it is turned, then cropped, then resized. An
//! edit holds the result of all the steps, not the steps, so turning four times is no change.

use crate::crop::Rect;

/// How an image is turned: a mirror first, if any, and then quarter turns clockwise. The eight
/// values are the ones of the orientation of a photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Turn {
    mirrored: bool,
    quarters: u8,
}

impl Turn {
    pub const NONE: Turn = Turn::new(false, 0);
    pub const RIGHT: Turn = Turn::new(false, 1);
    pub const LEFT: Turn = Turn::new(false, 3);
    /// Left and right change places.
    pub const FLIP_ACROSS: Turn = Turn::new(true, 0);
    /// Top and bottom change places.
    pub const FLIP_DOWN: Turn = Turn::new(true, 2);

    const fn new(mirrored: bool, quarters: u8) -> Self {
        Self { mirrored, quarters }
    }

    /// From the orientation tag of a photo (1 to 8). Anything else is no turn.
    pub fn from_exif(value: u16) -> Self {
        match value {
            2 => Self::FLIP_ACROSS,
            3 => Self::new(false, 2),
            4 => Self::FLIP_DOWN,
            5 => Self::new(true, 3),
            6 => Self::RIGHT,
            7 => Self::new(true, 1),
            8 => Self::LEFT,
            _ => Self::NONE,
        }
    }

    pub fn to_exif(self) -> u16 {
        match (self.mirrored, self.quarters) {
            (false, 0) => 1,
            (false, 1) => 6,
            (false, 2) => 3,
            (false, _) => 8,
            (true, 0) => 2,
            (true, 1) => 7,
            (true, 2) => 4,
            (true, _) => 5,
        }
    }

    /// This turn and then `next`.
    pub fn then(self, next: Turn) -> Turn {
        let quarters = match next.mirrored {
            // A mirror makes the turns before it go the other way.
            true => next.quarters + 4 - self.quarters,
            false => next.quarters + self.quarters,
        };
        Turn::new(self.mirrored != next.mirrored, quarters % 4)
    }

    /// Whether it is mirrored from left to right before turning.
    pub fn mirrored(self) -> bool {
        self.mirrored
    }

    /// Quarter turns clockwise, from 0 to 3.
    pub fn quarters(self) -> u8 {
        self.quarters
    }

    /// The size of an image after the turn.
    pub fn size(self, (width, height): (u32, u32)) -> (u32, u32) {
        match self.quarters % 2 {
            0 => (width, height),
            _ => (height, width),
        }
    }

    /// Where a part of an image of `size` goes.
    fn rect(self, rect: Rect, size: (u32, u32)) -> Rect {
        let mut rect = rect;
        let mut size = size;
        if self.mirrored {
            rect.x = size.0 - rect.x - rect.width;
        }
        for _ in 0..self.quarters {
            rect = Rect {
                x: size.1 - rect.y - rect.height,
                y: rect.x,
                width: rect.height,
                height: rect.width,
            };
            size = (size.1, size.0);
        }
        rect
    }
}

/// The pending changes of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Edit {
    pub turn: Turn,
    /// In pixels of the turned image.
    pub crop: Option<Rect>,
    /// The final size.
    pub size: Option<(u32, u32)>,
}

impl Edit {
    pub fn is_none(&self) -> bool {
        *self == Edit::default()
    }

    /// Whether the pixels stay the same and only their order changes.
    pub fn only_turns(&self) -> bool {
        self.crop.is_none() && self.size.is_none()
    }

    /// The size of an image of `original` size before it is resized.
    pub fn cropped_size(&self, original: (u32, u32)) -> (u32, u32) {
        self.crop.map_or_else(
            || self.turn.size(original),
            |crop| (crop.width, crop.height),
        )
    }

    /// The size of an image of `original` size with the changes.
    pub fn final_size(&self, original: (u32, u32)) -> (u32, u32) {
        self.size.unwrap_or_else(|| self.cropped_size(original))
    }

    /// Turns the image as it looks now.
    pub fn turned(mut self, turn: Turn, original: (u32, u32)) -> Self {
        let size = self.turn.size(original);
        self.crop = self.crop.map(|crop| turn.rect(crop, size));
        self.size = self.size.map(|size| turn.size(size));
        self.turn = self.turn.then(turn);
        self
    }

    /// Crops the image as it looks now. `crop` is in its pixels before resizing.
    pub fn cropped(mut self, crop: Rect, original: (u32, u32)) -> Self {
        let before = self.cropped_size(original);
        let (left, top) = self.crop.map_or((0, 0), |old| (old.x, old.y));
        let rect = Rect {
            x: left + crop.x,
            y: top + crop.y,
            ..crop
        };
        let whole = self.turn.size(original);
        self.crop = (rect != Rect::whole(whole)).then_some(rect);
        // A resized image keeps its scale.
        self.size = self.size.map(|(width, height)| {
            let scaled = |part: u32, whole: u32, size: u32| {
                let part = u64::from(part) * u64::from(size) / u64::from(whole.max(1));
                u32::try_from(part).unwrap_or(size).max(1)
            };
            (
                scaled(crop.width, before.0, width),
                scaled(crop.height, before.1, height),
            )
        });
        self
    }

    pub fn resized(mut self, size: (u32, u32), original: (u32, u32)) -> Self {
        let size = (size.0.max(1), size.1.max(1));
        self.size = (size != self.cropped_size(original)).then_some(size);
        self
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const PHOTO: (u32, u32) = (400, 300);

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn every_orientation_goes_there_and_back() {
        for value in 1..=8 {
            assert_eq!(Turn::from_exif(value).to_exif(), value);
        }
        assert_eq!(Turn::from_exif(0), Turn::NONE);
    }

    #[test]
    fn turns_add_up() {
        let four = [Turn::RIGHT; 4]
            .into_iter()
            .fold(Turn::NONE, |turn, next| turn.then(next));
        assert_eq!(four, Turn::NONE);
        assert_eq!(Turn::RIGHT.then(Turn::LEFT), Turn::NONE);
        assert_eq!(Turn::FLIP_ACROSS.then(Turn::FLIP_ACROSS), Turn::NONE);
        assert_eq!(
            Turn::FLIP_ACROSS.then(Turn::FLIP_DOWN),
            Turn::RIGHT.then(Turn::RIGHT)
        );
        // The names of the EXIF specification: 5 turns right and mirrors, 7 turns left and mirrors.
        assert_eq!(Turn::RIGHT.then(Turn::FLIP_ACROSS), Turn::from_exif(5));
        assert_eq!(Turn::LEFT.then(Turn::FLIP_ACROSS), Turn::from_exif(7));
    }

    #[test]
    fn a_crop_follows_the_turns() {
        let edit = Edit::default().cropped(rect(10, 20, 100, 50), PHOTO);
        let right = edit.turned(Turn::RIGHT, PHOTO);
        assert_eq!(right.crop, Some(rect(230, 10, 50, 100)));
        assert_eq!(right.turned(Turn::LEFT, PHOTO), edit);
        let mirrored = edit.turned(Turn::FLIP_ACROSS, PHOTO);
        assert_eq!(mirrored.crop, Some(rect(290, 20, 100, 50)));
        let down = edit.turned(Turn::FLIP_DOWN, PHOTO);
        assert_eq!(down.crop, Some(rect(10, 230, 100, 50)));
    }

    #[test]
    fn a_second_crop_is_inside_the_first() {
        let edit = Edit::default()
            .cropped(rect(100, 100, 200, 100), PHOTO)
            .resized((100, 50), PHOTO)
            .cropped(rect(50, 0, 100, 100), PHOTO);
        assert_eq!(edit.crop, Some(rect(150, 100, 100, 100)));
        assert_eq!(edit.size, Some((50, 50)));
    }

    #[test]
    fn what_changes_nothing_is_not_an_edit() {
        let edit = Edit::default()
            .cropped(Rect::whole(PHOTO), PHOTO)
            .resized(PHOTO, PHOTO);
        assert!(edit.is_none());
        let turned = Edit::default().turned(Turn::RIGHT, PHOTO);
        assert!(turned.only_turns());
        assert_eq!(turned.final_size(PHOTO), (300, 400));
    }
}

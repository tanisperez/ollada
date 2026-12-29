//! Where everything goes in the grid of a folder: the folders first and the images under them. The
//! view draws only the rows on screen.

use std::ops::Range;

use super::settings::GRID_SIZE_RANGE;
use crate::theme::metrics::{
    FOLDER_GAP, FOLDER_HEIGHT, FOLDER_WIDTH, GRID_GAP_X, GRID_GAP_Y, GRID_NAME_HEIGHT,
    GRID_PADDING_X, GRID_PADDING_Y,
};

/// The grid of a folder in a window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub columns: usize,
    pub cell_width: f32,
    /// The height of the picture, without the name.
    pub picture_height: f32,
    pub folder_columns: usize,
    folders: usize,
    images: usize,
}

/// How many columns of at least `size` fit.
fn fit(room: f32, size: f32, gap: f32) -> usize {
    (((room + gap) / (size + gap)).floor() as usize).max(1)
}

fn room(width: f32) -> f32 {
    (width - 2.0 * GRID_PADDING_X).max(1.0)
}

/// The size that shows `by` columns more or, when negative, fewer, in a grid `width` wide. `None`
/// when no size does.
pub fn resized(width: f32, size: f32, by: isize) -> Option<f32> {
    let room = room(width);
    let columns = |size: f32| fit(room, size, GRID_GAP_X);
    let (fewest, most) = (
        columns(*GRID_SIZE_RANGE.end()),
        columns(*GRID_SIZE_RANGE.start()),
    );
    let wanted = columns(size).saturating_add_signed(by).clamp(fewest, most);
    if wanted == columns(size) {
        return None;
    }
    // The largest one with those columns. Whole, so rounding never takes one away.
    let largest = ((room + GRID_GAP_X) / wanted as f32 - GRID_GAP_X).floor();
    Some(largest.clamp(*GRID_SIZE_RANGE.start(), *GRID_SIZE_RANGE.end()))
}

/// An image that stays under the pointer while the grid changes its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    index: usize,
    /// How far down its row, from 0 to 1.
    part: f32,
    /// Logical pixels over its row, among the folders.
    over: f32,
}

impl Grid {
    /// `size` is the narrowest an image can be. The columns grow to fill the width.
    pub fn new(width: f32, size: f32, folders: usize, images: usize) -> Self {
        let room = room(width);
        let columns = fit(room, size, GRID_GAP_X);
        let cell_width = (room + GRID_GAP_X) / columns as f32 - GRID_GAP_X;
        Grid {
            columns,
            cell_width,
            picture_height: (cell_width / 1.5).round(),
            folder_columns: fit(room, FOLDER_WIDTH, FOLDER_GAP),
            folders,
            images,
        }
    }

    fn row_height(&self) -> f32 {
        self.picture_height + GRID_NAME_HEIGHT + GRID_GAP_Y
    }

    /// Where the images start.
    fn images_top(&self) -> f32 {
        let rows = self.folders.div_ceil(self.folder_columns);
        match rows {
            0 => GRID_PADDING_Y,
            rows => GRID_PADDING_Y + rows as f32 * (FOLDER_HEIGHT + FOLDER_GAP) + 8.0,
        }
    }

    pub fn height(&self) -> f32 {
        let rows = self.images.div_ceil(self.columns);
        self.images_top() + rows as f32 * self.row_height()
    }

    pub fn folder_place(&self, index: usize) -> (f32, f32) {
        let (row, column) = (index / self.folder_columns, index % self.folder_columns);
        (
            GRID_PADDING_X + column as f32 * (FOLDER_WIDTH + FOLDER_GAP),
            GRID_PADDING_Y + row as f32 * (FOLDER_HEIGHT + FOLDER_GAP),
        )
    }

    pub fn place(&self, index: usize) -> (f32, f32) {
        let (row, column) = (index / self.columns, index % self.columns);
        (
            GRID_PADDING_X + column as f32 * (self.cell_width + GRID_GAP_X),
            self.images_top() + row as f32 * self.row_height(),
        )
    }

    /// The images on screen when scrolled by `offset`, with a row more at each side.
    pub fn on_screen(&self, offset: f32, height: f32) -> Range<usize> {
        let row = |y: f32| ((y - self.images_top()) / self.row_height()).floor();
        let first = (row(offset) - 1.0).max(0.0) as usize * self.columns;
        let last = (row(offset + height) + 2.0).max(0.0) as usize * self.columns;
        first.min(self.images)..last.min(self.images)
    }

    /// The image nearest to a point of the grid. `None` without images.
    pub fn anchor(&self, x: f32, y: f32) -> Option<Anchor> {
        let last = self.images.checked_sub(1)?;
        let down = (y - self.images_top()) / self.row_height();
        let across = (x - GRID_PADDING_X) / (self.cell_width + GRID_GAP_X);
        let row = down.max(0.0) as usize;
        let column = (across.max(0.0) as usize).min(self.columns - 1);
        let index = (row * self.columns + column).min(last);
        Some(Anchor {
            index,
            part: ((y - self.place(index).1) / self.row_height()).clamp(0.0, 1.0),
            over: (self.place(index).1 - y).max(0.0),
        })
    }

    /// The offset that leaves an image `y` under the top of a window `height` tall.
    pub fn keep(&self, anchor: Anchor, y: f32, height: f32) -> f32 {
        let at = self.place(anchor.index).1 + anchor.part * self.row_height() - anchor.over;
        self.inside(at - y, height)
    }

    /// An offset without what passes the ends. gpui takes it away too, but after the view has
    /// chosen what to draw.
    pub fn inside(&self, offset: f32, height: f32) -> f32 {
        offset.clamp(0.0, (self.height() - height).max(0.0))
    }

    /// The offset that shows an image, `None` when it already does.
    pub fn reveal(&self, index: usize, offset: f32, height: f32) -> Option<f32> {
        let top = self.place(index).1 - GRID_PADDING_Y;
        let bottom = top + GRID_PADDING_Y + self.row_height();
        if top < offset {
            Some(top.max(0.0))
        } else if bottom > offset + height {
            Some(bottom - height)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_columns_fill_the_width() {
        let grid = Grid::new(1200.0, 210.0, 0, 12);
        assert_eq!(grid.columns, 5);
        let (x, _) = grid.place(4);
        assert!((x + grid.cell_width + GRID_PADDING_X - 1200.0).abs() < 0.01);
        assert_eq!(Grid::new(50.0, 210.0, 1, 1).columns, 1);
    }

    #[test]
    fn only_the_rows_on_screen_are_drawn() {
        let grid = Grid::new(1200.0, 210.0, 3, 100_000);
        let top = grid.on_screen(0.0, 700.0);
        assert_eq!(top.start, 0);
        assert!(top.len() <= 35, "{top:?}");
        let far = grid.on_screen(grid.height() - 700.0, 700.0);
        assert_eq!(far.end, 100_000);
        assert!(far.len() <= 35, "{far:?}");
        assert_eq!(Grid::new(1200.0, 210.0, 3, 0).on_screen(0.0, 700.0), 0..0);
    }

    #[test]
    fn a_new_size_is_a_column_more_or_less() {
        for width in [500.0, 1200.0, 1917.0, 3840.0] {
            let columns = |size| Grid::new(width, size, 0, 100).columns;
            let mut size = *GRID_SIZE_RANGE.end();
            while let Some(smaller) = resized(width, size, 1) {
                assert_eq!(columns(smaller), columns(size) + 1, "{width} {size}");
                assert!(GRID_SIZE_RANGE.contains(&smaller));
                size = smaller;
            }
            assert_eq!(columns(size), columns(*GRID_SIZE_RANGE.start()));
            while let Some(larger) = resized(width, size, -1) {
                assert_eq!(columns(larger), columns(size) - 1, "{width} {size}");
                assert!(GRID_SIZE_RANGE.contains(&larger));
                size = larger;
            }
            assert_eq!(columns(size), columns(*GRID_SIZE_RANGE.end()));
        }
        // Several at once stop at the end.
        assert_eq!(resized(1200.0, 210.0, 50), Some(133.0));
    }

    #[test]
    fn the_image_under_the_pointer_stays() {
        let grid = |size| Grid::new(1200.0, size, 3, 1000);
        let (small, large) = (grid(150.0), grid(300.0));
        let (offset, y) = (4000.0, 250.0);
        let anchor = small.anchor(700.0, offset + y).unwrap();
        let now = large.keep(anchor, y, 700.0);
        // Its row is the one at that height.
        let again = large.anchor(large.place(anchor.index).0 + 1.0, now + y);
        assert_eq!(again.map(|again| again.index), Some(anchor.index));
        // And back, nothing has moved.
        assert!((small.keep(anchor, y, 700.0) - offset).abs() < 0.01);
    }

    #[test]
    fn the_folders_and_the_ends_stay_in_place() {
        let grid = |size| Grid::new(1200.0, size, 3, 1000);
        let over_a_folder = grid(150.0).anchor(60.0, 30.0).unwrap();
        assert_eq!(grid(300.0).keep(over_a_folder, 30.0, 700.0), 0.0);
        let last = grid(150.0).anchor(9000.0, 900_000.0).unwrap();
        let large = grid(300.0);
        assert_eq!(large.keep(last, 0.0, 700.0), large.height() - 700.0);
        assert_eq!(Grid::new(1200.0, 210.0, 1, 0).anchor(0.0, 0.0), None);
    }

    #[test]
    fn past_the_end_the_last_images_show() {
        let grid = Grid::new(1200.0, 210.0, 0, 100);
        let offset = grid.inside(90_000.0, 700.0);
        assert_eq!(offset, grid.height() - 700.0);
        assert_eq!(grid.on_screen(offset, 700.0).end, 100);
        assert_eq!(grid.inside(-50.0, 700.0), 0.0);
        assert_eq!(Grid::new(1200.0, 210.0, 0, 1).inside(50.0, 700.0), 0.0);
    }

    #[test]
    fn an_image_out_of_sight_scrolls_into_view() {
        let grid = Grid::new(1200.0, 210.0, 0, 100);
        assert_eq!(grid.reveal(0, 0.0, 700.0), None);
        assert_eq!(grid.reveal(0, 300.0, 700.0), Some(0.0));
        let offset = grid.reveal(99, 0.0, 700.0).unwrap_or(0.0);
        assert_eq!(grid.reveal(99, offset, 700.0), None);
    }
}

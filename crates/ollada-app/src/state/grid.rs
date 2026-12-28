//! Where everything goes in the grid of a folder: the folders first and the images under them. The
//! view draws only the rows on screen.

use std::ops::Range;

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

impl Grid {
    /// `size` is the narrowest an image can be. The columns grow to fill the width.
    pub fn new(width: f32, size: f32, folders: usize, images: usize) -> Self {
        let room = (width - 2.0 * GRID_PADDING_X).max(1.0);
        let fit = |size: f32, gap: f32| (((room + gap) / (size + gap)).floor() as usize).max(1);
        let columns = fit(size, GRID_GAP_X);
        let cell_width = (room + GRID_GAP_X) / columns as f32 - GRID_GAP_X;
        Grid {
            columns,
            cell_width,
            picture_height: (cell_width / 1.5).round(),
            folder_columns: fit(FOLDER_WIDTH, FOLDER_GAP),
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
    fn an_image_out_of_sight_scrolls_into_view() {
        let grid = Grid::new(1200.0, 210.0, 0, 100);
        assert_eq!(grid.reveal(0, 0.0, 700.0), None);
        assert_eq!(grid.reveal(0, 300.0, 700.0), Some(0.0));
        let offset = grid.reveal(99, 0.0, 700.0).unwrap_or(0.0);
        assert_eq!(grid.reveal(99, offset, 700.0), None);
    }
}

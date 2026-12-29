//! Every size of the app, listed in `docs/design-system.md`. Views read sizes only from here or
//! from telaio.

pub use telaio_ui::metrics::*;

pub const TITLE_BAR_HEIGHT: f32 = 40.0;
pub const LOGO_SIZE: f32 = 18.0;
/// Side of an icon button of the title bar, and of its icon.
pub const TITLE_BUTTON: f32 = 26.0;
pub const TITLE_BUTTON_ICON: f32 = 16.0;
/// Widest the name of the folder can be in the title bar.
pub const SWITCHER_NAME_MAX: f32 = 180.0;
/// The room of the name of the image, so the arrows beside it do not move with every image.
pub const PAGER_NAME_MIN: f32 = 210.0;
pub const PAGER_NAME_MAX: f32 = 320.0;
/// Narrowest window with the name of the image in the middle of the title bar.
pub const PAGER_MIN_WINDOW: f32 = 900.0;

pub const STATUS_BAR_HEIGHT: f32 = 30.0;
pub const STATUS_TOGGLE_HEIGHT: f32 = 24.0;
pub const STATUS_CONTROL_HEIGHT: f32 = 22.0;
pub const ZOOM_SLIDER_WIDTH: f32 = 104.0;
pub const GRID_SLIDER_WIDTH: f32 = 84.0;
/// Narrowest window that shows the details of the file in the status bar.
pub const STATUS_DETAILS_MIN_WINDOW: f32 = 860.0;

/// The strip of thumbnails.
pub const FILM_HEIGHT: f32 = 80.0;
pub const FILM_PADDING: f32 = 10.0;
pub const FILM_CELL_WIDTH: f32 = 92.0;
pub const FILM_CELL_HEIGHT: f32 = 64.0;
pub const FILM_GAP: f32 = 4.0;
pub const FILM_THUMB_WIDTH: f32 = 84.0;
pub const FILM_THUMB_HEIGHT: f32 = 56.0;

/// The panel at the right, for the details and the changes.
pub const PANEL_WIDTH: f32 = 272.0;
pub const PANEL_HEADER_HEIGHT: f32 = 40.0;
pub const PANEL_PADDING: f32 = 16.0;
pub const PANEL_LABEL_WIDTH: f32 = 84.0;
/// The bar that says an image has pending changes.
pub const NOTICE_HEIGHT: f32 = 42.0;

/// The arrows over the image.
pub const ARROW_SIZE: f32 = 40.0;
pub const ARROW_INSET: f32 = 14.0;
/// The longest and the shortest side of the map of an image that does not fit.
pub const MAP_LONG: f32 = 180.0;
pub const MAP_SHORT: f32 = 120.0;
pub const MAP_INSET: f32 = 16.0;

/// The grid of a folder.
pub const GRID_PADDING_X: f32 = 18.0;
pub const GRID_PADDING_Y: f32 = 16.0;
pub const GRID_GAP_X: f32 = 14.0;
pub const GRID_GAP_Y: f32 = 18.0;
/// The room of the name under a thumbnail.
pub const GRID_NAME_HEIGHT: f32 = 25.0;
pub const FOLDER_WIDTH: f32 = 200.0;
pub const FOLDER_HEIGHT: f32 = 46.0;
pub const FOLDER_GAP: f32 = 10.0;

/// The ring that turns while an image is read: over the whole window, in the grid and in the strip.
pub const STAGE_SPINNER: f32 = 32.0;
pub const GRID_SPINNER: f32 = 24.0;
pub const FILM_SPINNER: f32 = 16.0;

/// The controls of the full screen.
pub const CONTROLS_HEIGHT: f32 = 46.0;
pub const CONTROLS_BUTTON: f32 = 34.0;
pub const CONTROLS_INSET: f32 = 26.0;

/// How far from a side of the crop the pointer still takes it.
pub const CROP_REACH: f32 = 10.0;
/// The marks at the corners and the sides of the crop.
pub const CROP_MARK_LENGTH: f32 = 22.0;
pub const CROP_MARK_WIDTH: f32 = 3.0;
/// The squares behind the transparent parts.
pub const CHECKER_SIZE: f32 = 8.0;

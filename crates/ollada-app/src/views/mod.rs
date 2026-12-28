//! The views. `root` holds the state and the frame of the window; each other module adds one part
//! of it to `AppView`.

mod browse;
mod crop;
mod edit_panel;
mod editing;
mod files;
mod film;
mod full_screen;
mod info_panel;
mod keys;
mod logo;
mod menus;
mod opening;
mod pictures;
mod root;
mod settings;
mod shortcuts;
mod stage;
mod status_bar;
mod thumbnails;
mod title_bar;
mod update;
mod widgets;

pub use root::AppView;

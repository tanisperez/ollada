//! The domain model of Ollada, without IO nor gpui:
//!
//! - [`format`]: the types of image and what each one allows.
//! - [`gallery`]: the images of a folder, their order and which one is on screen.
//! - [`zoom`]: how large the image is and which part of it shows.
//! - [`edit`]: the changes of an image that are not saved yet.
//! - [`crop`]: the frame of a crop and how its handles move.

pub mod crop;
pub mod edit;
pub mod format;
pub mod gallery;
pub mod zoom;

pub use crop::{Handle, Ratio, Rect};
pub use edit::{Edit, Turn};
pub use format::Format;
pub use gallery::{Gallery, Item, SortKey, Sorting};
pub use zoom::{View, Zoom};

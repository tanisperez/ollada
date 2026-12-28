//! The menu of an image and the one of the title bar.

use rust_i18n::t;
use telaio_ui::components::{MenuEntries, MenuItem};

use crate::actions::*;

use super::root::{AppView, Mode};

impl AppView {
    /// What can be done with the image on screen, or with the selection of the grid.
    pub(super) fn image_menu(&self, one: bool) -> MenuEntries {
        let copy = match one {
            true => t!("action.copy_image"),
            false => t!("action.copy_files"),
        };
        let single = one || self.gallery.selected().len() == 1;
        let files = MenuEntries::new()
            .action(copy, Box::new(CopyImage))
            .action(t!("action.copy_path"), Box::new(CopyPath))
            .separator()
            .item(
                MenuItem::action(t!("action.show_in_folder"), Box::new(ShowInFolder))
                    .disabled(!single),
            )
            .separator();
        let turns = match one {
            true => MenuEntries::new()
                .item(
                    MenuItem::action(t!("action.rotate_left"), Box::new(RotateLeft))
                        .disabled(!self.can_edit()),
                )
                .item(
                    MenuItem::action(t!("action.rotate_right"), Box::new(RotateRight))
                        .disabled(!self.can_edit()),
                )
                .separator(),
            false => MenuEntries::new(),
        };
        files
            .section(turns)
            .item(MenuItem::action(t!("action.rename"), Box::new(RenameImage)).disabled(!single))
            .action(t!("action.trash"), Box::new(TrashImages))
    }

    /// Everything else, in the title bar.
    pub(super) fn more_menu(&self) -> MenuEntries {
        let open = MenuEntries::new()
            .action(t!("action.open_image"), Box::new(OpenImage))
            .action(t!("action.open_folder"), Box::new(OpenFolder))
            .separator();
        let image = match self.gallery.is_empty() {
            true => MenuEntries::new(),
            false => MenuEntries::new()
                .item(
                    MenuItem::action(t!("action.save_as"), Box::new(SaveImageAs))
                        .disabled(!self.can_edit()),
                )
                .action(t!("action.slideshow"), Box::new(ToggleSlideshow))
                .action(t!("action.refresh"), Box::new(Refresh))
                .separator()
                .section(self.image_menu(self.mode == Mode::Image))
                .separator(),
        };
        open.section(image)
            .item(
                MenuItem::action(t!("action.undo"), Box::new(Undo)).disabled(self.undo.is_empty()),
            )
            .separator()
            .action(t!("action.shortcuts"), Box::new(OpenShortcuts))
    }
}

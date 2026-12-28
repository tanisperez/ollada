//! The sheet with every key (`F1`), read from the bindings.

use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{Shortcut, ShortcutGroup, open_shortcuts_dialog};

use crate::actions::*;

use super::keys::hint;
use super::root::AppView;

/// The keys of the app in groups, for the sheet and for the settings.
fn groups(cx: &App) -> Vec<ShortcutGroup> {
    let row = |label: &str, action: &dyn Action| {
        let keys = hint(action, cx).unwrap_or_default();
        // The key can be the plus sign itself.
        let keys: Vec<&str> = match keys.as_str() {
            "+" => vec!["+"],
            keys => keys.split('+').collect(),
        };
        Shortcut::new(t!(label), &keys)
    };
    vec![
        ShortcutGroup {
            title: t!("shortcuts.move").into_owned(),
            shortcuts: vec![
                row("action.previous", &PreviousImage),
                row("action.next", &NextImage),
                row("action.first", &FirstImage),
                row("action.last", &LastImage),
                row("action.mode", &ToggleMode),
                row("action.go_up", &GoUp),
                row("action.open_image", &OpenImage),
                row("action.open_folder", &OpenFolder),
                row("action.recent_folders", &OpenSwitcher),
                row("action.refresh", &Refresh),
            ],
        },
        ShortcutGroup {
            title: t!("shortcuts.show").into_owned(),
            shortcuts: vec![
                row("action.full_screen", &ToggleFullScreen),
                row("action.slideshow", &ToggleSlideshow),
                row("action.film", &ToggleFilm),
                row("action.info", &ToggleInfo),
                row("settings.title", &OpenSettings),
                Shortcut::open_sheet(),
            ],
        },
        ShortcutGroup {
            title: t!("shortcuts.zoom").into_owned(),
            shortcuts: vec![
                row("action.zoom_in", &ZoomIn),
                row("action.zoom_out", &ZoomOut),
                row("zoom.fit_window", &ZoomFit),
                row("zoom.actual", &ZoomActual),
                row("zoom.width", &ZoomWidth),
                row("zoom.fill", &ZoomFill),
            ],
        },
        ShortcutGroup {
            title: t!("shortcuts.image").into_owned(),
            shortcuts: vec![
                row("action.edit", &ToggleEdit),
                row("action.rotate_right", &RotateRight),
                row("action.rotate_left", &RotateLeft),
                row("action.flip_across", &FlipAcross),
                row("action.flip_down", &FlipDown),
                row("action.save", &SaveImage),
                row("action.save_as", &SaveImageAs),
                row("action.copy_image", &CopyImage),
                row("action.copy_path", &CopyPath),
                row("action.show_in_folder", &ShowInFolder),
                row("action.rename", &RenameImage),
                row("action.trash", &TrashImages),
                row("action.undo", &Undo),
                row("action.select_all", &SelectAll),
            ],
        },
    ]
}

impl AppView {
    pub(super) fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        open_shortcuts_dialog(groups(cx), window, cx);
    }
}

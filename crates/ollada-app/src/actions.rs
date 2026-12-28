//! The actions of the app and their keys. Most keys work only while the focus is on the image or
//! on the grid (the `Viewer` context), so typing in a field never turns nor deletes anything.

use gpui_kit::{App, KeyBinding, actions};

actions!(
    ollada,
    [
        OpenImage,
        OpenFolder,
        OpenSwitcher,
        OpenSettings,
        OpenShortcuts,
        /// Reads the folder again.
        Refresh,
        ToggleFullScreen,
        ToggleSlideshow,
        /// Goes from the image to the grid of the folder and back.
        ToggleMode,
        ToggleFilm,
        ToggleInfo,
        ToggleEdit,
        PreviousImage,
        NextImage,
        FirstImage,
        LastImage,
        ZoomIn,
        ZoomOut,
        ZoomFit,
        ZoomActual,
        ZoomWidth,
        ZoomFill,
        RotateRight,
        RotateLeft,
        FlipAcross,
        FlipDown,
        CopyImage,
        CopyPath,
        ShowInFolder,
        RenameImage,
        TrashImages,
        Undo,
        SaveImage,
        SaveImageAs,
        GoUp,
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        ExtendLeft,
        ExtendRight,
        ExtendUp,
        ExtendDown,
        SelectAll,
        /// Leaves the crop, the full screen or the selection.
        Dismiss,
    ]
);

/// The key context of the image, and of the grid.
pub const IMAGE: &str = "Viewer mode=image";
pub const GRID: &str = "Viewer mode=grid";

/// Registers every key. The hints of the interface read them back ([`crate::views::keys`]).
pub fn bind_keys(cx: &mut App) {
    let viewer = Some("Viewer");
    let image = Some("Viewer && mode == image");
    let grid = Some("Viewer && mode == grid");
    cx.bind_keys([
        KeyBinding::new("ctrl-o", OpenImage, None),
        KeyBinding::new("ctrl-shift-o", OpenFolder, None),
        KeyBinding::new("ctrl-l", OpenSwitcher, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new(
            telaio_ui::components::OPEN_SHORTCUTS_KEYSTROKE,
            OpenShortcuts,
            None,
        ),
        KeyBinding::new("f5", Refresh, None),
        KeyBinding::new("f11", ToggleFullScreen, None),
        KeyBinding::new("space", ToggleSlideshow, viewer),
        KeyBinding::new("enter", ToggleMode, viewer),
        KeyBinding::new("t", ToggleFilm, image),
        KeyBinding::new("i", ToggleInfo, viewer),
        KeyBinding::new("e", ToggleEdit, image),
        // The first key of each action is the one the hints show.
        KeyBinding::new("left", PreviousImage, image),
        KeyBinding::new("pageup", PreviousImage, image),
        KeyBinding::new("right", NextImage, image),
        KeyBinding::new("pagedown", NextImage, image),
        KeyBinding::new("home", FirstImage, viewer),
        KeyBinding::new("end", LastImage, viewer),
        KeyBinding::new("+", ZoomIn, image),
        KeyBinding::new("=", ZoomIn, image),
        KeyBinding::new("ctrl-+", ZoomIn, image),
        KeyBinding::new("ctrl-=", ZoomIn, image),
        KeyBinding::new("-", ZoomOut, image),
        KeyBinding::new("ctrl--", ZoomOut, image),
        KeyBinding::new("0", ZoomFit, image),
        KeyBinding::new("1", ZoomActual, image),
        KeyBinding::new("w", ZoomWidth, image),
        KeyBinding::new("f", ZoomFill, image),
        KeyBinding::new("r", RotateRight, image),
        KeyBinding::new("shift-r", RotateLeft, image),
        KeyBinding::new("h", FlipAcross, image),
        KeyBinding::new("v", FlipDown, image),
        KeyBinding::new("ctrl-c", CopyImage, viewer),
        KeyBinding::new("ctrl-shift-c", CopyPath, viewer),
        KeyBinding::new("ctrl-enter", ShowInFolder, viewer),
        KeyBinding::new("f2", RenameImage, viewer),
        KeyBinding::new("delete", TrashImages, viewer),
        KeyBinding::new("ctrl-z", Undo, viewer),
        KeyBinding::new("ctrl-s", SaveImage, None),
        KeyBinding::new("ctrl-shift-s", SaveImageAs, None),
        KeyBinding::new("alt-up", GoUp, grid),
        KeyBinding::new("backspace", GoUp, grid),
        KeyBinding::new("left", MoveLeft, grid),
        KeyBinding::new("right", MoveRight, grid),
        KeyBinding::new("up", MoveUp, grid),
        KeyBinding::new("down", MoveDown, grid),
        KeyBinding::new("shift-left", ExtendLeft, grid),
        KeyBinding::new("shift-right", ExtendRight, grid),
        KeyBinding::new("shift-up", ExtendUp, grid),
        KeyBinding::new("shift-down", ExtendDown, grid),
        KeyBinding::new("ctrl-a", SelectAll, grid),
        KeyBinding::new("escape", Dismiss, viewer),
    ]);
}

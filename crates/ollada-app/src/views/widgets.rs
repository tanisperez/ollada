//! Small pieces that several views share.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::components::IconButton;

use crate::theme::Palette;
use crate::theme::metrics::{STATUS_CONTROL_HEIGHT, TITLE_BUTTON, TITLE_BUTTON_ICON};

/// Says that an image has changes that are not saved.
pub(super) fn changed_dot(palette: &Palette) -> Div {
    div()
        .flex_none()
        .size(px(9.0))
        .rounded_full()
        .bg(palette.warning)
        .border_1()
        .border_color(palette.surface)
}

/// A thin line between groups of controls.
pub(super) fn divider(height: f32, palette: &Palette) -> Div {
    div()
        .flex_none()
        .w(px(1.0))
        .h(px(height))
        .bg(palette.border)
}

pub(super) fn title_button(id: &'static str, icon: IconName) -> IconButton {
    IconButton::new(id, icon)
        .box_size(TITLE_BUTTON)
        .icon_size(TITLE_BUTTON_ICON)
}

pub(super) fn status_button(id: &'static str, icon: IconName) -> IconButton {
    IconButton::new(id, icon)
        .box_size(STATUS_CONTROL_HEIGHT)
        .icon_size(14.0)
}

/// Wraps a control so the mouse reaches it: the whole title bar is a window drag area, and on
/// Windows the system would take the clicks.
pub(super) fn no_drag(control: impl IntoElement) -> Div {
    div().flex_none().occlude().child(control)
}

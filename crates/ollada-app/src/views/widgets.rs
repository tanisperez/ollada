//! Small pieces that several views share.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::components::IconButton;

use crate::theme::Palette;
use crate::theme::metrics::{STATUS_CONTROL_HEIGHT, TITLE_BUTTON, TITLE_BUTTON_ICON};

use super::root::AppView;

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

/// Runs `then` after the first frame where `scroll` has another width than `seen`: the place of
/// what scrolls depends on it, and it is known only once it is drawn.
pub(super) fn on_new_width(
    scroll: &ScrollHandle,
    seen: &Rc<Cell<f32>>,
    then: fn(&mut AppView),
    cx: &Context<AppView>,
) -> impl IntoElement + use<> {
    let (scroll, seen, weak) = (scroll.clone(), seen.clone(), cx.weak_entity());
    canvas(
        move |_, _, cx| {
            let width = f32::from(scroll.bounds().size.width);
            if (seen.replace(width) - width).abs() > 0.5 {
                cx.defer(move |cx| {
                    let _ = weak.update(cx, |view, cx| {
                        then(view);
                        cx.notify();
                    });
                });
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_0()
}

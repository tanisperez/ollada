//! The panel that turns, crops and resizes the image.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use ollada_core::{Ratio, Turn, crop};
use rust_i18n::t;
use telaio_ui::components::{IconButton, PrimaryButton, SecondaryButton, text_field};

use crate::actions::*;
use crate::state::format;
use crate::theme::metrics::{CONTROL_HEIGHT, PANEL_PADDING, RADIUS_MD, RADIUS_SM};
use crate::theme::{Palette, PaletteExt};

use super::info_panel::rule;
use super::keys::with_hint;
use super::root::{AppView, Tool};

/// The largest side an image can be given, in pixels.
const LARGEST: u32 = 30_000;
/// The percentages offered to resize.
const PERCENTS: [u32; 3] = [25, 50, 75];

/// The fields with the width and the height of the crop or of the new size.
pub(super) struct Fields {
    width: Entity<InputState>,
    height: Entity<InputState>,
}

impl Fields {
    pub(super) fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        let width = cx.new(|cx| InputState::new(window, cx));
        let height = cx.new(|cx| InputState::new(window, cx));
        for (field, across) in [(&width, true), (&height, false)] {
            cx.subscribe_in(field, window, move |view, field, event, window, cx| {
                match event {
                    InputEvent::Change => {
                        let typed = field.read(cx).value().trim().parse::<u32>();
                        if let Ok(value) = typed.map(|value| value.min(LARGEST))
                            && value > 0
                        {
                            view.field_changed(across, value, window, cx);
                        }
                    }
                    InputEvent::PressEnter { .. } => view.apply_tool(window, cx),
                    // What was typed may not be a size: the field shows the one there is.
                    InputEvent::Blur => view.show_fields(window, cx),
                    InputEvent::Focus => {}
                }
            })
            .detach();
        }
        Fields { width, height }
    }

    /// Writes a size in the fields, except in the one being typed in.
    pub(super) fn show(&self, size: (u32, u32), window: &mut Window, cx: &mut App) {
        for (field, value) in [(&self.width, size.0), (&self.height, size.1)] {
            let typing = field.read(cx).focus_handle(cx).is_focused(window);
            let same = field.read(cx).value().trim().parse() == Ok(value);
            if !typing && !same {
                field.update(cx, |field, cx| {
                    field.set_value(value.to_string(), window, cx)
                });
            }
        }
    }
}

impl AppView {
    fn show_fields(&self, window: &mut Window, cx: &mut Context<Self>) {
        let size = match self.tool {
            Some(Tool::Crop { frame, .. }) => (frame.width, frame.height),
            Some(Tool::Resize { size, .. }) => size,
            None => return,
        };
        self.fields.show(size, window, cx);
    }

    fn field_changed(
        &mut self,
        across: bool,
        value: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.tool {
            Some(Tool::Crop {
                ratio,
                frame,
                whole,
            }) => {
                let shown = if across { frame.width } else { frame.height };
                if shown == value {
                    return;
                }
                let value = f64::from(value);
                let (width, height) = match (ratio.value(whole), across) {
                    (Some(ratio), true) => (value, value / ratio),
                    (Some(ratio), false) => (value * ratio, value),
                    (None, true) => (value, f64::from(frame.height)),
                    (None, false) => (f64::from(frame.width), value),
                };
                // The proportions hold when a side does not fit.
                let fits = (f64::from(whole.0) / width)
                    .min(f64::from(whole.1) / height)
                    .min(1.0);
                let fits = if ratio == Ratio::Free { 1.0 } else { fits };
                let new = crop::sized(frame, width * fits, height * fits, whole);
                self.set_crop(new, ratio, window, cx);
            }
            Some(Tool::Resize {
                size,
                whole,
                locked,
            }) => {
                let shown = if across { size.0 } else { size.1 };
                if shown == value {
                    return;
                }
                let other = |value: u32, from: u32, to: u32| {
                    let other = u64::from(value) * u64::from(to) / u64::from(from.max(1));
                    u32::try_from(other).unwrap_or(LARGEST).clamp(1, LARGEST)
                };
                let new = match (across, locked) {
                    (true, true) => (value, other(value, whole.0, whole.1)),
                    (true, false) => (value, size.1),
                    (false, true) => (other(value, whole.1, whole.0), value),
                    (false, false) => (size.0, value),
                };
                self.set_size(new, window, cx);
            }
            None => {}
        }
    }

    fn set_size(&mut self, new: (u32, u32), window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Tool::Resize { size, .. }) = &mut self.tool {
            *size = new;
            self.fields.show(new, window, cx);
            cx.notify();
        }
    }

    pub(super) fn render_edit_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let crops = matches!(self.tool, Some(Tool::Crop { .. }));
        let resizes = matches!(self.tool, Some(Tool::Resize { .. }));
        let crop_part = v_flex()
            .child(
                tool_row(
                    "tool-crop",
                    IconName::Crop,
                    t!("edit.crop"),
                    crops,
                    &palette,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_crop(window, cx))),
            )
            .when(crops, |part| part.child(self.render_crop_tool(cx)));
        let size_part = v_flex()
            .child(
                tool_row(
                    "tool-resize",
                    IconName::Proportions,
                    t!("edit.resize"),
                    resizes,
                    &palette,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_resize(window, cx))),
            )
            .when(resizes, |part| part.child(self.render_resize_tool(cx)));
        let body = vec![
            self.render_turns(&palette, cx).into_any_element(),
            rule(&palette).into_any_element(),
            crop_part.into_any_element(),
            rule(&palette).into_any_element(),
            size_part.into_any_element(),
        ];
        let footer = self.tool.is_some().then(|| {
            h_flex()
                .flex_none()
                .px(px(PANEL_PADDING))
                .py(px(12.0))
                .gap(px(8.0))
                .border_t_1()
                .border_color(palette.border)
                .child(
                    div().flex_1().child(
                        SecondaryButton::new("tool-cancel", t!("edit.cancel"))
                            .full_width()
                            .on_click(cx.listener(|this, _, _, cx| this.close_tool(cx))),
                    ),
                )
                .child(
                    div().flex_1().child(
                        PrimaryButton::new("tool-apply", t!("edit.apply"))
                            .full_width()
                            .on_click(
                                cx.listener(|this, _, window, cx| this.apply_tool(window, cx)),
                            ),
                    ),
                )
                .into_any_element()
        });
        self.panel(t!("panel.edit").into_owned(), body, footer, cx)
    }

    fn render_turns(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let turns: [(&'static str, Turn, IconName, SharedString); 4] = [
            (
                "turn-left",
                Turn::LEFT,
                IconName::RotateCcw,
                with_hint(t!("action.rotate_left"), &RotateLeft, cx),
            ),
            (
                "turn-right",
                Turn::RIGHT,
                IconName::RotateCw,
                with_hint(t!("action.rotate_right"), &RotateRight, cx),
            ),
            (
                "flip-across",
                Turn::FLIP_ACROSS,
                IconName::FlipHorizontal2,
                with_hint(t!("action.flip_across"), &FlipAcross, cx),
            ),
            (
                "flip-down",
                Turn::FLIP_DOWN,
                IconName::FlipVertical2,
                with_hint(t!("action.flip_down"), &FlipDown, cx),
            ),
        ];
        v_flex()
            .gap(px(9.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("edit.orientation")),
            )
            .child(h_flex().gap(px(6.0)).children(turns.into_iter().map(
                |(id, turn, icon, label)| {
                    boxed(id, false, palette)
                        .flex_1()
                        .h(px(34.0))
                        .child(Icon::new(icon).with_size(px(16.0)))
                        .tooltip(move |window, cx| {
                            tooltip::Tooltip::new(label.clone()).build(window, cx)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.turn(turn, cx)))
                },
            )))
    }

    fn render_crop_tool(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let Some(Tool::Crop {
            ratio: current,
            frame,
            whole,
        }) = self.tool
        else {
            return div();
        };
        let choice = |index: usize, ratio: Ratio, cx: &mut Context<Self>| {
            let label = match ratio {
                Ratio::Free => t!("edit.free").into_owned(),
                Ratio::Original => t!("edit.original").into_owned(),
                Ratio::Of(across, down) => format!("{across}:{down}"),
            };
            boxed(("ratio", index), ratio == current, &palette)
                .flex_1()
                .h(px(28.0))
                .text_size(px(12.0))
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let new = crop::with_ratio(frame, ratio, whole);
                    this.set_crop(new, ratio, window, cx);
                }))
        };
        let mut rows = v_flex().gap(px(6.0));
        for (row, ratios) in Ratio::ALL.chunks(3).enumerate() {
            rows = rows.child(
                h_flex().gap(px(6.0)).children(
                    ratios
                        .iter()
                        .enumerate()
                        .map(|(column, ratio)| choice(row * 3 + column, *ratio, cx)),
                ),
            );
        }
        div().child(
            v_flex()
                .mt(px(10.0))
                .gap(px(12.0))
                .child(rows)
                .child(self.render_fields(None, cx)),
        )
    }

    fn render_resize_tool(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let Some(Tool::Resize {
            size,
            whole,
            locked,
        }) = self.tool
        else {
            return div();
        };
        let part = |percent: u32| {
            let side = |side: u32| (side * percent / 100).max(1);
            (side(whole.0), side(whole.1))
        };
        let percents = PERCENTS.into_iter().enumerate().map(|(index, percent)| {
            let new = part(percent);
            boxed(("percent", index), size == new, &palette)
                .flex_1()
                .h(px(28.0))
                .text_size(px(12.0))
                .child(format::percent(percent as f32 / 100.0))
                .on_click(cx.listener(move |this, _, window, cx| this.set_size(new, window, cx)))
        });
        let percents = h_flex().gap(px(6.0)).children(percents.collect::<Vec<_>>());
        let lock = IconButton::new(
            "resize-lock",
            match locked {
                true => IconName::Lock,
                false => IconName::LockOpen,
            },
        )
        .box_size(CONTROL_HEIGHT)
        .icon_size(14.0)
        .selected(locked)
        .tooltip(t!("edit.keep_proportions"))
        .on_click(cx.listener(|this, _, window, cx| this.toggle_lock(window, cx)));
        let mut note = t!(
            "edit.from_to",
            from = format::dimensions(whole),
            to = format::dimensions(size)
        )
        .into_owned();
        if let Some(bytes) = self.estimate(size) {
            let bytes = t!("edit.estimate", bytes = format::bytes(bytes));
            note = format!("{note} {bytes}");
        }
        div().child(
            v_flex()
                .mt(px(10.0))
                .gap(px(12.0))
                .child(percents)
                .child(self.render_fields(Some(lock.into_any_element()), cx))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(palette.fg_muted)
                        .child(note),
                ),
        )
    }

    /// The bytes the file will have, more or less: as many for each pixel as now.
    fn estimate(&self, size: (u32, u32)) -> Option<u64> {
        let picture = self.ready_picture()?;
        let item = self.gallery.current()?;
        let area = |(width, height): (u32, u32)| f64::from(width) * f64::from(height);
        let each = item.bytes as f64 / area(picture.original).max(1.0);
        Some((each * area(size)) as u64)
    }

    fn toggle_lock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Tool::Resize {
            size,
            whole,
            locked,
        }) = &mut self.tool
        else {
            return;
        };
        *locked = !*locked;
        if *locked {
            let height = u64::from(size.0) * u64::from(whole.1) / u64::from(whole.0.max(1));
            let new = (size.0, u32::try_from(height).unwrap_or(LARGEST).max(1));
            self.set_size(new, window, cx);
        }
        cx.notify();
    }

    /// The width and the height, with something between them.
    fn render_fields(
        &self,
        between: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let field = |label: String, state: &Entity<InputState>, cx: &App| {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(5.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(palette.fg_muted)
                        .child(label),
                )
                .child(text_field(state, cx))
        };
        h_flex()
            .items_end()
            .gap(px(if between.is_some() { 6.0 } else { 8.0 }))
            .child(field(t!("edit.width").into_owned(), &self.fields.width, cx))
            .children(between)
            .child(field(
                t!("edit.height").into_owned(),
                &self.fields.height,
                cx,
            ))
    }
}

/// A button with a border, lit when it is the chosen one.
fn boxed(id: impl Into<ElementId>, on: bool, palette: &Palette) -> Stateful<Div> {
    let (hover, pressed, border) = (palette.hover, palette.pressed, palette.border_hover);
    div()
        .id(id)
        .min_w_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS_MD))
        .border_1()
        .cursor_pointer()
        .map(|button| match on {
            true => button
                .bg(palette.accent_subtle)
                .border_color(palette.accent)
                .text_color(palette.accent_text),
            false => button
                .bg(palette.raised)
                .border_color(palette.border_strong)
                .text_color(palette.fg)
                .hover(move |style| style.bg(hover).border_color(border))
                .active(move |style| style.bg(pressed)),
        })
}

/// The row that opens or closes a tool.
fn tool_row(
    id: &'static str,
    icon: IconName,
    label: impl std::fmt::Display,
    open: bool,
    palette: &Palette,
) -> Stateful<Div> {
    let (hover, pressed) = (palette.hover, palette.pressed);
    let arrow = match open {
        true => IconName::ChevronDown,
        false => IconName::ChevronRight,
    };
    h_flex()
        .id(id)
        .h(px(CONTROL_HEIGHT))
        .mx(px(-6.0))
        .px(px(6.0))
        .gap(px(9.0))
        .rounded(px(RADIUS_SM))
        .cursor_pointer()
        .font_weight(FontWeight::MEDIUM)
        .hover(move |style| style.bg(hover))
        .active(move |style| style.bg(pressed))
        .child(Icon::new(icon).with_size(px(15.0)))
        .child(div().flex_1().child(label.to_string()))
        .child(
            Icon::new(arrow)
                .with_size(px(13.0))
                .text_color(palette.fg_muted),
        )
}

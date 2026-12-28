//! The panel with the details of the image: the file, the camera and the folder.

use gpui_kit::assets::IconName;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use ollada_core::{Format, Item};
use ollada_image::{Info, info};
use rust_i18n::t;
use telaio_ui::components::{IconButton, ScrollbarOverlay, SecondaryButton};

use crate::actions::ShowInFolder;
use crate::state::{crumbs, format};
use crate::theme::metrics::{PANEL_HEADER_HEIGHT, PANEL_LABEL_WIDTH, PANEL_PADDING, PANEL_WIDTH};
use crate::theme::{Palette, PaletteExt};

use super::root::{AppView, Panel};

impl AppView {
    /// Reads the details of the image on screen, in the background.
    pub(super) fn read_info(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.gallery.current() else {
            self.info = None;
            return;
        };
        let same =
            |(path, modified, _): &(_, _, Info)| (path, modified) == (&item.path, &item.modified);
        if self.info.as_ref().is_some_and(same) {
            return;
        }
        let (path, modified) = (item.path.clone(), item.modified);
        let read = cx.background_spawn({
            let path = path.clone();
            async move { info::read(&path).unwrap_or_default() }
        });
        self.info_task = Some(cx.spawn(async move |this, cx| {
            let info = read.await;
            let _ = this.update(cx, |view, cx| {
                view.info = Some((path, modified, info));
                cx.notify();
            });
        }));
    }

    /// The details of an image, when they are the ones already read.
    fn info_of(&self, item: &Item) -> Option<&Info> {
        self.info
            .as_ref()
            .filter(|(path, _, _)| *path == item.path)
            .map(|(_, _, info)| info)
    }

    /// The day the photo was taken, or the one of the file.
    pub(super) fn taken_or_modified(&self, item: &Item) -> Option<String> {
        let taken = self.info_of(item).and_then(|info| info.taken);
        taken
            .map(format::date)
            .or_else(|| item.modified.map(format::system_date))
    }

    /// The frame of the panels at the right.
    pub(super) fn panel(
        &self,
        title: String,
        body: Vec<AnyElement>,
        footer: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = cx.palette();
        v_flex()
            .flex_none()
            .w(px(PANEL_WIDTH))
            .h_full()
            .min_h_0()
            .bg(palette.surface)
            .border_l_1()
            .border_color(palette.border)
            .child(
                h_flex()
                    .flex_none()
                    .h(px(PANEL_HEADER_HEIGHT))
                    .pl(px(PANEL_PADDING))
                    .pr(px(8.0))
                    .border_b_1()
                    .border_color(palette.border)
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        IconButton::new("panel-close", IconName::X)
                            .tooltip(t!("panel.close"))
                            .on_click(cx.listener(|this, _, _, cx| this.close_panel(cx))),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .id("panel-body")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.panel_scroll)
                            .p(px(PANEL_PADDING))
                            .gap(px(PANEL_PADDING))
                            .children(body),
                    )
                    .child(ScrollbarOverlay::new(&self.panel_scroll)),
            )
            .children(footer)
            .into_any_element()
    }

    pub(super) fn render_info_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let title = t!("panel.info").into_owned();
        let Some(item) = self.gallery.current() else {
            return self.panel(title, Vec::new(), None, cx);
        };
        let info = self.info_of(item).cloned().unwrap_or_default();
        let kind = match Format::of(&item.path) {
            Some(format) => t!("panel.kind", format = format.name()).into_owned(),
            None => t!("panel.image").into_owned(),
        };
        let head = v_flex()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(item.name.clone()),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(palette.fg_muted)
                    .child(format!("{kind}, {}", format::bytes(item.bytes))),
            );
        let size = self
            .ready_picture()
            .map(|picture| picture.original)
            .or(Some(info.size))
            .filter(|size| size.0 > 0);
        let color = [
            info.profile.clone(),
            info.bits
                .map(|bits| t!("panel.bits", bits = bits).into_owned()),
        ];
        let color: Vec<String> = color.into_iter().flatten().collect();
        let file = facts(
            [
                (t!("panel.taken"), info.taken.map(format::date)),
                (t!("panel.modified"), item.modified.map(format::system_date)),
                (
                    t!("panel.size"),
                    size.map(|size| {
                        format!("{}, {}", format::dimensions(size), format::megapixels(size))
                    }),
                ),
                (
                    t!("panel.color"),
                    (!color.is_empty()).then(|| color.join(", ")),
                ),
            ],
            &palette,
        );
        let exposure: Vec<String> = [
            info.exposure.map(format::exposure),
            info.aperture.map(format::aperture),
        ]
        .into_iter()
        .flatten()
        .collect();
        let camera = info.has_camera().then(|| {
            facts(
                [
                    (t!("panel.camera"), info.camera.clone()),
                    (t!("panel.lens"), info.lens.clone()),
                    (
                        t!("panel.exposure"),
                        (!exposure.is_empty()).then(|| exposure.join(", ")),
                    ),
                    ("ISO".into(), info.iso.map(|iso| iso.to_string())),
                    (
                        t!("panel.focal"),
                        info.focal.map(|focal| format!("{} mm", focal.round())),
                    ),
                ],
                &palette,
            )
        });
        let folder = item
            .path
            .parent()
            .map(|folder| crumbs::short(folder, self.home.as_deref()));
        let folder = facts([(t!("panel.folder"), folder)], &palette);
        let show = h_flex().child(
            SecondaryButton::new("panel-show", t!("action.show_in_folder"))
                .icon(IconName::FolderOpen)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowInFolder), cx)),
        );
        let mut body = vec![head.into_any_element()];
        for part in [Some(file), camera, Some(folder)].into_iter().flatten() {
            body.push(rule(&palette).into_any_element());
            body.push(part);
        }
        body.push(show.into_any_element());
        self.panel(title, body, None, cx)
    }

    pub(super) fn toggle_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if self.panel == Some(panel) {
            self.close_panel(cx);
            return;
        }
        if panel == Panel::Edit && !self.can_edit() {
            return;
        }
        self.close_tool(cx);
        self.panel_scroll.set_offset(Point::default());
        self.panel = Some(panel);
        cx.notify();
    }

    pub(super) fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.close_tool(cx);
        self.panel = None;
        cx.notify();
    }
}

/// A line between the parts of a panel.
pub(super) fn rule(palette: &Palette) -> Div {
    div().flex_none().h(px(1.0)).bg(palette.border)
}

/// Names and values, without the ones that are not known.
fn facts<'a, const N: usize>(
    rows: [(std::borrow::Cow<'a, str>, Option<String>); N],
    palette: &Palette,
) -> AnyElement {
    v_flex()
        .gap(px(6.0))
        .text_size(px(12.0))
        .children(rows.into_iter().filter_map(|(label, value)| {
            let value = value?;
            Some(
                h_flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(PANEL_LABEL_WIDTH))
                            .text_color(palette.fg_muted)
                            .child(label.into_owned()),
                    )
                    .child(div().flex_1().min_w_0().child(value)),
            )
        }))
        .into_any_element()
}

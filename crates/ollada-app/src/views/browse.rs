//! The grid of a folder: the folders inside it and its images.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{EmptyState, ScrollbarOverlay};

use crate::state::grid::{Anchor, Grid, resized};
use crate::state::launch::Target;
use crate::state::locale::plural;
use crate::state::wheel::{NOTCH, Scroll};
use crate::theme::PaletteExt;
use crate::theme::metrics::{FOLDER_HEIGHT, FOLDER_WIDTH, GRID_SPINNER, RADIUS_MD};

use super::root::{AppView, Mode};
use super::thumbnails::Thumbnail;
use super::widgets::{changed_dot, on_new_width, reading};

/// How long after the last turn of the wheel the new size is saved.
const SETTLED: Duration = Duration::from_millis(400);

/// The image that `Ctrl` and the wheel keep under the pointer, turn after turn.
#[derive(Clone, Copy)]
pub(super) struct Held {
    anchor: Anchor,
    pointer: Point<Pixels>,
    /// Where the grid was left. Another place means that it moved since.
    offset: Pixels,
}

/// Where the pointer selects from.
#[derive(Clone, Copy)]
pub(super) enum Move {
    By(isize),
    Rows(isize),
}

impl AppView {
    /// The grid as it is on screen, `None` before its first frame.
    fn grid(&self) -> Option<Grid> {
        let width = f32::from(self.grid_scroll.bounds().size.width);
        (width > 0.0).then(|| self.grid_for(width))
    }

    fn grid_for(&self, width: f32) -> Grid {
        Grid::new(
            width,
            self.settings.grid_size,
            self.folders.len(),
            self.gallery.len(),
        )
    }

    pub(super) fn render_grid(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let message = if let Some(error) = &self.failure {
            Some(
                EmptyState::new(t!("failure.folder"))
                    .icon(Icon::new(IconName::TriangleAlert).text_color(palette.danger))
                    .description(error.clone()),
            )
        } else if self.gallery.is_empty() && self.folders.is_empty() && !self.listing {
            Some(
                EmptyState::new(t!("empty.folder"))
                    .icon(IconName::Image)
                    .description(t!("empty.folder_detail")),
            )
        } else {
            None
        };
        if let Some(message) = message {
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .child(message)
                .into_any_element();
        }
        // The first frame does not know its width yet, but it is the one of the window.
        let bounds = self.grid_scroll.bounds().size;
        let (width, height) = match f32::from(bounds.width) > 0.0 {
            true => (f32::from(bounds.width), f32::from(bounds.height)),
            false => (
                f32::from(window.viewport_size().width),
                f32::from(window.viewport_size().height),
            ),
        };
        let grid = self.grid_for(width);
        let offset = grid.inside(-f32::from(self.grid_scroll.offset().y), height);
        let folders: Vec<AnyElement> = (0..self.folders.len())
            .filter(|index| {
                let top = grid.folder_place(*index).1;
                top + FOLDER_HEIGHT > offset && top < offset + height
            })
            .map(|index| self.render_folder(index, &grid, cx))
            .collect();
        let images: Vec<AnyElement> = grid
            .on_screen(offset, height)
            .map(|index| self.render_cell(index, &grid, cx))
            .collect();
        let (weak, focus) = (cx.weak_entity(), self.focus.clone());
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("grid")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.grid_scroll)
                    .child(
                        div()
                            .relative()
                            .h(px(grid.height()))
                            .min_h_full()
                            // Here and not in the grid, whose own scroll goes after this one.
                            .on_scroll(cx.listener(Self::scroll_grid))
                            .children(folders)
                            .children(images),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.gallery.clear_selection();
                        cx.notify();
                    })),
            )
            .child(ScrollbarOverlay::new(&self.grid_scroll))
            .child(on_new_width(
                &self.grid_scroll,
                &self.grid_width,
                |view| view.reveal_current(),
                cx,
            ))
            .context_menu(move |popup, window, cx| {
                let popup = popup.action_context(focus.clone());
                match weak.upgrade() {
                    Some(view) if !view.read(cx).gallery.selected().is_empty() => {
                        let entries = view.read(cx).image_menu(false);
                        entries.render(popup, window, cx)
                    }
                    _ => popup,
                }
            })
            .into_any_element()
    }

    /// `Ctrl` and the wheel change the size of the thumbnails, a column each time. The image under
    /// the pointer stays there.
    fn scroll_grid(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !event.modifiers.control {
            return;
        }
        cx.stop_propagation();
        let by = self.wheel.columns(match event.delta {
            ScrollDelta::Lines(delta) => Scroll::Notches(delta.x / NOTCH, delta.y / NOTCH),
            ScrollDelta::Pixels(delta) => Scroll::Fingers(delta.x.into(), delta.y.into()),
        });
        let bounds = self.grid_scroll.bounds();
        let width = f32::from(bounds.size.width);
        let (Some(grid), Some(size)) = (self.grid(), resized(width, self.settings.grid_size, by))
        else {
            return;
        };
        let at = event.position - bounds.origin;
        let offset = self.grid_scroll.offset().y;
        let anchor = match self.grid_held {
            Some(held) if held.pointer == event.position && held.offset == offset => {
                Some(held.anchor)
            }
            _ => grid.anchor(at.x.into(), f32::from(at.y - offset)),
        };
        self.settings.grid_size = size;
        self.grid_slider
            .update(cx, |slider, cx| slider.set_value(size, window, cx));
        if let Some(anchor) = anchor {
            let height = f32::from(bounds.size.height);
            let offset = px(-self.grid_for(width).keep(anchor, at.y.into(), height));
            self.grid_scroll.set_offset(point(px(0.0), offset));
            self.grid_held = Some(Held {
                anchor,
                pointer: event.position,
                offset,
            });
        }
        self.grid_saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLED).await;
            let _ = this.update(cx, |view, cx| view.save_settings(cx));
        }));
        cx.notify();
    }

    fn render_folder(&self, index: usize, grid: &Grid, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let folder = &self.folders[index];
        let (left, top) = grid.folder_place(index);
        let (hover, pressed, border) = (palette.raised, palette.pressed, palette.border_hover);
        let path = folder.path.clone();
        h_flex()
            .id(("folder", index))
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(FOLDER_WIDTH))
            .h(px(FOLDER_HEIGHT))
            .pl(px(12.0))
            .pr(px(16.0))
            .gap(px(11.0))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(palette.border)
            .bg(palette.surface)
            .cursor_pointer()
            .hover(move |style| style.bg(hover).border_color(border))
            .active(move |style| style.bg(pressed))
            .child(
                Icon::new(IconName::Folder)
                    .flex_none()
                    .with_size(px(18.0))
                    .text_color(palette.fg_muted),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(div().truncate().child(folder.name.clone()))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(palette.fg_muted)
                            .child(plural("grid.images", folder.images)),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.open_target(Target::Folder(path.clone()), cx);
            }))
            .into_any_element()
    }

    fn render_cell(&mut self, index: usize, grid: &Grid, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let item = self.gallery.items()[index].clone();
        let selected = self.gallery.is_selected(&item.path);
        let (left, top) = grid.place(index);
        let picture = match self.thumbnail(&item, cx) {
            Thumbnail::Ready(picture, _) => img(picture)
                .size_full()
                .rounded(px(RADIUS_MD))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            Thumbnail::Pending => div().into_any_element(),
            Thumbnail::Slow => reading(GRID_SPINNER, palette.fg_muted).into_any_element(),
            Thumbnail::Failed => Icon::new(IconName::ImageOff)
                .with_size(px(26.0))
                .text_color(palette.fg_muted)
                .into_any_element(),
        };
        let (hover, pressed) = (palette.border_strong, palette.border_hover);
        let group: SharedString = format!("cell-{index}").into();
        let frame = div()
            .relative()
            .w_full()
            .h(px(grid.picture_height))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(RADIUS_MD))
            .overflow_hidden()
            .bg(palette.surface)
            .child(picture)
            // Over the picture, so it does not cover the line.
            .child(
                div()
                    .id("line")
                    .absolute()
                    .size_full()
                    .rounded(px(RADIUS_MD))
                    .border_2()
                    .border_color(match selected {
                        true => palette.accent,
                        false => transparent_black(),
                    })
                    .when(!selected, |line| {
                        line.group_hover(group.clone(), move |style| style.border_color(hover))
                            .group_active(group.clone(), move |style| style.border_color(pressed))
                    }),
            )
            .when(selected, |frame| {
                frame.child(
                    div()
                        .absolute()
                        .right(px(8.0))
                        .top(px(8.0))
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(palette.accent)
                        .text_color(palette.accent_fg)
                        .child(Icon::new(IconName::Check).with_size(px(13.0))),
                )
            })
            .when(self.is_changed(&item), |frame| {
                frame.child(changed_dot(&palette).absolute().left(px(8.0)).top(px(8.0)))
            });
        div()
            .id(("image", index))
            .group(group)
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(grid.cell_width))
            .cursor_pointer()
            .child(frame)
            .child(
                div()
                    .mt(px(7.0))
                    .text_size(px(12.0))
                    .text_center()
                    .truncate()
                    .text_color(match selected {
                        true => palette.fg,
                        false => palette.fg_muted,
                    })
                    .child(item.name.clone()),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    // The menu is about this image, or about the selection it is part of.
                    let inside = this
                        .gallery
                        .items()
                        .get(index)
                        .is_some_and(|item| this.gallery.is_selected(&item.path));
                    if !inside {
                        this.gallery.select_only(index);
                        cx.notify();
                    }
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                let modifiers = event.modifiers();
                if event.click_count() == 2 {
                    this.open_from_grid(index, cx);
                    return;
                }
                if modifiers.shift {
                    this.gallery.extend_to(index);
                } else if modifiers.control {
                    this.gallery.toggle(index);
                } else {
                    this.gallery.select_only(index);
                }
                this.read_info(cx);
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn open_from_grid(&mut self, index: usize, cx: &mut Context<Self>) {
        self.set_mode(Mode::Image, cx);
        self.show(index, cx);
    }

    /// Goes from one image of the grid to another with the keys.
    pub(super) fn move_in_grid(&mut self, to: Move, extend: bool, cx: &mut Context<Self>) {
        if self.gallery.is_empty() {
            return;
        }
        let columns = self.grid().map_or(1, |grid| grid.columns) as isize;
        let by = match to {
            Move::By(by) => by,
            Move::Rows(by) => by * columns,
        };
        // The first key selects the image the grid opened with.
        let index = match self.gallery.selected().is_empty() {
            true => Some(self.gallery.index()),
            false => self.gallery.neighbor(by, false),
        };
        if let Some(index) = index {
            self.select_in_grid(index, extend, cx);
        }
    }

    pub(super) fn select_in_grid(&mut self, index: usize, extend: bool, cx: &mut Context<Self>) {
        match extend {
            true => self.gallery.extend_to(index),
            false => self.gallery.select_only(index),
        }
        self.reveal_current();
        self.read_info(cx);
        cx.notify();
    }

    /// Scrolls the grid to the current image.
    pub(super) fn reveal_current(&self) {
        let height = f32::from(self.grid_scroll.bounds().size.height);
        let offset = -f32::from(self.grid_scroll.offset().y);
        if let Some(grid) = self.grid()
            && let Some(offset) = grid.reveal(self.gallery.index(), offset, height)
        {
            self.grid_scroll.set_offset(point(px(0.0), px(-offset)));
        }
    }
}

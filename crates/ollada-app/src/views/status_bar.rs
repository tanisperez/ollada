//! The status bar. Over an image: the panels, its details and the zoom. In the grid: the path of
//! the folder, the selection, the order and the size of the thumbnails.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use ollada_core::{SortKey, Sorting, Zoom, zoom};
use rust_i18n::t;
use telaio_app::window::WindowCorners as _;
use telaio_ui::components::{IconButton, MenuEntries, MenuItem, Slider, SliderEvent, SliderState};

use crate::actions::*;
use crate::state::crumbs::crumbs;
use crate::state::format;
use crate::state::launch::Target;
use crate::state::locale::plural;
use crate::state::settings::GRID_SIZE_RANGE;
use crate::theme::metrics::{
    GRID_SLIDER_WIDTH, RADIUS_SM, STATUS_BAR_HEIGHT, STATUS_CONTROL_HEIGHT,
    STATUS_DETAILS_MIN_WINDOW, STATUS_TOGGLE_HEIGHT, ZOOM_SLIDER_WIDTH,
};
use crate::theme::{Palette, PaletteExt};

use super::keys::with_hint;
use super::root::{AppView, Mode, Panel};
use super::widgets::{divider, status_button};

impl AppView {
    pub(super) fn new_zoom_slider(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SliderState> {
        let slider = cx.new(|_| SliderState::new().min(0.0).max(1.0).step(0.005));
        cx.subscribe_in(&slider, window, |this, _, event, _, cx| {
            if let SliderEvent::Change(value) = event {
                this.zoom_to(zoom::from_slider(value.end()), None, cx);
            }
        })
        .detach();
        slider
    }

    pub(super) fn new_grid_slider(
        size: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SliderState> {
        let slider = cx.new(|_| {
            SliderState::new()
                .min(*GRID_SIZE_RANGE.start())
                .max(*GRID_SIZE_RANGE.end())
                .step(10.0)
                .default_value(size)
        });
        cx.subscribe_in(&slider, window, |this, _, event, _, cx| match event {
            SliderEvent::Change(value) => {
                this.settings.grid_size = value.end();
                cx.notify();
            }
            SliderEvent::Release(_) => {
                this.save_settings(cx);
                this.reveal_current();
            }
        })
        .detach();
        slider
    }

    pub(super) fn render_status_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = cx.palette();
        let bar = h_flex()
            .flex_none()
            .h(px(STATUS_BAR_HEIGHT))
            .items_center()
            .gap(px(2.0))
            .px(px(4.0))
            .bg(palette.chrome)
            .window_bottom_corners(window, cx)
            .border_t_1()
            .border_color(palette.border)
            .text_size(px(11.5))
            .text_color(palette.fg_muted);
        match self.mode {
            _ if self.gallery.is_empty() && self.folder.is_none() => {
                bar.child(div().ml(px(8.0)).child(t!("status.no_folder")))
            }
            Mode::Image => self.fill_image_bar(bar, &palette, window, cx),
            Mode::Grid => self.fill_grid_bar(bar, &palette, window, cx),
        }
        .into_any_element()
    }

    fn fill_image_bar(
        &self,
        bar: Div,
        palette: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let toggle = |id, icon, on| {
            IconButton::new(id, icon)
                .box_size(STATUS_TOGGLE_HEIGHT)
                .icon_size(15.0)
                .selected(on)
        };
        let wide = f32::from(window.viewport_size().width) >= STATUS_DETAILS_MIN_WINDOW;
        let details = h_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .gap(px(14.0))
            .when(wide, |row| row.children(self.details()));
        bar.child(
            toggle(
                "status-film",
                IconName::PanelBottom,
                self.settings.show_film,
            )
            .tooltip(with_hint(t!("action.film"), &ToggleFilm, cx))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_film(cx))),
        )
        .child(
            toggle(
                "status-info",
                IconName::Info,
                self.panel == Some(Panel::Info),
            )
            .tooltip(with_hint(t!("action.info"), &ToggleInfo, cx))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_panel(Panel::Info, cx))),
        )
        .child(divider(14.0, palette).mx(px(6.0)))
        .child(details)
        .when_some(self.scale(), |bar, scale| {
            bar.child(self.render_zoom(scale, palette, window, cx))
        })
    }

    /// The size, the bytes and the date of the image, or what a crop leaves.
    fn details(&self) -> Vec<String> {
        let Some(item) = self.gallery.current() else {
            return Vec::new();
        };
        if let Some((frame, _)) = self.crop_frame() {
            let size = (frame.width, frame.height);
            return vec![
                t!(
                    "status.crop",
                    size = format::dimensions(size),
                    pixels = format::megapixels(size)
                )
                .into_owned(),
            ];
        }
        let picture = self.ready_picture();
        let size = picture
            .as_ref()
            .map(|picture| format::dimensions(picture.size));
        if self.is_changed(item)
            && let Some(picture) = picture
        {
            let original = t!(
                "status.original",
                size = format::dimensions(picture.original),
                bytes = format::bytes(item.bytes)
            );
            return size.into_iter().chain([original.into_owned()]).collect();
        }
        size.into_iter()
            .chain((item.bytes > 0).then(|| format::bytes(item.bytes)))
            .chain(self.taken_or_modified(item))
            .collect()
    }

    fn render_zoom(
        &self,
        scale: f32,
        palette: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let place = zoom::to_slider(scale);
        self.zoom_slider.update(cx, |slider, cx| {
            if (slider.value().end() - place).abs() > 0.003 {
                slider.set_value(place, window, cx);
            }
        });
        let actual = matches!(self.zoom, Zoom::Factor(_)) && (scale - 1.0).abs() < 0.001;
        let locked = self.crop_frame().is_some();
        let choice = |id: &'static str, label: String, on: bool| {
            let (hover, pressed) = (palette.hover, palette.pressed);
            h_flex()
                .id(id)
                .flex_none()
                .h(px(STATUS_CONTROL_HEIGHT))
                .px(px(8.0))
                .rounded(px(RADIUS_SM))
                .cursor_pointer()
                .map(|button| match on {
                    true => button
                        .bg(palette.accent_subtle)
                        .text_color(palette.accent_text),
                    false => button
                        .hover(move |style| style.bg(hover))
                        .active(move |style| style.bg(pressed)),
                })
                .child(label)
        };
        let tip = |text: SharedString| {
            move |window: &mut Window, cx: &mut App| {
                tooltip::Tooltip::new(text.clone()).build(window, cx)
            }
        };
        h_flex()
            .flex_none()
            .gap(px(2.0))
            .child(
                choice(
                    "zoom-fit",
                    t!("zoom.fit").into_owned(),
                    self.zoom == Zoom::Fit,
                )
                .tooltip(tip(with_hint(t!("zoom.fit_window"), &ZoomFit, cx)))
                .on_click(cx.listener(|this, _, _, cx| this.set_zoom(Zoom::Fit, cx))),
            )
            .child(
                choice("zoom-actual", "1:1".into(), actual)
                    .tooltip(tip(with_hint(t!("zoom.actual"), &ZoomActual, cx)))
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_to(1.0, None, cx))),
            )
            .child(divider(14.0, palette).mx(px(4.0)))
            .child(
                status_button("zoom-out", IconName::ZoomOut)
                    .tooltip(with_hint(t!("action.zoom_out"), &ZoomOut, cx))
                    .disabled(locked)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_step(false, cx))),
            )
            .child(
                div().w(px(ZOOM_SLIDER_WIDTH)).child(
                    Slider::new(&self.zoom_slider)
                        .disabled(locked)
                        .accessibility_label(t!("zoom.level")),
                ),
            )
            .child(
                status_button("zoom-in", IconName::ZoomIn)
                    .tooltip(with_hint(t!("action.zoom_in"), &ZoomIn, cx))
                    .disabled(locked)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_step(true, cx))),
            )
            .child(self.render_zoom_menu(scale, cx))
    }

    fn render_zoom_menu(&self, scale: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let (weak, focus) = (cx.weak_entity(), self.focus.clone());
        let current = self.zoom;
        Button::new("zoom-menu")
            .ghost()
            .h(px(STATUS_CONTROL_HEIGHT))
            .px(px(6.0))
            .rounded(px(RADIUS_SM))
            .text_color(palette.fg_muted)
            .child(
                div()
                    .min_w(px(36.0))
                    .text_right()
                    .text_size(px(11.5))
                    .child(format::percent(scale)),
            )
            .dropdown_caret(true)
            .tooltip(t!("zoom.level"))
            .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, window, cx| {
                let ways: [(Zoom, _, Box<dyn Action>); 3] = [
                    (Zoom::Fit, t!("zoom.fit_window"), Box::new(ZoomFit)),
                    (Zoom::Width, t!("zoom.width"), Box::new(ZoomWidth)),
                    (Zoom::Fill, t!("zoom.fill"), Box::new(ZoomFill)),
                ];
                let mut entries = MenuEntries::new();
                for (zoom, label, action) in ways {
                    entries =
                        entries.item(MenuItem::action(label, action).checked(zoom == current));
                }
                entries = entries.separator();
                for level in zoom::LEVELS {
                    let weak = weak.clone();
                    let mut label = format::percent(level);
                    if level == 1.0 {
                        label = t!("zoom.actual_level", level = label).into_owned();
                    }
                    let on = matches!(current, Zoom::Factor(_)) && (scale - level).abs() < 0.001;
                    entries = entries.item(
                        MenuItem::handler(label, move |_, cx| {
                            let _ = weak.update(cx, |this, cx| this.zoom_to(level, None, cx));
                        })
                        .checked(on),
                    );
                }
                entries.render(menu.action_context(focus.clone()), window, cx)
            })
    }

    fn fill_grid_bar(
        &self,
        bar: Div,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let wide = f32::from(window.viewport_size().width) >= STATUS_DETAILS_MIN_WINDOW;
        let selected = self.gallery.selected().len();
        let count = self.gallery.len();
        let mut summary = match (selected, self.folders.len()) {
            (0, 0) => plural("grid.images", count),
            (0, folders) => format!(
                "{}, {}",
                plural("grid.images", count),
                plural("grid.folders", folders)
            ),
            (selected, _) => t!("grid.selected", selected = selected, count = count).into_owned(),
        };
        if count > 0 {
            summary = format!("{summary}, {}", format::bytes(self.gallery.bytes()));
        }
        bar.child(self.render_crumbs(palette, wide, cx)).child(
            h_flex()
                .flex_none()
                .gap(px(4.0))
                .when(!self.listing, |row| {
                    row.child(div().mr(px(6.0)).child(summary))
                })
                .when(selected > 0, |row| {
                    row.child(
                        status_button("grid-copy", IconName::Copy)
                            .tooltip(with_hint(t!("action.copy_files"), &CopyImage, cx))
                            .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
                    )
                    .child(
                        status_button("grid-trash", IconName::Trash)
                            .tooltip(with_hint(t!("action.trash"), &TrashImages, cx))
                            .on_click(cx.listener(|this, _, window, cx| this.trash(window, cx))),
                    )
                    .child(divider(14.0, palette).mx(px(4.0)))
                })
                .child(self.render_sort(cx))
                .child(divider(14.0, palette).mx(px(4.0)))
                .child(Icon::new(IconName::Image).with_size(px(11.0)))
                .child(
                    div()
                        .w(px(GRID_SLIDER_WIDTH))
                        .child(Slider::new(&self.grid_slider).accessibility_label(t!("grid.size"))),
                )
                .child(Icon::new(IconName::Image).with_size(px(15.0)))
                .child(div().w(px(6.0))),
        )
    }

    fn render_sort(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let weak = cx.weak_entity();
        let current = self.gallery.sorting();
        let label = |key| match key {
            SortKey::Name => t!("sort.by_name"),
            SortKey::Modified => t!("sort.by_date"),
            SortKey::Size => t!("sort.by_size"),
        };
        Button::new("grid-sort")
            .ghost()
            .h(px(STATUS_CONTROL_HEIGHT))
            .px(px(6.0))
            .rounded(px(RADIUS_SM))
            .text_color(palette.fg_muted)
            .child(div().text_size(px(11.5)).child(label(current.key)))
            .dropdown_caret(true)
            .tooltip(t!("sort.tooltip"))
            .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, window, cx| {
                let set = |sorting: Sorting| {
                    let weak = weak.clone();
                    move |_: &mut Window, cx: &mut App| {
                        let _ = weak.update(cx, |this, cx| this.set_sorting(sorting, cx));
                    }
                };
                let mut entries = MenuEntries::new();
                for key in [SortKey::Name, SortKey::Modified, SortKey::Size] {
                    let sorting = Sorting { key, ..current };
                    entries = entries.item(
                        MenuItem::handler(label(key), set(sorting)).checked(key == current.key),
                    );
                }
                entries = entries.separator();
                for (descending, label) in
                    [(false, t!("sort.ascending")), (true, t!("sort.descending"))]
                {
                    let sorting = Sorting {
                        descending,
                        ..current
                    };
                    entries = entries.item(
                        MenuItem::handler(label, set(sorting))
                            .checked(descending == current.descending),
                    );
                }
                entries.render(menu, window, cx)
            })
    }

    /// The path of the folder as buttons, or only its name when there is no room.
    fn render_crumbs(
        &self,
        palette: &Palette,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = h_flex().flex_1().min_w_0().overflow_hidden().gap(px(2.0));
        let Some(folder) = &self.folder else {
            return row.child(div().ml(px(6.0)).child(self.place_name()));
        };
        let mut parts = crumbs(folder, self.home.as_deref());
        if !wide {
            // Only the folder itself fits.
            parts.drain(..parts.len().saturating_sub(1));
        }
        let last = parts.len().saturating_sub(1);
        let arrow = || {
            Icon::new(IconName::ChevronRight)
                .flex_none()
                .with_size(px(11.0))
                .text_color(palette.fg_subtle)
        };
        let mut row = row;
        for (index, crumb) in parts.into_iter().enumerate() {
            if index > 0 {
                row = row.child(arrow());
            }
            if crumb.after_gap && wide {
                row = row.child("...").child(arrow());
            }
            let (icon, name) = match crumb.home {
                true => (IconName::House, t!("grid.home").into_owned()),
                false => (IconName::Folder, crumb.name),
            };
            let (hover, pressed) = (palette.hover, palette.pressed);
            let path = crumb.path;
            row = row.child(
                h_flex()
                    .id(("crumb", index))
                    .min_w_0()
                    .h(px(STATUS_CONTROL_HEIGHT))
                    .px(px(5.0))
                    .gap(px(5.0))
                    .cursor_pointer()
                    .rounded(px(RADIUS_SM))
                    .when(index == last, |crumb| crumb.text_color(palette.fg))
                    .hover(move |style| style.bg(hover))
                    .active(move |style| style.bg(pressed))
                    .child(
                        Icon::new(icon)
                            .flex_none()
                            .with_size(px(13.0))
                            .text_color(palette.fg_muted),
                    )
                    .child(div().min_w_0().truncate().child(name))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.folder.as_ref() != Some(&path) {
                            this.open_target(Target::Folder(path.clone()), cx);
                        }
                    })),
            );
        }
        row
    }
}

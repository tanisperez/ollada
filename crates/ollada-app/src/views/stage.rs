//! The image: drawing it, and moving and zooming it with the pointer.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use ollada_core::{Rect, View, Zoom, zoom};
use ollada_image::ImageError;
use rust_i18n::t;
use telaio_ui::components::{EmptyState, PrimaryButton, SecondaryButton};

use crate::actions::*;
use crate::state::settings::Background as Around;
use crate::state::wheel::{Act, NOTCH, Scroll};
use crate::theme::metrics::{
    ARROW_INSET, ARROW_SIZE, CHECKER_SIZE, MAP_INSET, MAP_LONG, MAP_SHORT, RADIUS_MD,
};
use crate::theme::{Palette, PaletteExt, over};

use super::crop;
use super::pictures::{Current, Picture};
use super::root::{AppView, Drag};
use super::thumbnails::Thumbnail;

/// The `group` of the image, so its arrows show while the pointer is over it.
const STAGE: &str = "stage";

/// What the canvas draws.
struct Scene {
    /// Its window is the one of the last frame: the canvas knows the one of now.
    view: Option<View>,
    drawn: Option<Drawn>,
    frame: usize,
    /// The two colors of the squares behind a transparent image.
    checker: Option<(Hsla, Hsla)>,
    crop: Option<(Rect, (u32, u32))>,
}

enum Drawn {
    Picture(Rc<Picture>),
    /// While the image is read.
    Thumbnail(std::sync::Arc<RenderImage>),
}

impl AppView {
    /// The image with everything over it. `full` is the full screen, always black.
    pub(super) fn render_stage(
        &mut self,
        full: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = cx.palette();
        let background = match self.settings.background {
            _ if full => over::full_screen(),
            Around::Theme => palette.bg,
            Around::Black => gpui_kit::black(),
            Around::White => gpui_kit::white(),
        };
        let stage = div()
            .id(STAGE)
            .group(STAGE)
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(background);
        let Some(item) = self.gallery.current().cloned() else {
            return match self.listing {
                true => stage.into_any_element(),
                false => stage.child(self.render_welcome(cx)).into_any_element(),
            };
        };
        let current = self.current_picture();
        if let Current::Failed(error) = &current {
            let failed = self.render_failure(&item.name, error, cx);
            return stage
                .child(failed)
                .children(self.render_arrows(&palette, cx))
                .into_any_element();
        }
        let drawn = match current {
            Current::Picture(picture) => Some(Drawn::Picture(picture)),
            _ => match self.thumbnail(&item, cx) {
                Thumbnail::Ready(picture, _) => Some(Drawn::Thumbnail(picture)),
                _ => None,
            },
        };
        let transparent = matches!(&drawn, Some(Drawn::Picture(picture)) if picture.transparent);
        let waiting = drawn.is_none();
        let view = self.view();
        let cropping = self.crop_frame();
        let scene = Scene {
            view,
            drawn,
            frame: self.animation_frame(),
            checker: (transparent && self.settings.checkerboard)
                .then_some((palette.surface, palette.border)),
            crop: cropping,
        };
        let overflows = view.is_some_and(|view| view.overflows());
        let cursor = match (&self.drag, cropping) {
            (Some(Drag::Pan(_)), _) => CursorStyle::ClosedHand,
            (Some(Drag::Crop { handle, .. }), _) => crop::cursor(*handle),
            (_, Some(_)) => self.crop_hover.map_or(CursorStyle::Arrow, crop::cursor),
            _ if overflows => CursorStyle::OpenHand,
            _ => CursorStyle::Arrow,
        };
        let map = (overflows && cropping.is_none() && matches!(self.zoom, Zoom::Factor(_)))
            .then(|| self.render_map(cx))
            .flatten();
        let menu = cx.weak_entity();
        let menu_focus = self.focus.clone();
        stage
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_stage))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, cx| this.step(-1, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, _, cx| this.step(1, cx)),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.hover_crop(event.position, window, cx);
            }))
            .on_scroll(cx.listener(Self::scroll_stage))
            .on_pinch(cx.listener(|this, event: &PinchEvent, window, cx| {
                let at = this.stage_point(event.position, window);
                this.zoom_by(1.0 + event.delta.clamp(-0.5, 1.0), Some(at), cx);
            }))
            .child(self.render_canvas(scene, window, cx))
            .when(waiting && self.pictures.slow, |stage| {
                stage.child(
                    div()
                        .absolute()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(palette.fg_muted)
                        .child(t!("view.reading")),
                )
            })
            .children(map)
            .when(cropping.is_none(), |stage| {
                stage.children(self.render_arrows(&palette, cx))
            })
            .children(self.render_toast(cx))
            .context_menu(move |popup, window, cx| {
                let popup = popup.action_context(menu_focus.clone());
                match menu.upgrade() {
                    Some(view) => {
                        let entries = view.read(cx).image_menu(true);
                        entries.render(popup, window, cx)
                    }
                    None => popup,
                }
            })
            .into_any_element()
    }

    fn render_canvas(
        &self,
        scene: Scene,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        let (stage, bounds_cell) = (self.stage.clone(), self.stage_bounds.clone());
        let scale = window.scale_factor();
        canvas(
            move |bounds, _, cx| {
                bounds_cell.set(bounds);
                let size = (
                    f32::from(bounds.size.width) * scale,
                    f32::from(bounds.size.height) * scale,
                );
                if stage.replace(size) != size {
                    // What to read depends on the size, known only now.
                    cx.defer(move |cx| {
                        let _ = weak.update(cx, |view, cx| {
                            view.read_pictures(cx);
                            cx.notify();
                        });
                    });
                }
            },
            move |bounds, _, window, _| paint(&scene, bounds, window),
        )
        .absolute()
        .size_full()
    }

    /// A point of the window as device pixels of the image area.
    pub(super) fn stage_point(&self, at: Point<Pixels>, window: &Window) -> (f32, f32) {
        let origin = self.stage_bounds.get().origin;
        let scale = window.scale_factor();
        (
            f32::from(at.x - origin.x) * scale,
            f32::from(at.y - origin.y) * scale,
        )
    }

    fn press_stage(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.crop_handle(event.position, window) {
            self.start_crop_drag(handle, event.position, cx);
        } else if self.crop_frame().is_some() {
        } else if event.click_count == 2 {
            let at = self.stage_point(event.position, window);
            self.toggle_actual(Some(at), cx);
        } else if self.view().is_some_and(|view| view.overflows()) {
            self.drag = Some(Drag::Pan(event.position));
            cx.notify();
        }
    }

    fn scroll_stage(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.crop_frame().is_some() {
            return;
        }
        let scroll = match event.delta {
            ScrollDelta::Lines(delta) => Scroll::Notches(delta.x / NOTCH, delta.y / NOTCH),
            ScrollDelta::Pixels(delta) => Scroll::Fingers(delta.x.into(), delta.y.into()),
        };
        let overflows = self.view().is_some_and(|view| view.overflows());
        let ctrl = event.modifiers.control;
        match self
            .wheel
            .read(scroll, self.settings.wheel, ctrl, overflows)
        {
            Act::Nothing => {}
            Act::Zoom(factor) => {
                let at = self.stage_point(event.position, window);
                self.zoom_by(factor, Some(at), cx);
            }
            Act::Step(by) => self.step(by, cx),
            Act::Pan(x, y) => {
                let scale = window.scale_factor();
                self.pan(x * scale, y * scale, cx);
            }
        }
    }

    /// Moves the image, in device pixels.
    pub(super) fn pan(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        if let Some(mut view) = self.view() {
            view.pan(x, y);
            self.center = view.center;
            cx.notify();
        }
    }

    pub(super) fn set_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        // The frame of a crop goes over the whole image.
        if self.crop_frame().is_some() {
            return;
        }
        self.zoom = zoom;
        if !matches!(zoom, Zoom::Factor(_)) {
            self.center = (0.5, 0.5);
        }
        self.read_pictures(cx);
        cx.notify();
    }

    /// Multiplies the zoom, keeping still the point under `at`, or the middle.
    pub(super) fn zoom_by(&mut self, factor: f32, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        if let Some(view) = self.view() {
            self.zoom_to(view.scale() * factor, at, cx);
        }
    }

    pub(super) fn zoom_to(&mut self, scale: f32, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        let Some(mut view) = self.view().filter(|_| self.crop_frame().is_none()) else {
            return;
        };
        let middle = (view.window.0 / 2.0, view.window.1 / 2.0);
        view.zoom_at(scale, at.unwrap_or(middle));
        self.zoom = view.zoom;
        self.center = view.center;
        self.read_pictures(cx);
        cx.notify();
    }

    /// From the whole image to one pixel per pixel, and back.
    fn toggle_actual(&mut self, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        match self.zoom {
            Zoom::Factor(_) => self.set_zoom(Zoom::Fit, cx),
            _ => self.zoom_to(1.0, at, cx),
        }
    }

    fn render_arrows(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let _ = palette;
        [(-1, IconName::ChevronLeft), (1, IconName::ChevronRight)]
            .into_iter()
            .filter(|(by, _)| {
                self.gallery
                    .neighbor(*by, self.settings.wrap)
                    .is_some_and(|index| index != self.gallery.index())
            })
            .map(|(by, icon)| {
                let place = div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .map(|place| match by < 0 {
                        true => place.left(px(ARROW_INSET)),
                        false => place.right(px(ARROW_INSET)),
                    });
                let button = div()
                    .id(if by < 0 {
                        "arrow-previous"
                    } else {
                        "arrow-next"
                    })
                    .size(px(ARROW_SIZE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .occlude()
                    .bg(over::button())
                    .text_color(over::text())
                    .invisible()
                    .group_hover(STAGE, |style| style.visible())
                    .hover(|style| style.visible().bg(over::button_hover()))
                    .active(|style| style.bg(over::button_pressed()))
                    .child(Icon::new(icon).with_size(px(20.0)))
                    // Two clicks here are two images, not a zoom.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| this.step(by, cx)));
                place.child(button).into_any_element()
            })
            .collect()
    }

    /// The whole image in small with the part on screen, to move around.
    fn render_map(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Current::Picture(picture) = self.current_picture() else {
            return None;
        };
        let view = self.view()?;
        let (width, height) = view.image;
        let (across, down) = match width >= height {
            true => (MAP_LONG, MAP_SHORT),
            false => (MAP_SHORT, MAP_LONG),
        };
        let scale = (across / width).min(down / height);
        let (width, height) = ((width * scale).max(1.0), (height * scale).max(1.0));
        let (left, top, part_width, part_height) = view.visible();
        let palette = cx.palette();
        let frame = self.animation_frame();
        let bounds_cell = self.map_bounds.clone();
        let small = canvas(
            move |bounds, _, _| bounds_cell.set(bounds),
            move |bounds, (), window, _| {
                let scale = window.scale_factor();
                let device = |value: Pixels| f32::from(value) * scale;
                let origin = (device(bounds.left()), device(bounds.top()));
                let size = (device(bounds.size.width), device(bounds.size.height));
                // The smallest copy there is.
                picture.level(0.0, frame).paint(origin, size, window);
            },
        )
        .size_full();
        Some(
            div()
                .id("map")
                .absolute()
                .left(px(MAP_INSET))
                .bottom(px(MAP_INSET))
                .w(px(width))
                .h(px(height))
                .occlude()
                .cursor(CursorStyle::PointingHand)
                .rounded(px(RADIUS_MD))
                .overflow_hidden()
                .bg(palette.surface)
                .shadow(palette.modal_shadow.clone())
                .child(small)
                .child(
                    div()
                        .absolute()
                        .left(px(left * width))
                        .top(px(top * height))
                        .w(px((part_width * width).max(6.0)))
                        .h(px((part_height * height).max(6.0)))
                        .rounded(px(3.0))
                        .border_2()
                        .border_color(over::frame()),
                )
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .rounded(px(RADIUS_MD))
                        .border_1()
                        .border_color(palette.border_strong),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.drag = Some(Drag::Map);
                        this.go_to_map_point(event.position, cx);
                    }),
                )
                .into_any_element(),
        )
    }

    pub(super) fn go_to_map_point(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let map = self.map_bounds.get();
        let Some(mut view) = self.view() else {
            return;
        };
        if map.size.width <= px(0.0) || map.size.height <= px(0.0) {
            return;
        }
        view.center = (
            (at.x - map.left()) / map.size.width,
            (at.y - map.top()) / map.size.height,
        );
        self.center = view.clamped();
        cx.notify();
    }

    /// No image: how to open one.
    fn render_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let (title, detail) = match self.folder.is_some() {
            true => (t!("empty.folder"), t!("empty.folder_detail")),
            false => (t!("empty.title"), t!("empty.detail")),
        };
        centered(
            EmptyState::new(title)
                .icon(IconName::Image)
                .description(detail)
                .action(
                    h_flex()
                        .gap(px(8.0))
                        .child(
                            PrimaryButton::new("welcome-image", t!("action.open_image")).on_click(
                                cx.listener(|this, _, _, cx| this.ask_to_open(false, cx)),
                            ),
                        )
                        .child(
                            SecondaryButton::new("welcome-folder", t!("action.open_folder"))
                                .on_click(cx.listener(|this, _, _, cx| this.ask_to_open(true, cx))),
                        ),
                ),
        )
    }

    fn render_failure(&self, name: &str, error: &ImageError, cx: &mut Context<Self>) -> AnyElement {
        let detail = match error {
            ImageError::Unsupported => t!("failure.unsupported").into_owned(),
            ImageError::Incomplete => t!("failure.incomplete").into_owned(),
            ImageError::TooLarge => t!("failure.too_large").into_owned(),
            ImageError::Damaged(_) => t!("failure.damaged").into_owned(),
            ImageError::Io(error) if error.kind() == std::io::ErrorKind::NotFound => {
                t!("failure.missing").into_owned()
            }
            ImageError::Io(error) => t!("failure.io", error = error.to_string()).into_owned(),
        };
        let palette = cx.palette();
        centered(
            EmptyState::new(t!("failure.title", name = name))
                .icon(Icon::new(IconName::ImageOff).text_color(palette.danger))
                .description(detail)
                .action(
                    h_flex()
                        .gap(px(8.0))
                        .child(
                            SecondaryButton::new("failure-retry", t!("failure.retry"))
                                .on_click(cx.listener(|this, _, _, cx| this.retry_picture(cx))),
                        )
                        .child(
                            SecondaryButton::new("failure-show", t!("action.show_in_folder"))
                                .icon(IconName::FolderOpen)
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(Box::new(ShowInFolder), cx)
                                }),
                        ),
                ),
        )
    }

    /// The scale of the image on screen, for the zoom controls.
    pub(super) fn scale(&self) -> Option<f32> {
        self.view().map(|view| view.scale())
    }

    pub(super) fn zoom_step(&mut self, larger: bool, cx: &mut Context<Self>) {
        let factor = if larger { zoom::STEP } else { 1.0 / zoom::STEP };
        self.zoom_by(factor, None, cx);
    }

    /// What is taken by the pointer moves with it, also outside the image.
    pub(super) fn drag_to(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.drag {
            Some(Drag::Pan(from)) => {
                let scale = window.scale_factor();
                self.drag = Some(Drag::Pan(at));
                self.pan(
                    f32::from(at.x - from.x) * scale,
                    f32::from(at.y - from.y) * scale,
                    cx,
                );
            }
            Some(Drag::Map) => self.go_to_map_point(at, cx),
            Some(Drag::Crop {
                handle,
                from,
                frame,
            }) => self.drag_crop(handle, frame, from, at, window, cx),
            None => {}
        }
    }
}

/// An empty state in the middle of the image area.
fn centered(state: EmptyState) -> AnyElement {
    div()
        .absolute()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(state)
        .into_any_element()
}

/// The part of the image that is a crop frame needs to know where the image is: its origin and
/// size in device pixels of the image area.
pub(super) fn image_area(view: &View) -> (f32, f32, f32, f32) {
    let (origin, size) = (view.origin(), view.shown());
    (origin.0.round(), origin.1.round(), size.0, size.1)
}

fn paint(scene: &Scene, bounds: Bounds<Pixels>, window: &mut Window) {
    let (Some(mut view), Some(drawn)) = (scene.view, &scene.drawn) else {
        return;
    };
    let scale = window.scale_factor();
    let device = |value: Pixels| f32::from(value) * scale;
    view.window = (device(bounds.size.width), device(bounds.size.height));
    let (left, top, width, height) = image_area(&view);
    let origin = (
        device(bounds.left()).round() + left,
        device(bounds.top()).round() + top,
    );
    let area = Bounds::new(
        point(px(origin.0 / scale), px(origin.1 / scale)),
        size(px(width / scale), px(height / scale)),
    );
    if let Some((light, dark)) = scene.checker {
        window.paint_quad(fill(area, light));
        window.paint_quad(fill(area, checkerboard(dark, CHECKER_SIZE)));
    }
    match drawn {
        Drawn::Picture(picture) => {
            let level = picture.level(view.scale(), scene.frame);
            level.paint(origin, (width, height), window);
        }
        Drawn::Thumbnail(image) => {
            let painted =
                window.paint_image(area, area, Corners::default(), image.clone(), 0, false);
            if let Err(error) = painted {
                log::warn!("a thumbnail was not drawn: {error}");
            }
        }
    }
    if let Some((frame, whole)) = scene.crop {
        crop::paint(frame, whole, (origin.0, origin.1, width, height), window);
    }
}

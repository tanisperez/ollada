//! The full screen, with its bar over the image, and the slideshow.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;

use crate::actions::*;
use crate::state::settings::SECONDS_RANGE;
use crate::theme::metrics::{CONTROLS_BUTTON, CONTROLS_HEIGHT, CONTROLS_INSET, RADIUS_MD};
use crate::theme::over;

use super::keys::with_hint;
use super::root::{AppView, Mode};

/// The bar goes away when the pointer stops for this long.
const HIDE: Duration = Duration::from_millis(2500);

/// What the full screen shows besides the image.
pub(super) struct FullScreen {
    /// The bar and the caption.
    pub controls: bool,
    pub film: bool,
    pub info: bool,
    /// Where the pointer was: the system reports it again when a window changes under it.
    pointer: Option<Point<Pixels>>,
    hide: Option<Task<()>>,
}

impl AppView {
    pub(super) fn toggle_full_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.full.is_some() {
            self.leave_full_screen(window, cx);
        } else if !self.gallery.is_empty() {
            self.set_mode(Mode::Image, cx);
            self.close_tool(cx);
            self.full = Some(FullScreen {
                controls: true,
                film: false,
                info: false,
                pointer: None,
                hide: None,
            });
            self.hide_controls_later(cx);
            if !window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    pub(super) fn leave_full_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.full = None;
        self.slideshow = None;
        if window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        cx.notify();
    }

    /// The window manager can also take the window out of the full screen.
    pub(super) fn window_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = window.is_fullscreen();
        let left = self.was_full && !now;
        self.was_full = now;
        if left && self.full.is_some() {
            self.full = None;
            self.slideshow = None;
            cx.notify();
        }
    }

    pub(super) fn pointer_moved(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(full) = &mut self.full else {
            return;
        };
        if full.pointer.replace(at).is_none_or(|before| before == at) {
            return;
        }
        if !full.controls {
            full.controls = true;
            cx.notify();
        }
        self.hide_controls_later(cx);
    }

    fn hide_controls_later(&mut self, cx: &mut Context<Self>) {
        let hide = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIDE).await;
            let _ = this.update(cx, |view, cx| {
                if let Some(full) = &mut view.full {
                    full.controls = false;
                    cx.notify();
                }
            });
        });
        if let Some(full) = &mut self.full {
            full.hide = Some(hide);
        }
    }

    /// Starts passing the images on its own, in full screen, or stops.
    pub(super) fn toggle_slideshow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.gallery.is_empty() {
            return;
        }
        if self.slideshow.take().is_none() {
            if self.full.is_none() {
                self.toggle_full_screen(window, cx);
            }
            self.slideshow = Some(Task::ready(()));
            self.restart_slideshow(cx);
        }
        cx.notify();
    }

    /// Counts again: the image on screen gets all its time.
    pub(super) fn restart_slideshow(&mut self, cx: &mut Context<Self>) {
        if self.slideshow.is_none() {
            return;
        }
        let time = Duration::from_secs_f32(self.settings.slideshow_seconds);
        self.slideshow = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            let _ = this.update(cx, |view, cx| {
                match view.gallery.neighbor(1, view.settings.slideshow_repeat) {
                    // It starts again by itself with the new image.
                    Some(index) => view.show(index, cx),
                    None => {
                        view.slideshow = None;
                        cx.notify();
                    }
                }
            });
        }));
    }

    fn change_seconds(&mut self, by: f32, cx: &mut Context<Self>) {
        let seconds = self.settings.slideshow_seconds + by;
        self.settings.slideshow_seconds =
            seconds.clamp(*SECONDS_RANGE.start(), *SECONDS_RANGE.end());
        self.save_settings(cx);
        self.restart_slideshow(cx);
        cx.notify();
    }

    pub(super) fn render_full_screen(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (controls, film, info) = match &self.full {
            Some(full) => (full.controls, full.film, full.info),
            None => return div().into_any_element(),
        };
        let stage = self.render_stage(true, window, cx);
        let main = v_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .child(stage)
            .when(film, |main| main.child(self.render_film(cx)))
            .when(controls, |main| {
                main.when(self.settings.slideshow_names, |main| {
                    main.children(self.render_caption())
                })
                .child(self.render_controls(film, info, cx))
            });
        h_flex()
            .size_full()
            .items_stretch()
            .bg(over::full_screen())
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.pointer_moved(event.position, cx);
            }))
            .child(main)
            .when(info, |row| row.child(self.render_info_panel(cx)))
            .into_any_element()
    }

    fn render_caption(&self) -> Option<AnyElement> {
        let item = self.gallery.current()?;
        Some(
            v_flex()
                .absolute()
                .left(px(24.0))
                .top(px(22.0))
                .max_w(relative(0.6))
                .px(px(12.0))
                .py(px(8.0))
                .gap(px(3.0))
                .rounded(px(RADIUS_MD))
                .bg(over::controls())
                .text_color(over::controls_text())
                .child(
                    div()
                        .truncate()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(item.name.clone()),
                )
                .children(self.taken_or_modified(item).map(|date| {
                    div()
                        .text_size(px(12.0))
                        .text_color(over::controls_muted())
                        .child(date)
                }))
                .into_any_element(),
        )
    }

    fn render_controls(&self, film: bool, info: bool, cx: &mut Context<Self>) -> AnyElement {
        let playing = self.slideshow.is_some();
        let seconds = self.settings.slideshow_seconds;
        let place = t!(
            "view.place",
            index = self.gallery.index() + 1,
            count = self.gallery.len()
        );
        let line = || {
            div()
                .flex_none()
                .mx(px(6.0))
                .w(px(1.0))
                .h(px(18.0))
                .bg(over::controls_line())
        };
        let play = match playing {
            true => (IconName::Pause, t!("slideshow.pause")),
            false => (IconName::Play, t!("slideshow.play")),
        };
        let bar = h_flex()
            .occlude()
            .h(px(CONTROLS_HEIGHT))
            .px(px(6.0))
            .gap(px(3.0))
            .rounded(px(12.0))
            .bg(over::controls())
            .border_1()
            .border_color(over::controls_line())
            .text_color(over::controls_text())
            .text_size(px(12.5))
            .child(
                control("full-previous", IconName::ChevronLeft, false)
                    .tooltip(tip(with_hint(t!("action.previous"), &PreviousImage, cx)))
                    .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
            )
            .child(
                control("full-play", play.0, playing)
                    .tooltip(tip(with_hint(play.1, &ToggleSlideshow, cx)))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_slideshow(window, cx))),
            )
            .child(
                control("full-next", IconName::ChevronRight, false)
                    .tooltip(tip(with_hint(t!("action.next"), &NextImage, cx)))
                    .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
            )
            .child(line())
            .child(div().flex_none().child(place))
            .child(line())
            .child(
                div()
                    .flex_none()
                    .text_color(over::controls_muted())
                    .child(t!("slideshow.every")),
            )
            .child(
                control("full-less", IconName::Minus, false)
                    .tooltip(tip(t!("slideshow.less").into_owned().into()))
                    .on_click(cx.listener(|this, _, _, cx| this.change_seconds(-1.0, cx))),
            )
            .child(
                div()
                    .flex_none()
                    .min_w(px(28.0))
                    .text_center()
                    .child(format!("{seconds} s")),
            )
            .child(
                control("full-more", IconName::Plus, false)
                    .tooltip(tip(t!("slideshow.more").into_owned().into()))
                    .on_click(cx.listener(|this, _, _, cx| this.change_seconds(1.0, cx))),
            )
            .child(line())
            .child(
                control("full-film", IconName::PanelBottom, film)
                    .tooltip(tip(with_hint(t!("action.film"), &ToggleFilm, cx)))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_film(cx))),
            )
            .child(
                control("full-info", IconName::Info, info)
                    .tooltip(tip(with_hint(t!("action.info"), &ToggleInfo, cx)))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_info(cx))),
            )
            .child(
                control("full-leave", IconName::Minimize, false)
                    .tooltip(tip(with_hint(
                        t!("action.leave_full_screen"),
                        &ToggleFullScreen,
                        cx,
                    )))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.leave_full_screen(window, cx)),
                    ),
            );
        let bottom = CONTROLS_INSET
            + if film {
                crate::theme::metrics::FILM_HEIGHT
            } else {
                0.0
            };
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(bottom))
            .flex()
            .justify_center()
            .child(bar)
            .into_any_element()
    }
}

fn tip(text: SharedString) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |window, cx| tooltip::Tooltip::new(text.clone()).build(window, cx)
}

/// A button of the bar: the ones of telaio take the colors of the theme, and this bar is always
/// dark.
fn control(id: &'static str, icon: IconName, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(px(CONTROLS_BUTTON))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS_MD))
        .cursor_pointer()
        .when(on, |button| button.bg(over::controls_pressed()))
        .hover(|style| style.bg(over::controls_hover()))
        .active(|style| style.bg(over::controls_pressed()))
        .child(Icon::new(icon).with_size(px(17.0)))
}

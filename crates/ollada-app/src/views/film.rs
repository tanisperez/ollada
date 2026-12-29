//! The strip with the images of the folder under the one on screen.

use gpui_kit::assets::IconName;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::state::strip;
use crate::theme::PaletteExt;
use crate::theme::metrics::{
    FILM_CELL_HEIGHT, FILM_CELL_WIDTH, FILM_HEIGHT, FILM_SPINNER, FILM_THUMB_HEIGHT,
    FILM_THUMB_WIDTH, RADIUS_XS,
};

use super::root::AppView;
use super::thumbnails::Thumbnail;
use super::widgets::{changed_dot, on_new_width, reading};

impl AppView {
    pub(super) fn render_film(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let count = self.gallery.len();
        let offset = -f32::from(self.film_scroll.offset().x);
        // The first time it has no size yet: the window is never wider than this.
        let room = match f32::from(self.film_scroll.bounds().size.width) {
            0.0 => 4000.0,
            width => width,
        };
        let current = self.gallery.index();
        let cells: Vec<AnyElement> = strip::on_screen(offset, room, count)
            .map(|index| {
                let item = self.gallery.items()[index].clone();
                let selected = index == current;
                let (hover, pressed) = (palette.hover, palette.pressed);
                let picture = match self.thumbnail(&item, cx) {
                    Thumbnail::Ready(picture, _) => img(picture)
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .rounded(px(RADIUS_XS))
                        .into_any_element(),
                    Thumbnail::Pending => div().into_any_element(),
                    Thumbnail::Slow => reading(FILM_SPINNER, palette.fg_muted).into_any_element(),
                    Thumbnail::Failed => Icon::new(IconName::ImageOff)
                        .with_size(px(18.0))
                        .text_color(palette.fg_muted)
                        .into_any_element(),
                };
                div()
                    .id(("film", index))
                    .absolute()
                    .left(px(strip::place(index)))
                    .top_0()
                    .w(px(FILM_CELL_WIDTH))
                    .h(px(FILM_CELL_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(RADIUS_XS + 3.0))
                    .border_2()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .map(|cell| match selected {
                        true => cell.border_color(palette.accent),
                        false => cell
                            .hover(move |style| style.bg(hover))
                            .active(move |style| style.bg(pressed)),
                    })
                    .child(
                        div()
                            .relative()
                            .w(px(FILM_THUMB_WIDTH))
                            .h(px(FILM_THUMB_HEIGHT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .overflow_hidden()
                            .rounded(px(RADIUS_XS))
                            .bg(palette.raised)
                            .child(picture),
                    )
                    .when(self.is_changed(&item), |cell| {
                        cell.child(changed_dot(&palette).absolute().top(px(3.0)).right(px(3.0)))
                    })
                    .tooltip({
                        let name: SharedString = item.name.clone().into();
                        move |window, cx| tooltip::Tooltip::new(name.clone()).build(window, cx)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pictures.backwards = index < this.gallery.index();
                        this.show(index, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        div()
            .id("film")
            .flex_none()
            .w_full()
            .h(px(FILM_HEIGHT))
            .bg(palette.surface)
            .border_t_1()
            .border_color(palette.border)
            .overflow_x_scroll()
            .track_scroll(&self.film_scroll)
            .child(
                div()
                    .relative()
                    .mt(px((FILM_HEIGHT - FILM_CELL_HEIGHT) / 2.0))
                    .h(px(FILM_CELL_HEIGHT))
                    .w(px(strip::width(count)))
                    .children(cells),
            )
            .child(on_new_width(
                &self.film_scroll,
                &self.film_width,
                |view| view.film_follows(),
                cx,
            ))
            .into_any_element()
    }

    /// Leaves the image on screen in the middle of the strip.
    pub(super) fn film_follows(&self) {
        let room = f32::from(self.film_scroll.bounds().size.width);
        let offset = strip::centered(self.gallery.index(), room, self.gallery.len());
        self.film_scroll.set_offset(point(px(-offset), px(0.0)));
    }
}

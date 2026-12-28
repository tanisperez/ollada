//! The title bar: the app, the folder, the image in the middle of the window and the tools.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{
    SegmentedControl, SegmentedItem, SwitcherAction, SwitcherEvent, SwitcherGroup,
    WorkspaceSwitcher,
};

use crate::actions::*;
use crate::state::crumbs::name_of;
use crate::state::launch::Target;
use crate::state::locale::plural;
use crate::theme::metrics::{
    LOGO_SIZE, PAGER_MIN_WINDOW, PAGER_NAME_MAX, PAGER_NAME_MIN, RADIUS_MD, SWITCHER_NAME_MAX,
    TITLE_BAR_HEIGHT, TITLE_BUTTON, TITLE_BUTTON_ICON,
};
use crate::theme::{Palette, PaletteExt};

use super::keys::{hint, with_hint};
use super::logo::logo;
use super::root::{AppView, Mode, Panel};
use super::widgets::{changed_dot, divider, no_drag, title_button};

/// The ids of the actions of the switcher.
const OPEN_FOLDER: &str = "open-folder";
const OPEN_IMAGE: &str = "open-image";

impl AppView {
    pub(super) fn render_title_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = cx.palette();
        let empty = self.gallery.is_empty();
        let browsing = self.mode == Mode::Grid;
        let editable = self.can_edit();
        let bar =
            telaio_app::window::title_bar(window, cx)
                .on_close_window(cx.listener(|this, _, window, cx| {
                    if this.should_close(window, cx) {
                        window.remove_window();
                    }
                }))
                .h(px(TITLE_BAR_HEIGHT))
                .child(
                    h_flex()
                        .size_full()
                        .items_center()
                        .gap(px(4.0))
                        .child(logo(LOGO_SIZE))
                        .child(
                            div()
                                .ml(px(4.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(ollada_cli::IDENTITY.name),
                        )
                        .child(divider(16.0, &palette).ml(px(8.0)).mr(px(4.0)))
                        .child(no_drag(self.render_switcher(&palette, cx)))
                        .child(div().flex_1())
                        .children(self.render_update_button(cx).map(no_drag))
                        .when(!empty || self.folder.is_some(), |bar| {
                            bar.child(no_drag(self.render_modes(cx)))
                                .child(div().w(px(4.0)))
                        })
                        .when(!browsing, |bar| {
                            bar.child(no_drag(
                                title_button("title-edit", IconName::Pencil)
                                    .tooltip(with_hint(t!("action.edit"), &ToggleEdit, cx))
                                    .selected(self.panel == Some(Panel::Edit))
                                    .disabled(!editable)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_panel(Panel::Edit, cx)
                                    })),
                            ))
                        })
                        .child(no_drag(
                            title_button("title-full", IconName::Expand)
                                .tooltip(with_hint(t!("action.full_screen"), &ToggleFullScreen, cx))
                                .disabled(empty)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_full_screen(window, cx)
                                })),
                        ))
                        .child(no_drag(self.render_more(&palette, cx)))
                        .child(no_drag(
                            title_button("title-settings", IconName::Settings)
                                .tooltip(with_hint(t!("settings.title"), &OpenSettings, cx))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_settings(window, cx)
                                })),
                        ))
                        .child(div().w(px(2.0))),
                );
        let wide = f32::from(window.viewport_size().width) >= PAGER_MIN_WINDOW;
        if !wide || (empty && self.folder.is_none()) {
            return bar.into_any_element();
        }
        let middle = match self.mode {
            Mode::Image if empty => return bar.into_any_element(),
            Mode::Image => self.render_pager(&palette, cx),
            Mode::Grid => self.render_folder_title(&palette),
        };
        // Centered on the whole window: the bar lays its controls out beside the window buttons,
        // so centering inside it would be off by half their width.
        div()
            .relative()
            .w_full()
            .flex_none()
            .child(bar)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(middle),
            )
            .into_any_element()
    }

    fn render_modes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let modes = [
            (Mode::Image, t!("mode.image"), IconName::Image),
            (Mode::Grid, t!("mode.grid"), IconName::LayoutGrid),
        ];
        let weak = cx.weak_entity();
        modes.into_iter().fold(
            SegmentedControl::new("modes"),
            |control, (mode, label, icon)| {
                let weak = weak.clone();
                control.item(
                    SegmentedItem::new(label)
                        .icon(icon)
                        .selected(self.mode == mode)
                        .on_click(move |_, cx| {
                            let _ = weak.update(cx, |this, cx| this.set_mode(mode, cx));
                        }),
                )
            },
        )
    }

    /// The name of the image and its place, between the arrows.
    fn render_pager(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(item) = self.gallery.current() else {
            return div().into_any_element();
        };
        let can = |by: isize| {
            self.gallery
                .neighbor(by, self.settings.wrap)
                .is_some_and(|index| index != self.gallery.index())
        };
        let place = t!(
            "view.place",
            index = self.gallery.index() + 1,
            count = self.gallery.len()
        );
        h_flex()
            .gap(px(6.0))
            .child(no_drag(
                title_button("pager-previous", IconName::ChevronLeft)
                    .tooltip(with_hint(t!("action.previous"), &PreviousImage, cx))
                    .disabled(!can(-1))
                    .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
            ))
            .child(
                h_flex()
                    .min_w(px(PAGER_NAME_MIN))
                    .max_w(px(PAGER_NAME_MAX))
                    .justify_center()
                    .gap(px(8.0))
                    .when(self.is_changed(item), |name| {
                        name.child(changed_dot(palette))
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(item.name.clone()),
                    )
                    .when(self.gallery.len() > 1, |name| {
                        name.child(
                            div()
                                .flex_none()
                                .text_size(px(12.0))
                                .text_color(palette.fg_muted)
                                .child(place),
                        )
                    }),
            )
            .child(no_drag(
                title_button("pager-next", IconName::ChevronRight)
                    .tooltip(with_hint(t!("action.next"), &NextImage, cx))
                    .disabled(!can(1))
                    .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
            ))
            .into_any_element()
    }

    fn render_folder_title(&self, palette: &Palette) -> AnyElement {
        h_flex()
            .max_w(px(PAGER_NAME_MAX))
            .gap(px(8.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.place_name()),
            )
            .when(!self.listing, |title| {
                title.child(
                    div()
                        .flex_none()
                        .text_size(px(12.0))
                        .text_color(palette.fg_muted)
                        .child(plural("grid.images", self.gallery.len())),
                )
            })
            .into_any_element()
    }

    /// The name of the folder on screen.
    pub(super) fn place_name(&self) -> String {
        match &self.folder {
            Some(folder) => name_of(folder),
            None if self.gallery.is_empty() => t!("switcher.none").into_owned(),
            None => t!("switcher.selection").into_owned(),
        }
    }

    fn render_more(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        let focus = self.focus.clone();
        Button::new("title-more")
            .ghost()
            .size(px(TITLE_BUTTON))
            .rounded(px(RADIUS_MD - 2.0))
            .text_color(palette.fg_muted)
            .icon(Icon::new(IconName::Ellipsis).with_size(px(TITLE_BUTTON_ICON)))
            .tooltip(t!("action.more"))
            .dropdown_menu(move |menu, window, cx| {
                let menu = menu.action_context(focus.clone());
                match weak.upgrade() {
                    Some(view) => {
                        let entries = view.read(cx).more_menu();
                        entries.render(menu, window, cx)
                    }
                    None => menu,
                }
            })
    }

    fn render_switcher(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        self.sync_switcher(cx);
        let trigger = Button::new("switcher")
            .ghost()
            .h(px(TITLE_BUTTON))
            .px_2()
            .rounded(px(RADIUS_MD - 2.0))
            .text_color(palette.fg)
            .icon(
                Icon::new(IconName::Folder)
                    .small()
                    .text_color(palette.fg_muted),
            )
            .child(
                div()
                    .max_w(px(SWITCHER_NAME_MAX))
                    .truncate()
                    .child(self.place_name()),
            )
            .dropdown_caret(true)
            .tooltip_with_action(t!("switcher.tooltip"), &OpenSwitcher, None);
        WorkspaceSwitcher::new("switcher-popover", &self.switcher).trigger(trigger)
    }

    /// Gives the switcher the folder, the recents and the labels in the current language. It only
    /// repaints when something changed.
    fn sync_switcher(&self, cx: &mut App) {
        let action = |id, icon, label: String, action: &dyn Action, cx: &App| {
            SwitcherAction::new(id, icon, label, hint(action, cx).unwrap_or_default())
        };
        let footer = vec![
            action(
                OPEN_FOLDER,
                IconName::FolderOpen,
                t!("action.open_folder").into_owned(),
                &OpenFolder,
                cx,
            ),
            action(
                OPEN_IMAGE,
                IconName::FileImage,
                t!("action.open_image").into_owned(),
                &OpenImage,
                cx,
            ),
        ];
        let groups = vec![SwitcherGroup::folders(
            t!("switcher.recents").into_owned(),
            self.recents.folders.clone(),
        )];
        let folder = self.folder.clone();
        self.switcher.update(cx, |switcher, cx| {
            switcher.set_placeholder(t!("switcher.placeholder").into_owned());
            switcher.set_current(folder, cx);
            switcher.set_groups(groups, cx);
            switcher.set_footer(footer, cx);
        });
    }

    pub(super) fn switcher_event(&mut self, event: &SwitcherEvent, cx: &mut Context<Self>) {
        match event {
            SwitcherEvent::Open(path) => {
                self.open_target(Target::Folder(path.clone()), cx);
            }
            SwitcherEvent::Forget(path) => {
                self.recents.remove(path);
                self.save_recents(cx);
                cx.notify();
            }
            SwitcherEvent::Action(id) => self.ask_to_open(id.as_ref() == OPEN_FOLDER, cx),
        }
    }
}

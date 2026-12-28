//! The Settings modal (`Ctrl+,`). Every control applies its change at once and saves it.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use ollada_core::Format;
use rust_i18n::t;
use telaio_ui::components::{
    Chip, GhostButton, LabeledRow, NumberStepper, SearchableSelect, SecondaryButton,
    SectionHeading, SegmentedControl, SegmentedItem, SelectHandle, SelectOption, SettingsCategory,
    SettingsLayout, ThemeCard, ThemePicker, on_pick, pick, select_state, set_options,
    settings_dialog, switch_halo,
};
use telaio_ui::fonts::font_options;

use crate::state::crumbs;
use crate::state::locale::{self, LanguageChoice};
use crate::state::settings::{
    self, Background, Choice, OpenZoom, QUALITY_RANGE, SECONDS_RANGE, Settings, ThemeChoice,
    UI_FONT_SIZE_RANGE, UI_FONT_SIZE_STEP, Wheel,
};
use crate::theme::{self, PaletteExt};

use super::logo::logo;
use super::root::AppView;

const ABOUT_ICON: f32 = 48.0;
const SELECT_WIDTH: f32 = 200.0;
const BUNDLED_FONT: &str = "Geist";

/// The parts of the modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Category {
    #[default]
    Appearance,
    Image,
    Slideshow,
    Files,
    Shortcuts,
    About,
}

impl Category {
    const ALL: [Category; 6] = [
        Category::Appearance,
        Category::Image,
        Category::Slideshow,
        Category::Files,
        Category::Shortcuts,
        Category::About,
    ];

    fn icon(self) -> IconName {
        match self {
            Category::Appearance => IconName::Palette,
            Category::Image => IconName::Image,
            Category::Slideshow => IconName::Play,
            Category::Files => IconName::FileImage,
            Category::Shortcuts => IconName::Keyboard,
            Category::About => IconName::Info,
        }
    }

    fn label(self) -> SharedString {
        let label = match self {
            Category::Appearance => t!("settings.category.appearance"),
            Category::Image => t!("settings.category.image"),
            Category::Slideshow => t!("settings.category.slideshow"),
            Category::Files => t!("settings.category.files"),
            Category::Shortcuts => t!("settings.category.shortcuts"),
            Category::About => t!("settings.category.about"),
        };
        label.into_owned().into()
    }

    /// The part a debug hook asks for: `settings-about`.
    pub(super) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "settings" | "settings-appearance" => Category::Appearance,
            "settings-image" => Category::Image,
            "settings-slideshow" => Category::Slideshow,
            "settings-files" => Category::Files,
            "settings-shortcuts" => Category::Shortcuts,
            "settings-about" => Category::About,
            _ => return None,
        })
    }
}

/// What the modal needs while it is open.
#[derive(Default)]
pub(super) struct SettingsPage {
    pub category: Category,
    scroll: ScrollHandle,
    selects: Option<Selects>,
}

struct Selects {
    language: SelectHandle,
    font: SelectHandle,
    installed: Vec<String>,
    _picked: [Subscription; 2],
}

impl AppView {
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        self.settings_page.scroll.set_offset(Point::default());
        self.settings_page.selects = Some(self.new_selects(window, cx));
        let weak = cx.weak_entity();
        window.open_dialog(cx, move |dialog, window, _| {
            let weak = weak.clone();
            settings_dialog(dialog, window, move |_, cx| {
                weak.upgrade().map_or_else(
                    || div().into_any_element(),
                    |view| view.update(cx, |view, cx| view.render_settings(cx)),
                )
            })
        });
    }

    fn new_selects(&self, window: &mut Window, cx: &mut Context<Self>) -> Selects {
        let installed = cx.text_system().all_font_names();
        let key = language_key(self.settings.language);
        let language = select_state(languages(), Some(key), false, window, cx);
        let font = select_state(
            fonts(&installed, &self.settings.ui_font),
            Some(&self.settings.ui_font),
            true,
            window,
            cx,
        );
        let language_picked = on_pick(&language, window, cx, |view, key, window, cx| {
            if let Some(choice) = LanguageChoice::parse(key) {
                locale::apply(locale::resolve(choice));
                view.change(window, cx, |settings| settings.language = choice);
                view.relabel_selects(window, cx);
            }
        });
        let font_picked = on_pick(&font, window, cx, |view, name, window, cx| {
            let name = name.to_string();
            view.change(window, cx, |settings| settings.ui_font = name);
        });
        Selects {
            language,
            font,
            installed,
            _picked: [language_picked, font_picked],
        }
    }

    /// The lists in the language of now, with the values of now.
    fn relabel_selects(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(selects) = &self.settings_page.selects {
            let font = &self.settings.ui_font;
            set_options(&selects.language, languages(), false, window, cx);
            let key = language_key(self.settings.language);
            pick(&selects.language, key, window, cx);
            let options = fonts(&selects.installed, font);
            set_options(&selects.font, options, true, window, cx);
            pick(&selects.font, font, window, cx);
        }
    }

    /// Changes the settings, applies them to everything that reads them and saves them.
    fn change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Settings),
    ) {
        let color = self.settings.color_profile;
        change(&mut self.settings);
        theme::apply_settings(cx, &self.settings);
        telaio_ui::ThemeChoice::from(self.settings.theme).apply(Some(window), cx);
        let check = self.settings.check_updates;
        self.updater
            .update(cx, |updater, cx| updater.set_check_setting(check, cx));
        if self.settings.color_profile != color {
            self.reset_thumbnails(cx);
        }
        self.read_pictures(cx);
        self.save_settings(cx);
        cx.refresh_windows();
        cx.notify();
    }

    fn reset_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |settings| {
            // What the modal does not show is not reset by it.
            *settings = Settings {
                log_level: settings.log_level,
                grid_size: settings.grid_size,
                show_film: settings.show_film,
                sort: settings.sort,
                ..Settings::default()
            }
        });
        locale::apply(locale::resolve(self.settings.language));
        self.relabel_selects(window, cx);
    }

    fn render_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let category = self.settings_page.category;
        let sections = match category {
            Category::Appearance => self.appearance_sections(cx),
            Category::Image => self.image_sections(cx),
            Category::Slideshow => self.slideshow_sections(cx),
            Category::Files => self.file_sections(cx),
            Category::Shortcuts => self.shortcut_sections(cx),
            Category::About => self.about_sections(cx),
        };
        let selected = Category::ALL
            .iter()
            .position(|other| *other == category)
            .unwrap_or(0);
        let weak = cx.weak_entity();
        let path = settings::settings_path();
        let shown = path
            .as_deref()
            .map(|path| crumbs::short(path, self.home.as_deref()))
            .unwrap_or_default();
        let mono = cx.theme().mono_font_family.clone();
        SettingsLayout::new("settings")
            .title(t!("settings.title"))
            .categories(
                Category::ALL
                    .map(|category| SettingsCategory::new(category.icon(), category.label())),
            )
            .selected(selected)
            .on_select(move |index, _, cx| {
                let _ = weak.update(cx, |view, cx| {
                    if let Some(category) = Category::ALL.get(index) {
                        view.settings_page.category = *category;
                        view.settings_page.scroll.set_offset(Point::default());
                        cx.notify();
                    }
                });
            })
            .scroll_handle(self.settings_page.scroll.clone())
            .heading(category.label())
            .sections(sections)
            .footer(
                div()
                    .font_family(mono)
                    .text_size(px(11.5))
                    .text_color(cx.palette().fg_muted)
                    .max_w(px(240.0))
                    .truncate()
                    .child(shown),
                h_flex()
                    .gap(px(8.0))
                    .child(
                        GhostButton::new("settings-reset", t!("settings.reset")).on_click(
                            cx.listener(|view, _, window, cx| view.reset_settings(window, cx)),
                        ),
                    )
                    .children(path.map(|path| {
                        SecondaryButton::new("settings-file", t!("settings.open_file"))
                            .icon(IconName::ExternalLink)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                // A first run has not written it yet.
                                settings::save_settings(&view.settings);
                                cx.open_with_system(&path);
                            }))
                    })),
            )
            .into_any_element()
    }

    fn appearance_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = &self.settings;
        let cards = [
            (ThemeChoice::System, "theme-system"),
            (ThemeChoice::Light, "theme-light"),
            (ThemeChoice::Dark, "theme-dark"),
        ]
        .map(|(choice, id)| {
            ThemeCard::new(id, choice.into())
                .selected(choice == settings.theme)
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.change(window, cx, |settings| settings.theme = choice)
                }))
        });
        let weak = cx.weak_entity();
        let picker = ThemePicker::new("settings-color-theme", settings.color_theme).on_select(
            move |theme, window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.change(window, cx, |settings| settings.color_theme = theme)
                });
            },
        );
        let size = self
            .stepper(
                "settings-font-size",
                settings.ui_font_size,
                cx,
                |s, value| s.ui_font_size = value,
            )
            .step(UI_FONT_SIZE_STEP)
            .range(*UI_FONT_SIZE_RANGE.start(), *UI_FONT_SIZE_RANGE.end())
            .format(|value| format!("{value} px"));
        let mut rows = section(None);
        if let Some(selects) = &self.settings_page.selects {
            rows = rows
                .child(
                    LabeledRow::new(
                        t!("settings.language"),
                        SearchableSelect::new("settings-language", &selects.language)
                            .width(SELECT_WIDTH),
                    )
                    .description(t!("settings.language_detail")),
                )
                .child(LabeledRow::new(
                    t!("settings.font"),
                    SearchableSelect::new("settings-font", &selects.font).width(SELECT_WIDTH),
                ));
        }
        rows = rows.child(LabeledRow::new(t!("settings.font_size"), size));
        if cfg!(target_os = "linux") {
            rows = rows.child(LabeledRow::new(
                t!("settings.rounded_corners"),
                self.toggle("rounded-corners", settings.rounded_corners, cx, |s, on| {
                    s.rounded_corners = on
                }),
            ));
        }
        vec![
            section(Some(t!("settings.mode").into()))
                .child(h_flex().gap(px(12.0)).children(cards))
                .into_any_element(),
            section(Some(t!("settings.color_theme").into()))
                .child(picker)
                .into_any_element(),
            rows.into_any_element(),
        ]
    }

    fn image_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = &self.settings;
        let open = self.choices(
            "settings-open",
            settings.open_zoom,
            |choice| match choice {
                OpenZoom::Fit => t!("settings.open.fit"),
                OpenZoom::Actual => t!("settings.open.actual"),
                OpenZoom::Keep => t!("settings.open.keep"),
            },
            |s, choice| s.open_zoom = choice,
            cx,
        );
        let wheel = self.choices(
            "settings-wheel",
            settings.wheel,
            |choice| match choice {
                Wheel::Zoom => t!("settings.wheel.zoom"),
                Wheel::Step => t!("settings.wheel.step"),
            },
            |s, choice| s.wheel = choice,
            cx,
        );
        let background = self.choices(
            "settings-background",
            settings.background,
            |choice| match choice {
                Background::Theme => t!("settings.background.theme"),
                Background::Black => t!("settings.background.black"),
                Background::White => t!("settings.background.white"),
            },
            |s, choice| s.background = choice,
            cx,
        );
        vec![
            section(None)
                .child(
                    LabeledRow::new(t!("settings.open"), open)
                        .description(t!("settings.open_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.enlarge"),
                        self.toggle("enlarge", settings.enlarge_small, cx, |s, on| {
                            s.enlarge_small = on
                        }),
                    )
                    .description(t!("settings.enlarge_detail")),
                )
                .child(
                    LabeledRow::new(t!("settings.wheel"), wheel)
                        .description(t!("settings.wheel_detail")),
                )
                .child(
                    LabeledRow::new(t!("settings.background"), background)
                        .description(t!("settings.background_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.checkerboard"),
                        self.toggle("checkerboard", settings.checkerboard, cx, |s, on| {
                            s.checkerboard = on
                        }),
                    )
                    .description(t!("settings.checkerboard_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.color_profile"),
                        self.toggle("color-profile", settings.color_profile, cx, |s, on| {
                            s.color_profile = on
                        }),
                    )
                    .description(t!("settings.color_profile_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.wrap"),
                        self.toggle("wrap", settings.wrap, cx, |s, on| s.wrap = on),
                    )
                    .description(t!("settings.wrap_detail")),
                )
                .into_any_element(),
        ]
    }

    fn slideshow_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = &self.settings;
        let seconds = self
            .stepper(
                "settings-seconds",
                settings.slideshow_seconds,
                cx,
                |s, value| s.slideshow_seconds = value,
            )
            .step(1.0)
            .range(*SECONDS_RANGE.start(), *SECONDS_RANGE.end())
            .format(|value| format!("{value} s"));
        vec![
            section(None)
                .child(LabeledRow::new(t!("settings.seconds"), seconds))
                .child(
                    LabeledRow::new(
                        t!("settings.repeat"),
                        self.toggle("repeat", settings.slideshow_repeat, cx, |s, on| {
                            s.slideshow_repeat = on
                        }),
                    )
                    .description(t!("settings.repeat_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.names"),
                        self.toggle("names", settings.slideshow_names, cx, |s, on| {
                            s.slideshow_names = on
                        }),
                    )
                    .description(t!("settings.names_detail")),
                )
                .into_any_element(),
        ]
    }

    fn file_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = &self.settings;
        let quality = self
            .stepper("settings-quality", settings.jpeg_quality, cx, |s, value| {
                s.jpeg_quality = value
            })
            .step(1.0)
            .range(*QUALITY_RANGE.start(), *QUALITY_RANGE.end())
            .format(|value| format!("{value}"));
        vec![
            section(Some(t!("settings.formats").into()))
                .child(
                    h_flex().flex_wrap().gap(px(6.0)).children(
                        Format::ALL.map(|format| Chip::new(format.name(), format.name())),
                    ),
                )
                .into_any_element(),
            section(None)
                .child(
                    LabeledRow::new(t!("settings.quality"), quality)
                        .description(t!("settings.quality_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.keep_data"),
                        self.toggle("keep-data", settings.keep_data, cx, |s, on| {
                            s.keep_data = on
                        }),
                    )
                    .description(t!("settings.keep_data_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.confirm_trash"),
                        self.toggle("confirm-trash", settings.confirm_trash, cx, |s, on| {
                            s.confirm_trash = on
                        }),
                    )
                    .description(t!("settings.confirm_trash_detail")),
                )
                .into_any_element(),
        ]
    }

    fn shortcut_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            section(None)
                .child(
                    LabeledRow::new(
                        t!("action.shortcuts"),
                        SecondaryButton::new("settings-shortcuts", t!("settings.see_shortcuts"))
                            .icon(IconName::Keyboard)
                            .on_click(cx.listener(|view, _, window, cx| {
                                window.close_dialog(cx);
                                view.open_shortcuts(window, cx);
                            })),
                    )
                    .description(t!("settings.shortcuts_detail")),
                )
                .into_any_element(),
        ]
    }

    fn about_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let platform = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
        let mono = cx.theme().mono_font_family.clone();
        let palette = cx.palette();
        let header = telaio_app::about::header_with_logo(
            &ollada_cli::display_identity(),
            &platform,
            &palette,
            &mono,
            logo(ABOUT_ICON).into_any_element(),
        );
        let mut sections = vec![header];
        if self.updater.read(cx).enabled() {
            let check = self.toggle("check-updates", self.settings.check_updates, cx, |s, on| {
                s.check_updates = on
            });
            let now = SecondaryButton::new("check-now", t!("about.check_now"))
                .icon(IconName::RefreshCw)
                .on_click(cx.listener(|view, _, window, cx| view.check_for_updates(window, cx)));
            sections.push(
                section(Some(t!("about.updates").into()))
                    .child(LabeledRow::new(t!("about.check"), check))
                    .child(LabeledRow::new(t!("about.look"), now))
                    .into_any_element(),
            );
        }
        sections.push(
            div()
                .text_color(palette.fg_muted)
                .child(t!("about.detail"))
                .into_any_element(),
        );
        sections
    }

    /// A switch that sets one field.
    fn toggle(
        &self,
        id: &'static str,
        on: bool,
        cx: &mut Context<Self>,
        set: fn(&mut Settings, bool),
    ) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        switch_halo(
            SharedString::from(format!("{id}-halo")),
            Switch::new(id).checked(on).on_click(move |on, window, cx| {
                let on = *on;
                let _ = weak.update(cx, |view, cx| {
                    view.change(window, cx, |settings| set(settings, on))
                });
            }),
            &cx.palette(),
        )
    }

    /// A number that sets one field.
    fn stepper(
        &self,
        id: &'static str,
        value: f32,
        cx: &mut Context<Self>,
        set: fn(&mut Settings, f32),
    ) -> NumberStepper {
        let weak = cx.weak_entity();
        NumberStepper::new(id, value).on_change(move |value, window, cx| {
            let _ = weak.update(cx, |view, cx| {
                view.change(window, cx, |settings| set(settings, value))
            });
        })
    }

    /// The values of a setting side by side.
    fn choices<T: Choice>(
        &self,
        id: &'static str,
        current: T,
        label: fn(T) -> std::borrow::Cow<'static, str>,
        set: fn(&mut Settings, T),
        cx: &mut Context<Self>,
    ) -> SegmentedControl {
        T::ALL
            .iter()
            .fold(SegmentedControl::new(id), |control, (choice, _)| {
                let (weak, choice) = (cx.weak_entity(), *choice);
                control.item(
                    SegmentedItem::new(label(choice).into_owned())
                        .selected(choice == current)
                        .on_click(move |window, cx| {
                            let _ = weak.update(cx, |view, cx| {
                                view.change(window, cx, |settings| set(settings, choice))
                            });
                        }),
                )
            })
    }
}

fn section(title: Option<SharedString>) -> Div {
    v_flex()
        .gap(px(14.0))
        .children(title.map(SectionHeading::new))
}

fn language_key(choice: LanguageChoice) -> &'static str {
    choice.language().map_or("auto", |language| language.code())
}

fn languages() -> Vec<SelectOption> {
    LanguageChoice::ALL
        .into_iter()
        .map(|choice| {
            let label = match choice.language() {
                Some(language) => language.native_name().to_string(),
                None => t!("settings.automatic").into_owned(),
            };
            SelectOption::new(language_key(choice), label)
        })
        .collect()
}

fn fonts(installed: &[String], current: &str) -> Vec<SelectOption> {
    font_options(BUNDLED_FONT, installed, current)
        .into_iter()
        .map(|name| {
            let label = match name == BUNDLED_FONT {
                true => t!("settings.font_bundled", name = name.as_str()).into_owned(),
                false => name.clone(),
            };
            SelectOption::new(name, label)
        })
        .collect()
}

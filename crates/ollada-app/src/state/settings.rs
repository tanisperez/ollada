//! The settings, persisted to `<OS config dir>/ollada/settings.toml` and applied live: every change
//! made in the Settings view writes the file at once.

use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use ollada_core::{SortKey, Sorting};
use serde::Serialize;
use telaio_ui::ColorTheme;

use super::config::config_dir;
use super::locale::LanguageChoice;

pub use telaio_app::logging::LogLevel;

/// The settings file, relative to the config directory.
const SETTINGS_FILE: &str = "settings.toml";

/// Valid range of [`Settings::ui_font_size`], in points, and its step.
pub const UI_FONT_SIZE_RANGE: RangeInclusive<f32> = 11.0..=16.0;
pub const UI_FONT_SIZE_STEP: f32 = 1.0;
/// Valid range of [`Settings::grid_size`], in logical pixels.
pub const GRID_SIZE_RANGE: RangeInclusive<f32> = 120.0..=320.0;
/// Valid range of [`Settings::slideshow_seconds`].
pub const SECONDS_RANGE: RangeInclusive<f32> = 1.0..=60.0;
/// Valid range of [`Settings::jpeg_quality`].
pub const QUALITY_RANGE: RangeInclusive<f32> = 50.0..=100.0;

/// A setting with a few values, each with a name in the file.
pub trait Choice: Copy + PartialEq + 'static {
    /// In the order of the interface.
    const ALL: &'static [(Self, &'static str)];

    fn key(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(choice, _)| *choice == self)
            .map_or("", |(_, key)| *key)
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, key)| key.eq_ignore_ascii_case(text))
            .map(|(choice, _)| *choice)
    }
}

fn as_key<S: serde::Serializer>(choice: &impl Choice, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(choice.key())
}

/// Which theme mode the app follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    /// Follow the light or dark setting of the system.
    #[default]
    System,
    Light,
    Dark,
}

impl Choice for ThemeChoice {
    const ALL: &'static [(Self, &'static str)] = &[
        (ThemeChoice::System, "system"),
        (ThemeChoice::Light, "light"),
        (ThemeChoice::Dark, "dark"),
    ];
}

impl From<ThemeChoice> for telaio_ui::ThemeChoice {
    fn from(choice: ThemeChoice) -> Self {
        match choice {
            ThemeChoice::System => telaio_ui::ThemeChoice::System,
            ThemeChoice::Light => telaio_ui::ThemeChoice::Light,
            ThemeChoice::Dark => telaio_ui::ThemeChoice::Dark,
        }
    }
}

/// The zoom of the next image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpenZoom {
    #[default]
    Fit,
    Actual,
    /// The one of the image before.
    Keep,
}

impl Choice for OpenZoom {
    const ALL: &'static [(Self, &'static str)] = &[
        (OpenZoom::Fit, "fit"),
        (OpenZoom::Actual, "actual"),
        (OpenZoom::Keep, "keep"),
    ];
}

/// What the wheel does. With Ctrl, the other thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Wheel {
    #[default]
    Zoom,
    Step,
}

impl Choice for Wheel {
    const ALL: &'static [(Self, &'static str)] = &[(Wheel::Zoom, "zoom"), (Wheel::Step, "step")];
}

/// What surrounds the image in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Background {
    #[default]
    Theme,
    Black,
    White,
}

impl Choice for Background {
    const ALL: &'static [(Self, &'static str)] = &[
        (Background::Theme, "theme"),
        (Background::Black, "black"),
        (Background::White, "white"),
    ];
}

/// Writes a color theme as its key (`blue_moon`, `indigo`, `graphite`).
fn color_theme<S: serde::Serializer>(theme: &ColorTheme, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(theme.key())
}

/// Writes an order as `name`, or `-name` for the descending one.
fn sorting<S: serde::Serializer>(sorting: &Sorting, to: S) -> Result<S::Ok, S::Error> {
    let sign = if sorting.descending { "-" } else { "" };
    to.serialize_str(&format!("{sign}{}", sorting.key.key()))
}

impl Choice for SortKey {
    const ALL: &'static [(Self, &'static str)] = &[
        (SortKey::Name, "name"),
        (SortKey::Modified, "modified"),
        (SortKey::Size, "size"),
    ];
}

fn parse_sorting(text: &str) -> Option<Sorting> {
    let name = text.strip_prefix('-');
    Some(Sorting {
        key: Choice::parse(name.unwrap_or(text))?,
        descending: name.is_some(),
    })
}

/// User configurable settings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Settings {
    /// The UI language: the system's or a fixed one.
    pub language: LanguageChoice,
    #[serde(serialize_with = "as_key")]
    pub theme: ThemeChoice,
    #[serde(serialize_with = "color_theme")]
    pub color_theme: ColorTheme,
    /// Linux: whether Ollada rounds the corners of its window. Windows draws them.
    pub rounded_corners: bool,
    pub ui_font: String,
    /// In points, clamped to [`UI_FONT_SIZE_RANGE`].
    pub ui_font_size: f32,
    #[serde(serialize_with = "as_key")]
    pub open_zoom: OpenZoom,
    /// Whether fitting an image smaller than the window makes it larger.
    pub enlarge_small: bool,
    #[serde(serialize_with = "as_key")]
    pub wheel: Wheel,
    #[serde(serialize_with = "as_key")]
    pub background: Background,
    /// Whether a checkerboard shows behind the transparent parts.
    pub checkerboard: bool,
    /// Whether the color profile of the image is applied.
    pub color_profile: bool,
    /// Whether the first image comes after the last one.
    pub wrap: bool,
    /// The seconds each image shows, clamped to [`SECONDS_RANGE`].
    pub slideshow_seconds: f32,
    /// Whether the slideshow starts again at the end.
    pub slideshow_repeat: bool,
    /// Whether the full screen shows the name and the date with the controls.
    pub slideshow_names: bool,
    /// Clamped to [`QUALITY_RANGE`].
    pub jpeg_quality: f32,
    /// Whether saving keeps the date, the camera and the place of the photo.
    pub keep_data: bool,
    pub confirm_trash: bool,
    pub show_film: bool,
    /// The narrowest an image of the grid can be, clamped to [`GRID_SIZE_RANGE`].
    pub grid_size: f32,
    #[serde(serialize_with = "sorting")]
    pub sort: Sorting,
    /// Whether Ollada looks for a new version, in the builds with the updater.
    pub check_updates: bool,
    pub log_level: LogLevel,
}

impl Default for Settings {
    fn default() -> Self {
        let fonts = telaio_ui::Fonts::default();
        Settings {
            language: LanguageChoice::default(),
            theme: ThemeChoice::default(),
            // Its grays do not tint how the colors of a photo look.
            color_theme: ColorTheme::Graphite,
            rounded_corners: true,
            ui_font: fonts.ui_family.to_string(),
            ui_font_size: fonts.ui_size,
            open_zoom: OpenZoom::default(),
            enlarge_small: false,
            wheel: Wheel::default(),
            background: Background::default(),
            checkerboard: true,
            color_profile: true,
            wrap: false,
            slideshow_seconds: 5.0,
            slideshow_repeat: true,
            slideshow_names: true,
            jpeg_quality: 92.0,
            keep_data: true,
            confirm_trash: false,
            show_film: true,
            grid_size: 210.0,
            sort: Sorting::default(),
            check_updates: true,
            log_level: LogLevel::default(),
        }
    }
}

/// Loads the settings, the defaults for what is missing or wrong.
pub fn load_settings() -> Settings {
    config_dir().map_or_else(Settings::default, |base| read_settings(&base))
}

/// Writes the settings. Failures are logged: the change stays applied for this session.
pub fn save_settings(settings: &Settings) {
    if let Some(base) = config_dir() {
        write_settings(&base, settings);
    }
}

fn write_settings(base: &Path, settings: &Settings) {
    let result = toml::to_string_pretty(settings)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            fs::create_dir_all(base).map_err(|error| error.to_string())?;
            fs::write(base.join(SETTINGS_FILE), text).map_err(|error| error.to_string())
        });
    if let Err(error) = result {
        log::warn!("could not save {SETTINGS_FILE}: {error}");
    }
}

/// The path of the settings file, `None` when the config directory is unknown.
pub fn settings_path() -> Option<PathBuf> {
    config_dir().map(|base| base.join(SETTINGS_FILE))
}

fn read_settings(base: &Path) -> Settings {
    fs::read_to_string(base.join(SETTINGS_FILE))
        .map_or_else(|_| Settings::default(), |content| parse_settings(&content))
}

/// Reads each field on its own: a wrong one falls back to its default instead of discarding the
/// whole file, and an unknown key is ignored.
fn parse_settings(content: &str) -> Settings {
    let mut settings = Settings::default();
    let Ok(table) = content.parse::<toml::Table>() else {
        log::warn!("{SETTINGS_FILE} is not valid TOML, using the defaults");
        return settings;
    };
    let text = |key: &str| table.get(key).and_then(toml::Value::as_str);
    let flag = |key: &str| table.get(key).and_then(toml::Value::as_bool);
    let number = |key: &str, range: RangeInclusive<f32>| {
        let value = table.get(key)?;
        let value = value
            .as_float()
            .or_else(|| value.as_integer().map(|value| value as f64))? as f32;
        value
            .is_finite()
            .then(|| value.clamp(*range.start(), *range.end()))
    };
    fn set<T>(field: &mut T, value: Option<T>) {
        if let Some(value) = value {
            *field = value;
        }
    }
    fn choice<T: Choice>(text: Option<&str>) -> Option<T> {
        text.and_then(T::parse)
    }
    let s = &mut settings;
    set(
        &mut s.language,
        text("language").and_then(LanguageChoice::parse),
    );
    set(&mut s.theme, choice(text("theme")));
    set(
        &mut s.color_theme,
        text("color_theme").and_then(ColorTheme::parse),
    );
    set(&mut s.rounded_corners, flag("rounded_corners"));
    let font = text("ui_font").filter(|name| !name.trim().is_empty());
    set(&mut s.ui_font, font.map(str::to_string));
    set(
        &mut s.ui_font_size,
        number("ui_font_size", UI_FONT_SIZE_RANGE),
    );
    set(&mut s.open_zoom, choice(text("open_zoom")));
    set(&mut s.enlarge_small, flag("enlarge_small"));
    set(&mut s.wheel, choice(text("wheel")));
    set(&mut s.background, choice(text("background")));
    set(&mut s.checkerboard, flag("checkerboard"));
    set(&mut s.color_profile, flag("color_profile"));
    set(&mut s.wrap, flag("wrap"));
    set(
        &mut s.slideshow_seconds,
        number("slideshow_seconds", SECONDS_RANGE),
    );
    set(&mut s.slideshow_repeat, flag("slideshow_repeat"));
    set(&mut s.slideshow_names, flag("slideshow_names"));
    set(&mut s.jpeg_quality, number("jpeg_quality", QUALITY_RANGE));
    set(&mut s.keep_data, flag("keep_data"));
    set(&mut s.confirm_trash, flag("confirm_trash"));
    set(&mut s.show_film, flag("show_film"));
    set(&mut s.grid_size, number("grid_size", GRID_SIZE_RANGE));
    set(&mut s.sort, text("sort").and_then(parse_sorting));
    set(&mut s.check_updates, flag("check_updates"));
    set(
        &mut s.log_level,
        text("log_level").and_then(LogLevel::parse),
    );
    settings
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn saved_settings_read_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_settings(dir.path()), Settings::default());
        // Every field away from its default, so one that is not read fails here.
        let settings = Settings {
            language: LanguageChoice::parse("gl").unwrap(),
            theme: ThemeChoice::Dark,
            color_theme: ColorTheme::Indigo,
            rounded_corners: false,
            ui_font: "Inter".into(),
            ui_font_size: 15.0,
            open_zoom: OpenZoom::Keep,
            enlarge_small: true,
            wheel: Wheel::Step,
            background: Background::Black,
            checkerboard: false,
            color_profile: false,
            wrap: true,
            slideshow_seconds: 12.0,
            slideshow_repeat: false,
            slideshow_names: false,
            jpeg_quality: 80.0,
            keep_data: false,
            confirm_trash: true,
            show_film: false,
            grid_size: 180.0,
            sort: Sorting {
                key: SortKey::Modified,
                descending: true,
            },
            check_updates: false,
            log_level: LogLevel::Debug,
        };
        write_settings(dir.path(), &settings);
        assert_eq!(read_settings(dir.path()), settings);
    }

    #[test]
    fn a_wrong_field_does_not_discard_the_others() {
        let settings = parse_settings(
            "wheel = \"step\"\nsort = \"weight\"\ngrid_size = 9000\nwrap = \"yes\"\nnew = 1\n",
        );
        assert_eq!(settings.wheel, Wheel::Step);
        assert_eq!(settings.sort, Sorting::default());
        assert_eq!(settings.grid_size, *GRID_SIZE_RANGE.end());
        assert!(!settings.wrap);
        assert_eq!(parse_settings("not toml at all"), Settings::default());
    }

    #[test]
    fn graphite_is_the_default() {
        assert_eq!(Settings::default().color_theme.key(), "graphite");
    }
}

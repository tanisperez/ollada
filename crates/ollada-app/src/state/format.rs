//! Sizes, dates and camera values as text, in the language of the app.

use std::time::SystemTime;

use chrono::{DateTime, Datelike, Local, NaiveDateTime, Timelike};
use ollada_core::{Edit, Turn};
use rust_i18n::t;
use telaio_app::number::{format_decimal, format_integer};

/// `4,2 MB`, in powers of 1000 as the file managers of Linux.
pub fn bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    // 999.5 would round to 1000 of this unit: it is 1 of the next one.
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    let decimals = usize::from(unit > 1 && value < 99.95);
    format!("{} {}", format_decimal(value, decimals), UNITS[unit])
}

/// `3600 × 2400`.
pub fn dimensions((width, height): (u32, u32)) -> String {
    format!("{width} \u{d7} {height}")
}

/// `8,6 MP`.
pub fn megapixels((width, height): (u32, u32)) -> String {
    let millions = f64::from(width) * f64::from(height) / 1e6;
    format!("{} MP", format_decimal(millions, 1))
}

/// `16 Aug 2026, 21:38`.
pub fn date(time: NaiveDateTime) -> String {
    let months = t!("date.months");
    let month = months
        .split(' ')
        .nth(time.month0() as usize)
        .unwrap_or_default();
    let (day, year) = (time.day(), time.year());
    format!("{day} {month} {year}, {}:{:02}", time.hour(), time.minute())
}

pub fn system_date(time: SystemTime) -> String {
    date(DateTime::<Local>::from(time).naive_local())
}

/// `1/250 s`, or `6 s` for a long one.
pub fn exposure(seconds: f64) -> String {
    match seconds < 0.3 {
        true => format!("1/{} s", (1.0 / seconds).round()),
        false => format!(
            "{} s",
            format_decimal(seconds, usize::from(seconds.fract() > 0.05))
        ),
    }
}

/// `f/5,6`.
pub fn aperture(number: f64) -> String {
    format!(
        "f/{}",
        format_decimal(number, usize::from(number.fract() > 0.05))
    )
}

/// `25 %` or `25%`, as each language writes it.
pub fn percent(scale: f32) -> String {
    let value = scale * 100.0;
    let number = match value < 9.95 {
        true => format_decimal(f64::from(value), 1),
        false => format_integer(value.round() as u64),
    };
    t!("zoom.percent", value = number).into_owned()
}

/// `Rotated and cropped`: what the pending changes of an image do, in the order they apply.
pub fn changes(edit: &Edit) -> String {
    let turn = match (edit.turn.mirrored(), edit.turn.quarters()) {
        (false, 0) => None,
        (false, _) => Some(t!("change.rotated")),
        (true, 0) => Some(t!("change.flipped")),
        (true, _) if edit.turn == Turn::FLIP_DOWN => Some(t!("change.flipped")),
        (true, _) => Some(t!("change.rotated_and_flipped")),
    };
    let all: Vec<String> = [
        turn,
        edit.crop.map(|_| t!("change.cropped")),
        edit.size.map(|_| t!("change.resized")),
    ]
    .into_iter()
    .flatten()
    .map(|text| text.into_owned())
    .collect();
    all.join(", ")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use chrono::NaiveDate;
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn camera_values_read_as_photographers_write_them() {
        assert_eq!(exposure(0.004), "1/250 s");
        assert_eq!(exposure(6.0), "6 s");
        assert_eq!(exposure(0.5), "0.5 s");
        assert_eq!(aperture(5.6), "f/5.6");
        assert_eq!(aperture(8.0), "f/8");
    }

    #[test]
    fn sizes_and_dates() {
        assert_eq!(bytes(4_100_000), "4.1 MB");
        assert_eq!(bytes(999), "999 B");
        assert_eq!(megapixels((3600, 2400)), "8.6 MP");
        let day = NaiveDate::from_ymd_opt(2026, 8, 16).unwrap();
        assert_eq!(date(day.and_hms_opt(7, 5, 0).unwrap()), "16 Aug 2026, 7:05");
        assert_eq!(percent(0.25), "25%");
        assert_eq!(percent(0.042), "4.2%");
    }

    #[test]
    fn the_changes_are_listed() {
        let size = (400, 300);
        let edit = Edit::default()
            .turned(Turn::RIGHT, size)
            .resized((30, 40), size);
        assert_eq!(changes(&edit), "rotated, resized");
    }

    #[test]
    fn every_language_has_twelve_months() {
        for language in super::super::locale::Language::ALL {
            let months = t!("date.months", locale = language.code());
            assert_eq!(months.split(' ').count(), 12, "{}", language.code());
        }
    }
}

//! What a file says about its image: the size, the color profile and the camera data.

use std::path::Path;

use chrono::NaiveDateTime;
use exif::{Exif, In, Tag, Value};
use image::{ColorType, ImageDecoder};
use moxcms::{ColorProfile, ProfileText};
use ollada_core::{Format, Turn};

use crate::ImageError;

/// The details of an image. What the file does not say is `None`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Info {
    /// As it shows, turned as the camera was held.
    pub size: (u32, u32),
    /// The name of the color profile.
    pub profile: Option<String>,
    /// The bits of each color.
    pub bits: Option<u8>,
    /// When the photo was taken, in the time of the camera.
    pub taken: Option<NaiveDateTime>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    /// In seconds.
    pub exposure: Option<f64>,
    pub aperture: Option<f64>,
    pub iso: Option<u32>,
    /// In millimeters.
    pub focal: Option<f64>,
}

impl Info {
    /// Whether the camera left something to show.
    pub fn has_camera(&self) -> bool {
        self.camera.is_some()
            || self.lens.is_some()
            || self.exposure.is_some()
            || self.aperture.is_some()
            || self.iso.is_some()
            || self.focal.is_some()
    }
}

/// Reads the details of an image without decoding its pixels.
pub fn read(path: &Path) -> Result<Info, ImageError> {
    if Format::of(path) == Some(Format::Svg) {
        // Its size comes with the drawing.
        return Ok(Info::default());
    }
    let mut decoder = crate::decode::reader(path)?.into_decoder()?;
    let turn = decoder
        .orientation()
        .map_or(Turn::NONE, |found| Turn::from_exif(found.to_exif().into()));
    let color = decoder.color_type();
    let profile = decoder
        .icc_profile()
        .ok()
        .flatten()
        .and_then(|bytes| ColorProfile::new_from_slice(&bytes).ok())
        .and_then(|profile| name(&profile));
    let mut info = Info {
        size: turn.size(decoder.dimensions()),
        profile,
        bits: Some(match color {
            ColorType::L16 | ColorType::La16 | ColorType::Rgb16 | ColorType::Rgba16 => 16,
            ColorType::Rgb32F | ColorType::Rgba32F => 32,
            _ => 8,
        }),
        ..Info::default()
    };
    if let Ok(Some(bytes)) = decoder.exif_metadata() {
        match exif::Reader::new().read_raw(bytes) {
            Ok(exif) => fill(&mut info, &exif),
            Err(error) => log::debug!("the camera data cannot be read: {error}"),
        }
    }
    Ok(info)
}

fn fill(info: &mut Info, exif: &Exif) {
    let text = |tag| match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(parts) => {
            let text = String::from_utf8_lossy(parts.first()?);
            let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
            (!text.is_empty()).then(|| text.to_string())
        }
        _ => None,
    };
    let number = |tag| {
        let value = match &exif.get_field(tag, In::PRIMARY)?.value {
            Value::Rational(values) => values.first()?.to_f64(),
            value => f64::from(value.get_uint(0)?),
        };
        (value.is_finite() && value > 0.0).then_some(value)
    };
    info.taken = text(Tag::DateTimeOriginal)
        .or_else(|| text(Tag::DateTime))
        .and_then(|text| NaiveDateTime::parse_from_str(&text, "%Y:%m:%d %H:%M:%S").ok());
    info.camera = match (text(Tag::Make), text(Tag::Model)) {
        // Many cameras repeat the maker in the model: "Canon" and "Canon EOS R6".
        (Some(make), Some(model)) => {
            let first = make.split_whitespace().next().unwrap_or_default();
            Some(
                match model.to_lowercase().starts_with(&first.to_lowercase()) {
                    true => model,
                    false => format!("{} {model}", tidy(&make)),
                },
            )
        }
        (make, model) => model.or(make),
    };
    info.lens = text(Tag::LensModel);
    info.exposure = number(Tag::ExposureTime);
    info.aperture = number(Tag::FNumber);
    info.iso = number(Tag::PhotographicSensitivity).map(|iso| iso as u32);
    info.focal = number(Tag::FocalLength);
}

/// `FUJIFILM` shouts: `Fujifilm`. A short name (`SONY`, `LG`) may be initials and stays.
fn tidy(make: &str) -> String {
    let shouts = make.len() > 4 && make.chars().all(|c| !c.is_lowercase());
    if !shouts {
        return make.to_string();
    }
    make.split_whitespace()
        .map(|word| {
            let mut letters = word.chars();
            letters
                .next()
                .map(|first| first.to_string() + &letters.as_str().to_lowercase())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn name(profile: &ColorProfile) -> Option<String> {
    let text = match profile.description.as_ref()? {
        ProfileText::PlainString(text) => text.clone(),
        ProfileText::Localizable(texts) => texts.first()?.value.clone(),
        ProfileText::Description(text) => text.ascii_string.clone(),
    };
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    match text.to_lowercase().starts_with("srgb") {
        true => Some("sRGB".into()),
        false => (!text.is_empty()).then(|| text.to_string()),
    }
}

/// Whether a profile is the one screens use when an image has none.
pub(crate) fn is_srgb(profile: &ColorProfile) -> bool {
    name(profile).as_deref() == Some("sRGB")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn a_maker_that_shouts_is_tidied() {
        assert_eq!(tidy("FUJIFILM"), "Fujifilm");
        assert_eq!(tidy("NIKON CORPORATION"), "Nikon Corporation");
        assert_eq!(tidy("SONY"), "SONY");
        assert_eq!(tidy("Panasonic"), "Panasonic");
    }

    #[test]
    fn an_image_without_data_still_has_its_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        image::RgbImage::new(30, 20).save(&path).unwrap();
        let info = read(&path).unwrap();
        assert_eq!(info.size, (30, 20));
        assert_eq!(info.bits, Some(8));
        assert!(!info.has_camera());
    }

    #[test]
    fn the_profile_has_a_name() {
        let srgb = ColorProfile::new_srgb().encode().unwrap();
        let read = ColorProfile::new_from_slice(&srgb).unwrap();
        assert!(is_srgb(&read), "{:?}", name(&read));
        assert!(!is_srgb(&ColorProfile::new_display_p3()));
    }
}

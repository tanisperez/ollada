//! Writing an image with its changes. The new file is written next to the old one under another
//! name and takes its place at the end, so a failure or a power cut never leaves half a photo.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::tiff::TiffEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageFormat};
use ollada_core::{Edit, Format, Turn};

use crate::exif_edit;
use crate::{ImageError, decode};

/// How to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// From 1 to 100, for JPEG.
    pub quality: u8,
    /// Whether the date, the camera and the place stay in the file.
    pub keep_data: bool,
}

/// Writes `source` with its changes to `target`, which may be the same file. A JPEG that is only
/// turned keeps its pixels as they are: only its orientation changes.
pub fn save(source: &Path, target: &Path, edit: &Edit, options: Options) -> Result<(), ImageError> {
    let format = Format::of(target)
        .filter(|format| format.writable())
        .ok_or(ImageError::Unsupported)?;
    if format == Format::Jpeg
        && edit.only_turns()
        && let Some(bytes) = turned_jpeg(source, edit.turn, options.keep_data)?
    {
        return replace(source, target, |file| Ok(file.write_all(&bytes)?));
    }
    let mut decoder = decode::reader(source)?.into_decoder()?;
    let stored = decoder
        .orientation()
        .map_or(Turn::NONE, |found| Turn::from_exif(found.to_exif().into()));
    let profile = decoder.icc_profile().unwrap_or_default();
    let exif = decoder
        .exif_metadata()
        .unwrap_or_default()
        .filter(|_| options.keep_data)
        .and_then(|exif| exif_edit::with_orientation(&exif, 1))
        .and_then(|exif| exif_edit::without_thumbnail(&exif));
    let picture = DynamicImage::from_decoder(decoder)?;
    let picture = apply(picture, stored, edit);
    replace(source, target, |file| {
        write(&picture, format, exif, profile, options.quality, file)
    })
}

/// The changes on the pixels of the file, with all their depth.
fn apply(picture: DynamicImage, stored: Turn, edit: &Edit) -> DynamicImage {
    let turn = stored.then(edit.turn);
    let mut picture = match turn.mirrored() {
        true => picture.fliph(),
        false => picture,
    };
    picture = match turn.quarters() {
        1 => picture.rotate90(),
        2 => picture.rotate180(),
        3 => picture.rotate270(),
        _ => picture,
    };
    if let Some(crop) = edit.crop {
        picture = picture.crop_imm(crop.x, crop.y, crop.width, crop.height);
    }
    if let Some((width, height)) = edit.size {
        picture = picture.resize_exact(width, height, FilterType::Lanczos3);
    }
    picture
}

fn write(
    picture: &DynamicImage,
    format: Format,
    exif: Option<Vec<u8>>,
    profile: Option<Vec<u8>>,
    quality: u8,
    file: &mut BufWriter<File>,
) -> Result<(), ImageError> {
    fn encode(
        picture: &DynamicImage,
        mut encoder: impl ImageEncoder,
        exif: Option<Vec<u8>>,
        profile: Option<Vec<u8>>,
    ) -> Result<(), ImageError> {
        if let Some(profile) = profile
            && encoder.set_icc_profile(profile).is_err()
        {
            log::warn!("this format does not keep the color profile");
        }
        if let Some(exif) = exif
            && encoder.set_exif_metadata(exif).is_err()
        {
            log::warn!("this format does not keep the camera data");
        }
        picture.write_with_encoder(encoder)?;
        Ok(())
    }
    match format {
        Format::Jpeg => {
            // It has no transparency and only eight bits.
            let flat = match picture.color().has_color() {
                true => DynamicImage::ImageRgb8(on_white(picture)),
                false => DynamicImage::ImageLuma8(picture.to_luma8()),
            };
            let encoder = JpegEncoder::new_with_quality(file, quality.clamp(1, 100));
            encode(&flat, encoder, exif, profile)
        }
        Format::Png => encode(picture, PngEncoder::new(file), exif, profile),
        Format::Tiff => encode(picture, TiffEncoder::new(file), exif, profile),
        Format::WebP => {
            let eight = match picture.color().has_alpha() {
                true => DynamicImage::ImageRgba8(picture.to_rgba8()),
                false => DynamicImage::ImageRgb8(picture.to_rgb8()),
            };
            encode(&eight, WebPEncoder::new_lossless(file), exif, profile)
        }
        Format::Bmp => {
            let eight = match picture.color().has_alpha() {
                true => DynamicImage::ImageRgba8(picture.to_rgba8()),
                false => DynamicImage::ImageRgb8(picture.to_rgb8()),
            };
            Ok(eight.write_to(file, ImageFormat::Bmp)?)
        }
        Format::Gif | Format::Svg | Format::Ico => Err(ImageError::Unsupported),
    }
}

/// The picture over white, where a JPEG would show the transparent parts in black.
fn on_white(picture: &DynamicImage) -> image::RgbImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8();
    }
    let source = picture.to_rgba8();
    image::RgbImage::from_fn(source.width(), source.height(), |x, y| {
        let [red, green, blue, alpha] = source.get_pixel(x, y).0;
        let over = |color: u8| {
            let alpha = u32::from(alpha);
            ((u32::from(color) * alpha + 255 * (255 - alpha) + 127) / 255) as u8
        };
        image::Rgb([over(red), over(green), over(blue)])
    })
}

/// Writes next to `target` and puts it in its place, with the permissions of `source`.
fn replace(
    source: &Path,
    target: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<(), ImageError>,
) -> Result<(), ImageError> {
    // A link stays a link: what changes is the file it leads to.
    let target = fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    let part = part_name(&target);
    let result = (|| {
        let mut file = BufWriter::new(File::options().write(true).create_new(true).open(&part)?);
        write(&mut file)?;
        let file = file.into_inner().map_err(|error| error.into_error())?;
        file.sync_all()?;
        drop(file);
        if let Ok(data) = fs::metadata(source) {
            // Not every disk has permissions.
            let _ = fs::set_permissions(&part, data.permissions());
        }
        fs::rename(&part, &target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// A hidden name nothing has, in the folder of `target`.
fn part_name(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let id = std::process::id();
    (0u32..)
        .map(|n| target.with_file_name(format!(".{name}.{id}-{n}.ollada-part")))
        .find(|path| !path.exists())
        .unwrap_or_else(|| target.with_extension("ollada-part"))
}

const EXIF_HEADER: &[u8] = b"Exif\0\0";
const XMP_HEADER: &[u8] = b"http://ns.adobe.com/x";
/// The marker of the segment with the camera data.
const APP1: u8 = 0xe1;
/// The one with the notes of Photoshop, which can hold the author and the place.
const APP13: u8 = 0xed;

/// A JPEG with another orientation and the same pixels, `None` when it has to be written again.
fn turned_jpeg(source: &Path, turn: Turn, keep_data: bool) -> Result<Option<Vec<u8>>, ImageError> {
    let bytes = fs::read(source)?;
    let Some((segments, picture)) = segments(&bytes) else {
        return Ok(None);
    };
    let exif = segments
        .iter()
        .find_map(|(marker, data)| (*marker == APP1).then(|| data.strip_prefix(EXIF_HEADER))?);
    let stored = exif
        .and_then(image::metadata::Orientation::from_exif_chunk)
        .map_or(Turn::NONE, |found| Turn::from_exif(found.to_exif().into()));
    let value = stored.then(turn).to_exif();
    let new = match exif.filter(|_| keep_data) {
        Some(exif) => exif_edit::with_orientation(exif, value),
        None => Some(exif_edit::only_orientation(value)),
    };
    let Some(new) = new else {
        return Ok(None);
    };
    let Ok(length) = u16::try_from(2 + EXIF_HEADER.len() + new.len()) else {
        return Ok(None);
    };
    let mut out = Vec::with_capacity(bytes.len() + new.len() + 16);
    out.extend([0xff, 0xd8]);
    let mut written = false;
    for (marker, data) in segments {
        // The camera data goes after the JFIF header, where it is usually expected.
        if marker != 0xe0 && !written {
            out.extend([0xff, APP1]);
            out.extend(length.to_be_bytes());
            out.extend(EXIF_HEADER);
            out.extend(&new);
            written = true;
        }
        let is_exif = marker == APP1 && data.starts_with(EXIF_HEADER);
        let is_data = (marker == APP1 && data.starts_with(XMP_HEADER)) || marker == APP13;
        if is_exif || (is_data && !keep_data) {
            continue;
        }
        out.extend([0xff, marker]);
        // It was read from two bytes.
        out.extend(((data.len() + 2) as u16).to_be_bytes());
        out.extend(data);
    }
    out.extend(picture);
    Ok(written.then_some(out))
}

/// The segments of a JPEG before its pixels, and the rest of the file from there.
#[allow(clippy::type_complexity)]
fn segments(bytes: &[u8]) -> Option<(Vec<(u8, &[u8])>, &[u8])> {
    const START_OF_SCAN: u8 = 0xda;
    let mut rest = bytes.strip_prefix(&[0xff, 0xd8])?;
    let mut segments = Vec::new();
    loop {
        let [0xff, marker, high, low, ..] = *rest else {
            return None;
        };
        if marker == START_OF_SCAN {
            return Some((segments, rest));
        }
        // Markers without data do not come before the pixels.
        if !(0xc0..=0xfe).contains(&marker) || (0xd0..=0xd9).contains(&marker) {
            return None;
        }
        let end = 2 + usize::from(u16::from_be_bytes([high, low]));
        segments.push((marker, rest.get(4..end)?));
        rest = &rest[end..];
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use image::{ImageBuffer, Rgb, Rgba};
    use ollada_core::Rect;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::{Want, info, load};

    const OPTIONS: Options = Options {
        quality: 92,
        keep_data: true,
    };

    /// A photo with a red left half and the data of a camera held upright.
    fn photo(dir: &Path) -> PathBuf {
        let path = dir.join("photo.jpg");
        let picture = image::RgbImage::from_fn(64, 32, |x, _| match x < 32 {
            true => Rgb([220, 20, 20]),
            false => Rgb([20, 20, 220]),
        });
        let mut encoder = JpegEncoder::new_with_quality(File::create(&path).unwrap(), 90);
        let mut exif = b"MM\0\x2a\0\0\0\x08\0\x02".to_vec();
        exif.extend(b"\x01\x10\0\x02\0\0\0\x04X-5\0");
        exif.extend(b"\x01\x12\0\x03\0\0\0\x01\0\x06\0\0");
        exif.extend(b"\0\0\0\0");
        encoder.set_exif_metadata(exif).unwrap();
        encoder
            .set_icc_profile(moxcms::ColorProfile::new_display_p3().encode().unwrap())
            .unwrap();
        picture.write_with_encoder(encoder).unwrap();
        path
    }

    fn pixels_of(path: &Path) -> Vec<u8> {
        let bytes = fs::read(path).unwrap();
        segments(&bytes).unwrap().1.to_vec()
    }

    fn files(dir: &Path) -> usize {
        fs::read_dir(dir).unwrap().count()
    }

    #[test]
    fn turning_a_jpeg_touches_no_pixel() {
        let dir = tempfile::tempdir().unwrap();
        let path = photo(dir.path());
        let before = pixels_of(&path);
        assert_eq!(info::read(&path).unwrap().size, (32, 64));
        let edit = Edit::default().turned(Turn::RIGHT, (32, 64));
        save(&path, &path, &edit, OPTIONS).unwrap();
        assert_eq!(pixels_of(&path), before);
        let after = info::read(&path).unwrap();
        assert_eq!(after.size, (64, 32));
        assert_eq!(after.camera.as_deref(), Some("X-5"));
        assert_eq!(after.profile.as_deref(), Some("Display P3"));
        assert_eq!(files(dir.path()), 1, "no temporary file is left");
    }

    #[test]
    fn a_jpeg_without_data_can_be_turned_too() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.jpg");
        image::RgbImage::new(64, 32).save(&path).unwrap();
        let edit = Edit::default().turned(Turn::LEFT, (64, 32));
        save(&path, &path, &edit, OPTIONS).unwrap();
        assert_eq!(info::read(&path).unwrap().size, (32, 64));
    }

    #[test]
    fn a_crop_saves_what_the_screen_shows() {
        let dir = tempfile::tempdir().unwrap();
        let path = photo(dir.path());
        let size = (32, 64);
        let edit = Edit::default()
            .turned(Turn::RIGHT, size)
            .cropped(
                Rect {
                    x: 0,
                    y: 0,
                    width: 24,
                    height: 16,
                },
                size,
            )
            .resized((12, 8), size);
        let shown = load(&path, Want::Zoom(1.0), &edit, false).unwrap();
        save(&path, &path, &edit, OPTIONS).unwrap();
        let saved = load(&path, Want::Zoom(1.0), &Edit::default(), false).unwrap();
        assert_eq!((shown.size, saved.size), ((12, 8), (12, 8)));
        let (shown, saved) = (
            shown.levels[0].get_pixel(4, 4),
            saved.levels[0].get_pixel(2, 2),
        );
        for channel in 0..3 {
            assert!(
                shown[channel].abs_diff(saved[channel]) < 30,
                "{shown:?} {saved:?}"
            );
        }
        let info = info::read(&path).unwrap();
        assert_eq!(info.camera.as_deref(), Some("X-5"));
        assert_eq!(info.profile.as_deref(), Some("Display P3"));
    }

    #[test]
    fn the_data_goes_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let path = photo(dir.path());
        let options = Options {
            keep_data: false,
            ..OPTIONS
        };
        let edit = Edit::default().turned(Turn::RIGHT, (32, 64));
        save(&path, &path, &edit, options).unwrap();
        let after = info::read(&path).unwrap();
        assert_eq!((after.size, after.camera), ((64, 32), None));
        assert!(after.profile.is_some(), "the colors are not personal");
    }

    #[test]
    fn a_png_keeps_its_depth_and_its_transparency() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        let deep = ImageBuffer::from_pixel(8, 4, Rgba([1000u16, 2000, 3000, 40000]));
        DynamicImage::ImageRgba16(deep).save(&path).unwrap();
        let edit = Edit::default().turned(Turn::RIGHT, (8, 4));
        save(&path, &path, &edit, OPTIONS).unwrap();
        let read = image::open(&path).unwrap();
        assert_eq!((read.width(), read.height()), (4, 8));
        assert_eq!(
            read.to_rgba16().get_pixel(0, 0).0,
            [1000, 2000, 3000, 40000]
        );
        let flat = dir.path().join("b.jpg");
        save(&path, &flat, &Edit::default(), OPTIONS).unwrap();
        assert!(image::open(&flat).unwrap().to_rgb8().get_pixel(0, 0)[0] > 80);
    }

    #[test]
    fn a_failure_leaves_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        fs::write(&path, "broken").unwrap();
        let edit = Edit::default().turned(Turn::RIGHT, (8, 4));
        assert!(save(&path, &path, &edit, OPTIONS).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "broken");
        let gif = dir.path().join("a.gif");
        assert!(matches!(
            save(&path, &gif, &edit, OPTIONS),
            Err(ImageError::Unsupported)
        ));
        assert_eq!(files(dir.path()), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let path = photo(dir.path());
        let link = dir.path().join("link.jpg");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        let edit = Edit::default().turned(Turn::RIGHT, (32, 64));
        save(&link, &link, &edit, OPTIONS).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(info::read(&path).unwrap().size, (64, 32));
    }
}

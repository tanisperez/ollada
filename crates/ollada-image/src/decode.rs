//! The pixels of an image, ready for the screen.

use std::fs::File;
use std::io::{BufReader, Read as _};
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use image::codecs::gif::GifDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, imageops};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use ollada_core::{Edit, Format, Rect, Turn};
use resvg::{tiny_skia, usvg};

use crate::{ImageError, MAX_MEMORY, Pixels};

/// The longest side of a drawing (SVG) in pixels.
const MAX_DRAWING: f32 = 8192.0;
/// An SVG larger than this is not read.
const MAX_SVG_BYTES: u64 = 64 * 1024 * 1024;
/// An animation that needs more memory than this shows only its first frame.
const MAX_ANIMATION: usize = 512 * 1024 * 1024;
/// The smallest reduced copy worth keeping.
const MIN_LEVEL: u32 = 512;
/// A frame that asks for less time than this gets the time browsers give it.
const SHORTEST_FRAME: Duration = Duration::from_millis(20);
const DEFAULT_FRAME: Duration = Duration::from_millis(100);

/// How many pixels are needed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Want {
    /// Enough to fill this many pixels of the screen: one reduced copy. It is what the images next
    /// to the one on screen keep in memory.
    Fit(u32, u32),
    /// Enough for this zoom. A photo gives all its pixels and its reduced copies, a drawing is
    /// drawn again at that zoom.
    Zoom(f32),
}

/// One picture of an animation.
#[derive(Debug, Clone)]
pub struct Frame {
    pub pixels: Pixels,
    pub time: Duration,
}

/// An image read from its file.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The size of the file as it shows, before the changes.
    pub original: (u32, u32),
    /// The size with the changes: the one 100% stands for.
    pub size: (u32, u32),
    /// The same image at one or more sizes, the largest first. Never empty.
    pub levels: Vec<Pixels>,
    /// The frames of an animation, empty for a still image. `levels` then has the first one.
    pub frames: Vec<Frame>,
    /// Whether something shows through it.
    pub transparent: bool,
    /// Whether there are no more pixels to read, whatever the zoom.
    pub complete: bool,
}

impl Loaded {
    /// The bytes its pixels take.
    pub fn bytes(&self) -> usize {
        let still: usize = self.levels.iter().map(|level| level.as_raw().len()).sum();
        let moving: usize = self.frames.iter().map(|f| f.pixels.as_raw().len()).sum();
        still + moving
    }
}

/// Reads an image with its pending changes. `color` applies its color profile.
pub fn load(path: &Path, want: Want, edit: &Edit, color: bool) -> Result<Loaded, ImageError> {
    if Format::of(path) == Some(Format::Svg) {
        return drawing(path, want);
    }
    if edit.is_none()
        && let Some(loaded) = animation(path)?
    {
        return Ok(loaded);
    }
    let (picture, turn, profile) = read(path)?;
    let original = turn.size((picture.width(), picture.height()));
    let transparent_format = picture.color().has_alpha();
    let mut pixels = picture.into_rgba8();
    let transparent = transparent_format && pixels.pixels().any(|pixel| pixel.0[3] < 255);
    let cropped = edit.cropped_size(original);
    let size = edit.final_size(original);
    // The scale of the pixels read, before a resize, that fills what is wanted.
    let needed = match want {
        Want::Fit(width, height) => {
            let across = width as f32 / cropped.0.max(1) as f32;
            let down = height as f32 / cropped.1.max(1) as f32;
            across.min(down).min(1.0)
        }
        Want::Zoom(_) => 1.0,
    };
    // Turning and cropping a small copy is faster, and nobody sees the pixel it may be off by.
    let mut halvings = 0;
    while needed <= 0.5 / f32::from(1u16 << halvings)
        && pixels.width().min(pixels.height()) > 2
        && halvings < 12
    {
        pixels = halve(&pixels, transparent);
        halvings += 1;
    }
    if color {
        to_screen(&mut pixels, profile.as_deref());
    }
    let mut pixels = turned(pixels, turn.then(edit.turn));
    if let Some(crop) = edit.crop {
        pixels = cropped_pixels(&pixels, crop, edit.turn.size(original));
    }
    let mut levels = vec![pixels];
    if matches!(want, Want::Zoom(_)) {
        while let Some(last) = levels.last()
            && last.width().max(last.height()) > MIN_LEVEL * 2
            && last.width().min(last.height()) > 2
        {
            levels.push(halve(last, transparent));
        }
    }
    Ok(Loaded {
        original,
        size,
        levels,
        frames: Vec::new(),
        transparent,
        complete: halvings == 0,
    })
}

/// The picture of an image at most `side` pixels wide and high, always read from its file. See
/// [`crate::thumbnail`].
pub fn thumbnail(path: &Path, side: u32, edit: &Edit, color: bool) -> Result<Loaded, ImageError> {
    let mut loaded = load(path, Want::Fit(side, side), edit, color)?;
    loaded.frames = Vec::new();
    if let Some(level) = loaded.levels.first_mut() {
        *level = shrunk(std::mem::take(level), side);
    }
    Ok(loaded)
}

/// The same pixels, at most `side` wide and high.
pub(crate) fn shrunk(pixels: Pixels, side: u32) -> Pixels {
    if pixels.width().max(pixels.height()) <= side {
        return pixels;
    }
    DynamicImage::ImageRgba8(pixels)
        .resize(side, side, imageops::FilterType::Triangle)
        .into_rgba8()
}

/// The picture as it is in the file, how the camera was held and its color profile.
pub(crate) fn read(path: &Path) -> Result<(DynamicImage, Turn, Option<Vec<u8>>), ImageError> {
    let mut decoder = reader(path)?.into_decoder()?;
    let turn = decoder
        .orientation()
        .map_or(Turn::NONE, |found| Turn::from_exif(found.to_exif().into()));
    let profile = decoder.icc_profile().unwrap_or_default();
    Ok((DynamicImage::from_decoder(decoder)?, turn, profile))
}

pub(crate) fn reader(path: &Path) -> Result<ImageReader<BufReader<File>>, ImageError> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_MEMORY);
    reader.limits(limits);
    Ok(reader)
}

/// The frames of an animated GIF, WebP or PNG, `None` when the image does not move.
fn animation(path: &Path) -> Result<Option<Loaded>, ImageError> {
    let found = reader(path)?.format();
    if !matches!(
        found,
        Some(ImageFormat::Gif | ImageFormat::WebP | ImageFormat::Png)
    ) {
        return Ok(None);
    }
    let file = BufReader::new(File::open(path)?);
    let mut frames = Vec::new();
    let mut memory = 0;
    let decoded = match found {
        Some(ImageFormat::Gif) => GifDecoder::new(file)?.into_frames(),
        Some(ImageFormat::WebP) => {
            let decoder = WebPDecoder::new(file)?;
            if !decoder.has_animation() {
                return Ok(None);
            }
            decoder.into_frames()
        }
        _ => {
            let decoder = PngDecoder::new(file)?;
            if !decoder.is_apng()? {
                return Ok(None);
            }
            decoder.apng()?.into_frames()
        }
    };
    for frame in decoded {
        // A GIF cut short still shows the frames it has.
        let frame = match frame {
            Ok(frame) => frame,
            Err(error) if frames.is_empty() => return Err(error.into()),
            Err(error) => {
                log::debug!("an animation ends early: {error}");
                break;
            }
        };
        let asked = Duration::from(frame.delay());
        let pixels = frame.into_buffer();
        memory += pixels.as_raw().len();
        if memory > MAX_ANIMATION && !frames.is_empty() {
            log::warn!("an animation needs too much memory: only its first frame shows");
            frames.truncate(1);
            break;
        }
        frames.push(Frame {
            pixels,
            time: match asked < SHORTEST_FRAME {
                true => DEFAULT_FRAME,
                false => asked,
            },
        });
    }
    let Some(first) = frames.first() else {
        return Err(ImageError::Incomplete);
    };
    let size = first.pixels.dimensions();
    let transparent = first.pixels.pixels().any(|pixel| pixel.0[3] < 255);
    let levels = vec![first.pixels.clone()];
    if frames.len() == 1 {
        frames.clear();
    }
    Ok(Some(Loaded {
        original: size,
        size,
        levels,
        frames,
        transparent,
        complete: true,
    }))
}

/// An SVG, drawn at the zoom that is wanted.
fn drawing(path: &Path, want: Want) -> Result<Loaded, ImageError> {
    static OPTIONS: LazyLock<usvg::Options<'static>> = LazyLock::new(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        usvg::Options {
            fontdb: Arc::new(fonts),
            // A drawing from anywhere must not read the other files of the computer.
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_string: Box::new(|_, _| None),
                ..Default::default()
            },
            ..Default::default()
        }
    });
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_SVG_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SVG_BYTES {
        return Err(ImageError::TooLarge);
    }
    let tree = usvg::Tree::from_data(&bytes, &OPTIONS)
        .map_err(|error| ImageError::Damaged(error.to_string()))?;
    let (width, height) = (tree.size().width(), tree.size().height());
    let wanted = match want {
        Want::Fit(across, down) => (across as f32 / width).min(down as f32 / height),
        Want::Zoom(zoom) => zoom,
    };
    let largest = MAX_DRAWING / width.max(height);
    let scale = wanted.min(largest);
    let pixels = |side: f32| ((side * scale).ceil() as u32).max(1);
    let mut canvas =
        tiny_skia::Pixmap::new(pixels(width), pixels(height)).ok_or(ImageError::TooLarge)?;
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut canvas.as_mut());
    let (across, down) = (canvas.width(), canvas.height());
    let straight: Vec<u8> = canvas
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    let level = Pixels::from_raw(across, down, straight).ok_or(ImageError::TooLarge)?;
    let size = (
        (width.round() as u32).max(1),
        (height.round() as u32).max(1),
    );
    Ok(Loaded {
        original: size,
        size,
        transparent: level.pixels().any(|pixel| pixel.0[3] < 255),
        levels: vec![level],
        frames: Vec::new(),
        complete: scale >= largest,
    })
}

/// Half the size, each pixel the average of four. With transparency the colors weigh by how much
/// they show, so the invisible ones leave no dark edge.
fn halve(pixels: &Pixels, transparent: bool) -> Pixels {
    let (width, height) = pixels.dimensions();
    let (new_width, new_height) = ((width / 2).max(1), (height / 2).max(1));
    let row = width as usize * 4;
    let source = pixels.as_raw();
    let mut out = vec![0; new_width as usize * new_height as usize * 4];
    for (y, line) in out.chunks_exact_mut(new_width as usize * 4).enumerate() {
        let top = &source[(y * 2).min(height as usize - 1) * row..][..row];
        let bottom = &source[(y * 2 + 1).min(height as usize - 1) * row..][..row];
        if transparent || width < 2 {
            for (x, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let left = (x * 2).min(width as usize - 1) * 4;
                let right = (x * 2 + 1).min(width as usize - 1) * 4;
                let four = [
                    &top[left..],
                    &top[right..],
                    &bottom[left..],
                    &bottom[right..],
                ];
                let alpha: u32 = four.iter().map(|one| u32::from(one[3])).sum();
                for channel in 0..3 {
                    let sum: u32 = four
                        .iter()
                        .map(|one| u32::from(one[channel]) * u32::from(one[3]))
                        .sum();
                    pixel[channel] = ((sum + alpha / 2) / alpha.max(1)) as u8;
                }
                pixel[3] = ((alpha + 2) / 4) as u8;
            }
            continue;
        }
        let pairs = top.as_chunks::<8>().0.iter().zip(bottom.as_chunks::<8>().0);
        for (pixel, (top, bottom)) in line.as_chunks_mut::<4>().0.iter_mut().zip(pairs) {
            for channel in 0..4 {
                let sum = u16::from(top[channel])
                    + u16::from(top[channel + 4])
                    + u16::from(bottom[channel])
                    + u16::from(bottom[channel + 4]);
                pixel[channel] = ((sum + 2) / 4) as u8;
            }
        }
    }
    // `out` was made for these sizes.
    Pixels::from_raw(new_width, new_height, out).unwrap_or_default()
}

fn turned(mut pixels: Pixels, turn: Turn) -> Pixels {
    if turn.mirrored() {
        imageops::flip_horizontal_in_place(&mut pixels);
    }
    match turn.quarters() {
        1 => imageops::rotate90(&pixels),
        2 => {
            imageops::rotate180_in_place(&mut pixels);
            pixels
        }
        3 => imageops::rotate270(&pixels),
        _ => pixels,
    }
}

/// A part of the image, given in pixels of the whole one: `pixels` may be a reduced copy.
fn cropped_pixels(pixels: &Pixels, crop: Rect, whole: (u32, u32)) -> Pixels {
    let across = f64::from(pixels.width()) / f64::from(whole.0.max(1));
    let down = f64::from(pixels.height()) / f64::from(whole.1.max(1));
    let axis = |start: u32, size: u32, scale: f64, max: u32| {
        let first = ((f64::from(start) * scale).round() as u32).min(max.saturating_sub(1));
        let size = ((f64::from(size) * scale).round() as u32).clamp(1, (max - first).max(1));
        (first, size)
    };
    let (x, width) = axis(crop.x, crop.width, across, pixels.width());
    let (y, height) = axis(crop.y, crop.height, down, pixels.height());
    imageops::crop_imm(pixels, x, y, width, height).to_image()
}

/// Converts the colors of a profile to sRGB. A profile that cannot be used leaves them as they are.
fn to_screen(pixels: &mut Pixels, profile: Option<&[u8]>) {
    let Some(profile) = profile.and_then(|bytes| ColorProfile::new_from_slice(bytes).ok()) else {
        return;
    };
    // The decoder already turns the inks of a CMYK photo into light.
    if profile.color_space != DataColorSpace::Rgb || crate::info::is_srgb(&profile) {
        return;
    }
    let transform = profile.create_transform_8bit(
        Layout::Rgba,
        &ColorProfile::new_srgb(),
        Layout::Rgba,
        TransformOptions::default(),
    );
    let result = transform.and_then(|transform| {
        let source = pixels.as_raw().clone();
        transform.transform(&source, pixels)
    });
    if let Err(error) = result {
        log::warn!("a color profile was not applied: {error}");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use image::{Rgba, RgbaImage};
    use pretty_assertions::assert_eq;

    use super::*;

    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
    const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);

    /// Red on the left and blue on the right.
    fn two_colors(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, _| if x < width / 2 { RED } else { BLUE })
    }

    fn saved(picture: &RgbaImage, name: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        picture.save(&path).unwrap();
        (dir, path)
    }

    #[test]
    fn a_reduced_copy_is_never_smaller_than_needed() {
        let (_dir, path) = saved(&two_colors(4000, 2000), "a.png");
        let level = |want| {
            let loaded = load(&path, want, &Edit::default(), true).unwrap();
            assert_eq!(loaded.size, (4000, 2000));
            (loaded.levels[0].dimensions(), loaded.complete)
        };
        assert_eq!(level(Want::Fit(1000, 1000)), ((1000, 500), false));
        assert_eq!(level(Want::Fit(1001, 1000)), ((2000, 1000), false));
        assert_eq!(level(Want::Fit(9000, 9000)), ((4000, 2000), true));
        let full = load(&path, Want::Zoom(1.0), &Edit::default(), true).unwrap();
        let sizes: Vec<u32> = full.levels.iter().map(|level| level.width()).collect();
        assert_eq!(sizes, [4000, 2000, 1000]);
    }

    #[test]
    fn the_changes_show_the_same_on_a_reduced_copy() {
        let (_dir, path) = saved(&two_colors(800, 400), "a.png");
        let edit = Edit::default().turned(Turn::RIGHT, (800, 400)).cropped(
            Rect {
                x: 0,
                y: 400,
                width: 400,
                height: 400,
            },
            (800, 400),
        );
        for want in [Want::Zoom(1.0), Want::Fit(100, 100)] {
            let loaded = load(&path, want, &edit, true).unwrap();
            assert_eq!((loaded.original, loaded.size), ((800, 400), (400, 400)));
            let level = &loaded.levels[0];
            assert_eq!(level.width(), level.height());
            assert!(
                level.pixels().all(|pixel| *pixel == BLUE),
                "the bottom half"
            );
        }
    }

    #[test]
    fn a_turn_matches_the_orientation_of_a_photo() {
        // The top left corner is red. Where it goes for each orientation, from the specification.
        let corner = RgbaImage::from_fn(6, 4, |x, y| if (x, y) == (0, 0) { RED } else { BLUE });
        let places = [
            (0, 0),
            (5, 0),
            (5, 3),
            (0, 3),
            (0, 0),
            (3, 0),
            (3, 5),
            (0, 5),
        ];
        for (value, place) in (1..=8).zip(places) {
            let turned = turned(corner.clone(), Turn::from_exif(value));
            let found = turned
                .enumerate_pixels()
                .find(|(_, _, pixel)| **pixel == RED)
                .map(|(x, y, _)| (x, y));
            assert_eq!(found, Some(place), "orientation {value}");
        }
    }

    #[test]
    fn invisible_colors_do_not_darken_the_edges() {
        let half = RgbaImage::from_fn(2, 2, |x, _| match x {
            0 => RED,
            _ => Rgba([0, 0, 0, 0]),
        });
        assert_eq!(*halve(&half, true).get_pixel(0, 0), Rgba([255, 0, 0, 128]));
    }

    #[test]
    fn an_animation_keeps_its_frames_and_times() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.gif");
        let frame = |color, ms| {
            image::Frame::from_parts(
                RgbaImage::from_pixel(8, 8, color),
                0,
                0,
                image::Delay::from_numer_denom_ms(ms, 1),
            )
        };
        let mut encoder = image::codecs::gif::GifEncoder::new(File::create(&path).unwrap());
        encoder
            .encode_frames([frame(RED, 200), frame(BLUE, 0)])
            .unwrap();
        drop(encoder);
        let loaded = load(&path, Want::Fit(4, 4), &Edit::default(), true).unwrap();
        let times: Vec<u128> = loaded.frames.iter().map(|f| f.time.as_millis()).collect();
        assert_eq!(times, [200, 100]);
        assert!(
            thumbnail(&path, 4, &Edit::default(), true)
                .unwrap()
                .frames
                .is_empty()
        );
    }

    #[test]
    fn a_drawing_is_drawn_at_the_zoom_it_needs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.svg");
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="10" height="10" fill="#f00"/></svg>"##;
        std::fs::write(&path, svg).unwrap();
        let loaded = load(&path, Want::Zoom(4.0), &Edit::default(), true).unwrap();
        assert_eq!(loaded.size, (20, 10));
        assert_eq!(loaded.levels[0].dimensions(), (80, 40));
        assert_eq!(*loaded.levels[0].get_pixel(5, 5), RED);
        assert!(loaded.transparent && !loaded.complete);
    }

    #[test]
    fn a_broken_file_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        std::fs::write(&path, "text").unwrap();
        let failed = |path: &Path| load(path, Want::Zoom(1.0), &Edit::default(), true).unwrap_err();
        assert!(matches!(failed(&path), ImageError::Damaged(_)));
        two_colors(300, 300).save(&path).unwrap();
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
        assert!(matches!(failed(&path), ImageError::Incomplete));
        let missing = failed(&dir.path().join("b.png"));
        assert!(matches!(missing, ImageError::Io(_)));
    }

    #[test]
    fn a_wide_gamut_photo_is_converted() {
        let mut pixels = RgbaImage::from_pixel(1, 1, Rgba([0, 200, 0, 255]));
        let profile = ColorProfile::new_display_p3().encode().unwrap();
        to_screen(&mut pixels, Some(&profile));
        let green = pixels.get_pixel(0, 0).0;
        assert!(green[1] > 200, "{green:?}");
        let srgb = ColorProfile::new_srgb().encode().unwrap();
        let mut same = RgbaImage::from_pixel(1, 1, RED);
        to_screen(&mut same, Some(&srgb));
        assert_eq!(*same.get_pixel(0, 0), RED);
    }
}

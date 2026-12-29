//! The thumbnails on disk that the applications of a Linux desktop share, as the freedesktop
//! specification describes them: `~/.cache/thumbnails/<size>/<MD5 of the address of the file>.png`,
//! with the date of the file inside, so an image that changes gets another one.
//!
//! Whatever fails here only means that the image itself is read.

use std::fmt::Write as _;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, BufWriter, Cursor, Read as _, Write as _};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::UNIX_EPOCH;

use image::{DynamicImage, ImageDecoder as _, codecs::png::PngDecoder};
use md5::{Digest as _, Md5};
use ollada_core::{Edit, Turn};

use crate::decode::{self, Loaded, Want};
use crate::{ImageError, Pixels};

/// The size Ollada writes: the smallest one that fills the largest cell of the grid.
const SIDE: u32 = 512;
const FOLDER: &str = "x-large";
/// Where it reads from, the best one first.
const FOLDERS: [&str; 2] = [FOLDER, "xx-large"];
/// The side of the largest size of the specification. A file that has more is not a thumbnail.
const LARGEST: u32 = 1024;
/// The bytes of the largest one without compression, and some more for its texts.
const MAX_BYTES: u64 = LARGEST as u64 * LARGEST as u64 * 4 + 64 * 1024;

/// The folder of the thumbnails.
pub(crate) struct Cache {
    root: PathBuf,
}

/// A file as it is now, as the thumbnails name it.
#[derive(PartialEq)]
struct Source {
    address: String,
    /// In seconds since 1970.
    modified: u64,
    bytes: u64,
}

impl Source {
    fn of(path: &Path) -> Option<Self> {
        let data = fs::metadata(path).ok()?;
        let modified = data.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(Source {
            address: address(path)?,
            modified: modified.as_secs(),
            bytes: data.len(),
        })
    }

    fn file_name(&self) -> String {
        let mut name = String::with_capacity(36);
        for byte in Md5::digest(self.address.as_bytes()) {
            let _ = write!(name, "{byte:02x}");
        }
        name + ".png"
    }

    /// Whether the texts of a thumbnail are about this file as it is now.
    fn matches(&self, info: &png::Info) -> bool {
        let text = |key: &str| {
            let plain = info.uncompressed_latin1_text.iter();
            plain
                .filter(|text| text.keyword == key)
                .map(|text| text.text.as_str())
                .next()
        };
        text("Thumb::URI") == Some(self.address.as_str())
            && text("Thumb::MTime").and_then(|time| time.parse().ok()) == Some(self.modified)
            // Not every application writes it.
            && text("Thumb::Size").is_none_or(|bytes| bytes.parse() == Ok(self.bytes))
    }
}

/// The address of a file, with the same characters escaped as GLib: every application has to get
/// the same one.
fn address(path: &Path) -> Option<String> {
    if !path.is_absolute() {
        return None;
    }
    let mut address = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => address.push(char::from(*byte)),
            _ if b"!$&'()*+,-./:=@_~".contains(byte) => address.push(char::from(*byte)),
            _ => {
                let _ = write!(address, "%{byte:02X}");
            }
        }
    }
    Some(address)
}

impl Cache {
    /// The one of the user, `None` when their folder is unknown.
    pub(crate) fn of_user() -> Option<Self> {
        dirs::cache_dir().map(|cache| Cache {
            root: cache.join("thumbnails"),
        })
    }

    /// The thumbnail of an image without changes, in the colors of the screen. The first time it
    /// is read from the image and written here.
    pub(crate) fn thumbnail(&self, path: &Path, side: u32) -> Result<Loaded, ImageError> {
        // A thumbnail has no thumbnail.
        let source = Source::of(path).filter(|_| !path.starts_with(&self.root));
        let Some(source) = source else {
            return decode::thumbnail(path, side, &Edit::default(), true);
        };
        if let Some(found) = self.read(&source)
            && let Some(size) = shown_size(path)
        {
            return Ok(Loaded {
                original: size,
                size,
                transparent: found.pixels().any(|pixel| pixel.0[3] < 255),
                levels: vec![decode::shrunk(found, side)],
                frames: Vec::new(),
                complete: false,
            });
        }
        let mut loaded = decode::load(path, Want::Fit(SIDE, SIDE), &Edit::default(), true)?;
        loaded.frames = Vec::new();
        if let Some(level) = loaded.levels.first_mut() {
            // A small image is read as fast as its thumbnail.
            let worth = loaded.size.0.max(loaded.size.1) > SIDE;
            // It may have changed while it was read.
            if worth && Source::of(path).as_ref() == Some(&source) {
                let small = decode::shrunk(level.clone(), SIDE);
                if let Err(error) = self.write(&source, &small) {
                    log::debug!("a thumbnail was not kept: {error}");
                }
            }
            *level = decode::shrunk(std::mem::take(level), side);
        }
        Ok(loaded)
    }

    fn read(&self, source: &Source) -> Option<Pixels> {
        let name = source.file_name();
        FOLDERS.iter().find_map(|folder| {
            let file = File::open(self.root.join(folder).join(&name)).ok()?;
            let mut bytes = Vec::new();
            file.take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
            let texts = png::Decoder::new(Cursor::new(&bytes)).read_info().ok()?;
            let info = texts.info();
            if !source.matches(info) || info.width.max(info.height) > LARGEST {
                return None;
            }
            let decoder = PngDecoder::new(Cursor::new(&bytes)).ok()?;
            Some(DynamicImage::from_decoder(decoder).ok()?.into_rgba8())
        })
    }

    /// Writes it under another name first, so nobody reads half of it. Only the user can read it.
    fn write(&self, source: &Source, pixels: &Pixels) -> io::Result<()> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = self.root.join(FOLDER);
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)?;
        let name = source.file_name();
        let part = folder.join(format!(
            "{name}.{}-{}.part",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&part)?;
        let result =
            encode(file, source, pixels).and_then(|()| fs::rename(&part, folder.join(name)));
        if result.is_err() {
            let _ = fs::remove_file(&part);
        }
        result
    }
}

fn encode(file: File, source: &Source, pixels: &Pixels) -> io::Result<()> {
    let mut file = BufWriter::new(file);
    let mut encoder = png::Encoder::new(&mut file, pixels.width(), pixels.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    for (key, text) in [
        ("Thumb::URI", source.address.clone()),
        ("Thumb::MTime", source.modified.to_string()),
        ("Thumb::Size", source.bytes.to_string()),
        ("Software", "Ollada".to_owned()),
    ] {
        encoder.add_text_chunk(key.to_owned(), text)?;
    }
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels.as_raw())?;
    writer.finish()?;
    file.flush()
}

/// The size of an image as it shows, from the start of its file.
fn shown_size(path: &Path) -> Option<(u32, u32)> {
    let mut decoder = decode::reader(path).ok()?.into_decoder().ok()?;
    let turn = decoder
        .orientation()
        .map_or(Turn::NONE, |found| Turn::from_exif(found.to_exif().into()));
    Some(turn.size(decoder.dimensions()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use std::time::{Duration, SystemTime};

    use image::{Rgba, RgbaImage};
    use pretty_assertions::assert_eq;

    use super::*;

    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
    const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);

    struct Desk {
        _dir: tempfile::TempDir,
        cache: Cache,
        photo: PathBuf,
    }

    /// A red photo and an empty cache.
    fn desk() -> Desk {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("Vía Láctea [1].png");
        RgbaImage::from_pixel(1600, 800, RED).save(&photo).unwrap();
        Desk {
            cache: Cache {
                root: dir.path().join("cache/thumbnails"),
            },
            photo,
            _dir: dir,
        }
    }

    impl Desk {
        fn kept(&self, folder: &str) -> PathBuf {
            let name = Source::of(&self.photo).unwrap().file_name();
            self.cache.root.join(folder).join(name)
        }

        /// Puts a blue thumbnail for the photo as it is now, to tell it from the photo.
        fn put_blue(&self) {
            let source = Source::of(&self.photo).unwrap();
            let blue = RgbaImage::from_pixel(512, 256, BLUE);
            self.cache.write(&source, &blue).unwrap();
        }

        fn color(&self) -> Rgba<u8> {
            let loaded = self.cache.thumbnail(&self.photo, 384).unwrap();
            assert_eq!(loaded.size, (1600, 800));
            assert_eq!(loaded.levels[0].dimensions(), (384, 192));
            *loaded.levels[0].get_pixel(10, 10)
        }
    }

    #[test]
    fn the_name_is_the_one_of_the_specification() {
        // Its own example.
        let source = Source {
            address: address(Path::new("/home/jens/photos/me.png")).unwrap(),
            modified: 0,
            bytes: 0,
        };
        assert_eq!(source.address, "file:///home/jens/photos/me.png");
        assert_eq!(source.file_name(), "c6ee772d9e49320e97ec29a7eb5b1697.png");
        assert_eq!(
            address(Path::new("/a b/ñ#(1);[2].jpg")).unwrap(),
            "file:///a%20b/%C3%B1%23(1)%3B%5B2%5D.jpg"
        );
        assert_eq!(address(Path::new("a.jpg")), None);
    }

    #[test]
    fn the_first_time_writes_it_and_the_next_one_reads_it() {
        let desk = desk();
        assert_eq!(desk.color(), RED);
        let kept = desk.kept("x-large");
        assert_eq!(image::image_dimensions(&kept).unwrap(), (512, 256));
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&kept), 0o600);
        assert_eq!(mode(kept.parent().unwrap()), 0o700);
        let files = fs::read_dir(kept.parent().unwrap()).unwrap().count();
        assert_eq!(files, 1, "nothing half written stays");
        desk.put_blue();
        assert_eq!(desk.color(), BLUE);
        fs::create_dir(desk.cache.root.join("xx-large")).unwrap();
        fs::rename(&kept, desk.kept("xx-large")).unwrap();
        assert_eq!(desk.color(), BLUE, "from the larger size");
    }

    #[test]
    fn a_photo_that_changes_is_read_again() {
        let desk = desk();
        desk.put_blue();
        let file = File::options().write(true).open(&desk.photo).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(600))
            .unwrap();
        assert_eq!(desk.color(), RED);
    }

    #[test]
    fn a_broken_thumbnail_is_written_again() {
        let desk = desk();
        desk.put_blue();
        let kept = desk.kept("x-large");
        let whole = fs::read(&kept).unwrap();
        for bytes in [&whole[..whole.len() / 2], b"text", b""] {
            fs::write(&kept, bytes).unwrap();
            assert_eq!(desk.color(), RED);
            assert!(fs::read(&kept).unwrap().len() > 100);
        }
    }

    #[test]
    fn a_folder_that_cannot_be_written_does_not_matter() {
        let desk = desk();
        fs::create_dir_all(desk.cache.root.parent().unwrap()).unwrap();
        fs::write(&desk.cache.root, "a file in its place").unwrap();
        assert_eq!(desk.color(), RED);
    }

    #[test]
    fn small_images_and_thumbnails_are_not_kept() {
        let desk = desk();
        RgbaImage::from_pixel(512, 100, RED)
            .save(&desk.photo)
            .unwrap();
        desk.cache.thumbnail(&desk.photo, 384).unwrap();
        assert!(!desk.cache.root.exists());
        let inside = desk.cache.root.join("a.png");
        fs::create_dir_all(&desk.cache.root).unwrap();
        RgbaImage::from_pixel(900, 900, RED).save(&inside).unwrap();
        desk.cache.thumbnail(&inside, 384).unwrap();
        assert!(!desk.cache.root.join("x-large").exists());
    }

    #[test]
    fn a_turned_photo_keeps_its_size() {
        let desk = desk();
        let photo = desk.photo.with_extension("jpg");
        image::RgbImage::from_fn(1200, 600, |x, _| {
            image::Rgb(if x < 600 { [255, 0, 0] } else { [0, 0, 255] })
        })
        .save(&photo)
        .unwrap();
        let edit = Edit::default().turned(Turn::RIGHT, (1200, 600));
        let options = crate::save::Options {
            quality: 90,
            keep_data: true,
        };
        crate::save::save(&photo, &photo, &edit, options).unwrap();
        let first = desk.cache.thumbnail(&photo, 384).unwrap();
        let again = desk.cache.thumbnail(&photo, 384).unwrap();
        for loaded in [first, again] {
            assert_eq!(loaded.size, (600, 1200));
            assert_eq!(loaded.levels[0].dimensions(), (192, 384));
        }
    }
}

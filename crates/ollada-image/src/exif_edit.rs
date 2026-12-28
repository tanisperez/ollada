//! Changing the camera data of a photo (EXIF, which is a TIFF file inside the photo) without
//! rewriting what Ollada does not know.

const ORIENTATION: u16 = 0x0112;
const SHORT: u16 = 3;
/// The bytes of an entry of a directory: tag, type, count and value.
const ENTRY: usize = 12;

/// The numbers of a TIFF file, in the order of bytes it says.
struct Tiff<'a> {
    bytes: &'a [u8],
    little: bool,
}

impl<'a> Tiff<'a> {
    fn new(bytes: &'a [u8]) -> Option<Self> {
        let little = match bytes.get(..4)? {
            [b'I', b'I', 42, 0] => true,
            [b'M', b'M', 0, 42] => false,
            _ => return None,
        };
        Some(Tiff { bytes, little })
    }

    fn short(&self, at: usize) -> Option<u16> {
        let two = self.bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(match self.little {
            true => u16::from_le_bytes(two),
            false => u16::from_be_bytes(two),
        })
    }

    fn long(&self, at: usize) -> Option<u32> {
        let four = self.bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(match self.little {
            true => u32::from_le_bytes(four),
            false => u32::from_be_bytes(four),
        })
    }

    /// Where the first directory is and how many entries it has.
    fn directory(&self) -> Option<(usize, usize)> {
        let at = usize::try_from(self.long(4)?).ok()?;
        let count = usize::from(self.short(at)?);
        // The entries and the place of the next directory must be there.
        self.bytes.get(at..at.checked_add(2 + count * ENTRY + 4)?)?;
        Some((at, count))
    }
}

/// The data of a photo with only its orientation.
pub fn only_orientation(value: u16) -> Vec<u8> {
    let mut bytes = b"II\x2a\0\x08\0\0\0\x01\0".to_vec();
    bytes.extend(entry(value, true));
    bytes.extend([0; 4]);
    bytes
}

fn entry(value: u16, little: bool) -> Vec<u8> {
    let short = |value: u16| match little {
        true => value.to_le_bytes(),
        false => value.to_be_bytes(),
    };
    let count = match little {
        true => 1u32.to_le_bytes(),
        false => 1u32.to_be_bytes(),
    };
    [
        &short(ORIENTATION)[..],
        &short(SHORT),
        &count,
        &short(value),
        &[0, 0],
    ]
    .concat()
}

/// The same data with another orientation, `None` when it cannot be understood.
pub fn with_orientation(exif: &[u8], value: u16) -> Option<Vec<u8>> {
    let tiff = Tiff::new(exif)?;
    let (at, count) = tiff.directory()?;
    let entries = at + 2;
    let new = entry(value, tiff.little);
    let mut bytes = exif.to_vec();
    for index in 0..count {
        let place = entries + index * ENTRY;
        let tag = tiff.short(place)?;
        if tag == ORIENTATION {
            bytes[place..place + ENTRY].copy_from_slice(&new);
            return Some(bytes);
        }
    }
    // Without the tag, the directory is written again at the end with one more entry. The places of
    // the values count from the start of the data, so they do not change.
    let end = entries + count * ENTRY;
    let mut sorted: Vec<&[u8]> = exif[entries..end]
        .as_chunks::<ENTRY>()
        .0
        .iter()
        .map(<[u8; ENTRY]>::as_slice)
        .collect();
    let before = (0..count)
        .take_while(|index| {
            tiff.short(entries + index * ENTRY)
                .is_some_and(|tag| tag < ORIENTATION)
        })
        .count();
    sorted.insert(before, &new);
    if bytes.len() % 2 == 1 {
        bytes.push(0);
    }
    let place = u32::try_from(bytes.len()).ok()?;
    let total = u16::try_from(sorted.len()).ok()?;
    let (place, total) = match tiff.little {
        true => (place.to_le_bytes(), total.to_le_bytes()),
        false => (place.to_be_bytes(), total.to_be_bytes()),
    };
    bytes.extend(total);
    bytes.extend(sorted.concat());
    bytes.extend(&exif[end..end + 4]);
    bytes[4..8].copy_from_slice(&place);
    Some(bytes)
}

/// Lets go of the small picture inside the data, which would show what a crop took out.
pub fn without_thumbnail(exif: &[u8]) -> Option<Vec<u8>> {
    let tiff = Tiff::new(exif)?;
    let (at, count) = tiff.directory()?;
    let next = at + 2 + count * ENTRY;
    let mut bytes = exif.to_vec();
    if let Some(thumbnail) = usize::try_from(tiff.long(next)?).ok().filter(|at| *at > 0) {
        erase_picture(&tiff, thumbnail, &mut bytes);
    }
    bytes[next..next + 4].fill(0);
    Some(bytes)
}

/// Overwrites the picture the directory at `at` points to: without it, its bytes would stay in the
/// file even when nothing leads to them.
fn erase_picture(tiff: &Tiff, at: usize, bytes: &mut [u8]) {
    const START: u16 = 0x0201;
    const LENGTH: u16 = 0x0202;
    let Some(count) = tiff.short(at).map(usize::from) else {
        return;
    };
    let value = |wanted: u16| {
        (0..count)
            .map(|index| at + 2 + index * ENTRY)
            .find(|place| tiff.short(*place) == Some(wanted))
            .and_then(|place| usize::try_from(tiff.long(place + 8)?).ok())
    };
    if let (Some(start), Some(length)) = (value(START), value(LENGTH))
        && let Some(end) = start.checked_add(length)
        && let Some(picture) = bytes.get_mut(start..end)
    {
        picture.fill(0);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn orientation(bytes: &[u8]) -> Option<u32> {
        let exif = exif::Reader::new().read_raw(bytes.to_vec()).unwrap();
        exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
            .and_then(|field| field.value.get_uint(0))
    }

    /// Big endian, with the maker (0x010f) and the date (0x0132), and a picture after them.
    fn camera() -> Vec<u8> {
        let mut bytes = b"MM\0\x2a\0\0\0\x08\0\x02".to_vec();
        bytes.extend(b"\x01\x0f\0\x02\0\0\0\x04Fuj\0");
        bytes.extend(b"\x01\x32\0\x02\0\0\0\x04now\0");
        bytes.extend(b"\0\0\0\x26");
        bytes.extend(b"\0\x02");
        bytes.extend(b"\x02\x01\0\x04\0\0\0\x01\0\0\0\x44");
        bytes.extend(b"\x02\x02\0\x04\0\0\0\x01\0\0\0\x06");
        bytes.extend(b"\0\0\0\0");
        bytes.extend(b"SECRET");
        bytes
    }

    #[test]
    fn the_orientation_changes_or_is_added() {
        let new = only_orientation(6);
        assert_eq!(orientation(&new), Some(6));
        assert_eq!(orientation(&with_orientation(&new, 3).unwrap()), Some(3));
        let added = with_orientation(&camera(), 8).unwrap();
        assert_eq!(orientation(&added), Some(8));
        let exif = exif::Reader::new().read_raw(added).unwrap();
        for (tag, value) in [(exif::Tag::Make, "Fuj"), (exif::Tag::DateTime, "now")] {
            let field = exif.get_field(tag, exif::In::PRIMARY).unwrap();
            assert!(field.display_value().to_string().contains(value));
        }
    }

    #[test]
    fn the_small_picture_goes_away_for_good() {
        let clean = without_thumbnail(&camera()).unwrap();
        assert!(!clean.windows(6).any(|part| part == b"SECRET"));
        assert_eq!(clean.len(), camera().len());
        assert!(exif::Reader::new().read_raw(clean).is_ok());
    }

    #[test]
    fn nonsense_is_left_alone() {
        for bytes in [
            &b""[..],
            b"II\x2a\0\xff\xff\xff\xff",
            b"MM\0\x2a\0\0\0\x08\xff\xff",
        ] {
            assert_eq!(with_orientation(bytes, 6), None);
            assert_eq!(without_thumbnail(bytes), None);
        }
    }
}

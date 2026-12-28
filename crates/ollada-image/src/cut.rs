//! Getting an image ready for the graphics card: blue first, and in pieces when it is larger than
//! a texture can be.

use crate::Pixels;

/// An image with a longer side is cut. Every graphics card of the last ten years takes this.
const LARGEST: u32 = 4096;
/// The side of a piece.
const PIECE: u32 = 2048;

/// A piece of an image.
#[derive(Debug, Clone)]
pub struct Piece {
    /// The part of the image it stands for: left, top, width and height.
    pub part: [u32; 4],
    /// The part its pixels cover: one more at each side, so the seams do not show when the
    /// graphics card mixes neighbors.
    pub covers: [u32; 4],
    /// Blue, green, red and alpha.
    pub pixels: Pixels,
}

/// Cuts an image and puts blue first.
pub fn cut(pixels: Pixels) -> Vec<Piece> {
    let (width, height) = pixels.dimensions();
    if width.max(height) <= LARGEST {
        let whole = [0, 0, width, height];
        return vec![Piece {
            part: whole,
            covers: whole,
            pixels: blue_first(pixels),
        }];
    }
    let starts = |size: u32| (0..size).step_by(PIECE as usize);
    starts(height)
        .flat_map(|y| starts(width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let part = [x, y, PIECE.min(width - x), PIECE.min(height - y)];
            let (left, top) = (x.saturating_sub(1), y.saturating_sub(1));
            let right = (x + part[2] + 1).min(width);
            let bottom = (y + part[3] + 1).min(height);
            let covers = [left, top, right - left, bottom - top];
            let piece = image::imageops::crop_imm(&pixels, left, top, covers[2], covers[3]);
            Piece {
                part,
                covers,
                pixels: blue_first(piece.to_image()),
            }
        })
        .collect()
}

fn blue_first(mut pixels: Pixels) -> Pixels {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    pixels
}

#[cfg(test)]
mod tests {
    use image::Rgba;
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn a_common_photo_is_one_piece() {
        let pieces = cut(Pixels::from_pixel(4000, 30, Rgba([1, 2, 3, 4])));
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].part, [0, 0, 4000, 30]);
        assert_eq!(pieces[0].pixels.get_pixel(9, 9).0, [3, 2, 1, 4]);
    }

    #[test]
    fn a_panorama_is_cut_without_gaps() {
        let panorama = Pixels::from_fn(5000, 10, |x, _| Rgba([(x % 251) as u8, 0, 0, 255]));
        let pieces = cut(panorama);
        let parts: Vec<_> = pieces.iter().map(|piece| piece.part).collect();
        assert_eq!(
            parts,
            [[0, 0, 2048, 10], [2048, 0, 2048, 10], [4096, 0, 904, 10]]
        );
        assert_eq!(pieces[1].covers, [2047, 0, 2050, 10]);
        let first = pieces[1].pixels.get_pixel(1, 0).0;
        assert_eq!(first, [0, 0, (2048 % 251) as u8, 255]);
    }
}

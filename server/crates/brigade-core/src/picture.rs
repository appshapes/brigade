//! A team's own picture, which its owner chose: one small square that the app shows left of the team's name.
//!
//! The browser makes the square and the server looks at what came: which of the two kinds it is by its bytes and never
//! by a name, and how large it is by its header. It does not draw it, so what follows the header is the browser's to
//! read; one that no browser can read is shown as none.

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::hash::sha256_hex_of;

/// How wide and how high it is, in pixels.
pub const SIDE: u32 = 128;
/// The most bytes it has.
pub const MAX_BYTES: usize = 32 << 10;

/// A picture as the team keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    /// The SHA-256 of its bytes: a page that has it already says so by this.
    pub hash: String,
    /// The whole of it, as the address that an `img` takes.
    pub url: String,
}

impl Picture {
    /// The picture of these bytes, which `encoded` is in base64.
    ///
    /// # Errors
    /// `invalid_input` when they are no PNG and no JPEG of the size there is, or too many.
    pub fn of(bytes: &[u8], encoded: &str) -> Result<Self, Error> {
        if bytes.len() > MAX_BYTES {
            return Err(Error::too_long("picture", MAX_BYTES, bytes.len(), "bytes"));
        }
        let (kind, size) = png(bytes)
            .map(|size| ("png", size))
            .or_else(|| jpeg(bytes).map(|size| ("jpeg", size)))
            .ok_or_else(|| Error::invalid_value("picture", "a PNG or a JPEG"))?;
        if size != (SIDE, SIDE) {
            return Err(Error::invalid_value("picture", "128 pixels wide and as high"));
        }
        Ok(Self {
            hash: sha256_hex_of(bytes),
            url: format!("data:image/{kind};base64,{encoded}"),
        })
    }
}

/// The four kinds of picture that the app shows, each by its media type, and how wide and how high one is as it is shown; none
/// for anything else, whatever its name says.
#[must_use]
pub fn shown(bytes: &[u8]) -> Option<(&'static str, u32, u32)> {
    let (kind, (wide, high)) = png(bytes)
        .map(|sides| ("image/png", sides))
        .or_else(|| {
            jpeg(bytes).map(|sides| ("image/jpeg", if lies(bytes) { (sides.1, sides.0) } else { sides }))
        })
        .or_else(|| gif(bytes).map(|sides| ("image/gif", sides)))
        .or_else(|| webp(bytes).map(|sides| ("image/webp", sides)))?;
    (wide > 0 && high > 0).then_some((kind, wide, high))
}

fn two(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        bytes.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn gif(bytes: &[u8]) -> Option<(u32, u32)> {
    let rest = bytes
        .strip_prefix(b"GIF87a")
        .or_else(|| bytes.strip_prefix(b"GIF89a"))?;
    Some((two(rest, 0)?, two(rest, 2)?))
}

/// The three forms of a WebP: with losses, without, and with more than a picture in it.
fn webp(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(8..12)? != b"WEBP" {
        return None;
    }
    let chunk = bytes.strip_prefix(b"RIFF")?.get(8..)?;
    let of = chunk.get(8..)?;
    let three = |at: usize| Some(two(of, at)? | u32::from(*of.get(at + 2)?) << 16);
    match chunk.get(..4)? {
        b"VP8 " if of.get(3..6)? == b"\x9d\x01\x2a" => Some((two(of, 6)? & 0x3fff, two(of, 8)? & 0x3fff)),
        b"VP8L" if of.first() == Some(&0x2f) => {
            let sides = two(of, 1)? | two(of, 3)? << 16;
            Some(((sides & 0x3fff) + 1, (sides >> 14 & 0x3fff) + 1))
        }
        b"VP8X" => Some((three(4)? + 1, three(7)? + 1)),
        _ => None,
    }
}

/// Whether a JPEG lies on its side: a camera writes the picture as it held it, and says beside it which way is up.
fn lies(bytes: &[u8]) -> bool {
    turned(bytes).is_some_and(|turned| (5..=8).contains(&turned))
}

fn turned(bytes: &[u8]) -> Option<u32> {
    const TURNED: u32 = 0x0112;
    let mut rest = bytes.strip_prefix(b"\xff\xd8")?;
    loop {
        let [0xff, marker, after @ ..] = rest else {
            return None;
        };
        let length = usize::from(u16::from_be_bytes(after.get(..2)?.try_into().ok()?)).max(2);
        match marker {
            0xe1 if after.get(2..8) == Some(b"Exif\0\0") => {
                let of = after.get(8..length)?;
                let is_little = of.get(..2)? == b"II";
                let number = |at: usize, long: usize| {
                    let digits = of.get(at..at.checked_add(long)?)?;
                    let add = |sum: u32, digit: &u8| sum << 8 | u32::from(*digit);
                    Some(match is_little {
                        true => digits.iter().rev().fold(0, add),
                        false => digits.iter().fold(0, add),
                    })
                };
                let first = usize::try_from(number(4, 4)?).ok()?;
                let mut entries =
                    (0..usize::try_from(number(first, 2)?).ok()?).map(|nth| first + 2 + 12 * nth);
                return number(entries.find(|at| number(*at, 2) == Some(TURNED))? + 8, 2);
            }
            // Each part before the picture has a length.
            0xc0..=0xcf | 0xdb..=0xfe if *marker != 0xc0 && *marker != 0xc2 => rest = after.get(length..)?,
            _ => return None,
        }
    }
}

/// How wide and how high a PNG says it is; none when it is no PNG.
fn png(bytes: &[u8]) -> Option<(u32, u32)> {
    let header = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR")?;
    let four = |at: usize| Some(u32::from_be_bytes(header.get(at..at + 4)?.try_into().ok()?));
    Some((four(0)?, four(4)?))
}

/// How wide and how high a JPEG says it is; none when it is no JPEG, or says nothing of it before its picture begins.
fn jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut rest = bytes.strip_prefix(b"\xff\xd8")?;
    loop {
        let [0xff, marker, after @ ..] = rest else {
            return None;
        };
        let two = |at: usize| Some(u16::from_be_bytes(after.get(at..at + 2)?.try_into().ok()?));
        match marker {
            // Any number of these may stand before a marker.
            0xff => rest = &rest[1..],
            // The frame's own header, of every kind of frame: its length, a byte, the height and the width.
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return Some((u32::from(two(5)?), u32::from(two(3)?)));
            }
            // The picture begins, or ends, or a marker stands here that has no length.
            0x00 | 0x01 | 0xd0..=0xda => return None,
            _ => rest = after.get(usize::from(two(0)?.max(2))..)?,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.extend(b"\x08\x02\x00\x00\x00");
        bytes
    }

    fn a_jpeg(frame: u8, width: u16, height: u16) -> Vec<u8> {
        let mut bytes = b"\xff\xd8\xff\xe0\x00\x06JFIF\xff\xff\xdb\x00\x03\x00\xff".to_vec();
        bytes.extend([frame, 0, 11, 8]);
        bytes.extend(height.to_be_bytes());
        bytes.extend(width.to_be_bytes());
        bytes
    }

    #[test]
    fn a_picture_is_known_by_its_bytes() {
        let png = Picture::of(&a_png(128, 128), "AAAA").unwrap();
        assert_eq!(png.url, "data:image/png;base64,AAAA");
        assert_eq!(png.hash, sha256_hex_of(&a_png(128, 128)));
        for frame in [0xc0, 0xc2] {
            let jpeg = Picture::of(&a_jpeg(frame, 128, 128), "BBBB").unwrap();
            assert_eq!(jpeg.url, "data:image/jpeg;base64,BBBB");
        }
    }

    #[test]
    fn a_picture_that_is_shown_says_its_sides_as_it_is_shown() {
        let webp = |chunk: &[u8]| [b"RIFF\0\0\0\0WEBP", chunk].concat();
        let exif = |order: &[u8], entry: &[u8]| {
            let of = [b"Exif\0\0", order, entry].concat();
            let length = u16::try_from(of.len() + 2).unwrap().to_be_bytes();
            let mut bytes = [b"\xff\xd8\xff\xe1".as_slice(), &length, &of].concat();
            bytes.extend(&a_jpeg(0xc0, 40, 30)[2..]);
            bytes
        };
        let (little, big) = (b"II\x2a\0\x08\0\0\0\x01\0", b"MM\0\x2a\0\0\0\x08\0\x01");
        for (bytes, is) in [
            (a_png(1170, 2532), Some(("image/png", 1170, 2532))),
            (a_jpeg(0xc2, 40, 30), Some(("image/jpeg", 40, 30))),
            (
                exif(little, b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0"),
                Some(("image/jpeg", 30, 40)),
            ),
            (
                exif(big, b"\x01\x12\0\x03\0\0\0\x01\0\x08\0\0"),
                Some(("image/jpeg", 30, 40)),
            ),
            (
                exif(big, b"\x01\x12\0\x03\0\0\0\x01\0\x03\0\0"),
                Some(("image/jpeg", 40, 30)),
            ),
            // Its place is said to be far behind the end, or no entry says which way is up.
            (
                exif(b"II\x2a\0\xff\xff\xff\xff", b""),
                Some(("image/jpeg", 40, 30)),
            ),
            (exif(big, b""), Some(("image/jpeg", 40, 30))),
            (b"GIF89a\x80\x02\x40\x00".to_vec(), Some(("image/gif", 640, 64))),
            (b"GIF89a\0\0\x40\x00".to_vec(), None),
            (
                webp(b"VP8 \0\0\0\0\x30\x01\0\x9d\x01\x2a\x80\x42\x40\x00"),
                Some(("image/webp", 640, 64)),
            ),
            // 640 and 64, each less one, in fourteen bits.
            (
                webp(b"VP8L\0\0\0\0\x2f\x7f\xc2\x0f\0"),
                Some(("image/webp", 640, 64)),
            ),
            (
                webp(b"VP8X\0\0\0\0\0\0\0\0\x7f\x02\0\x3f\0\0"),
                Some(("image/webp", 640, 64)),
            ),
            (webp(b"VP8L"), None),
            (webp(b"ALPH\0\0\0\0\0\0\0\0"), None),
            (b"RIFF\0\0\0\0WAVEfmt ".to_vec(), None),
            (
                b"<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'/>".to_vec(),
                None,
            ),
            (Vec::new(), None),
        ] {
            assert_eq!(shown(&bytes), is, "{bytes:?}");
            // One that is cut anywhere is none, or says the same, and ends nothing.
            for end in 0..bytes.len() {
                let cut = shown(&bytes[..end]);
                assert!(
                    cut.is_none() || cut.map(|cut| cut.0) == is.map(|is| is.0),
                    "{end}: {bytes:?}"
                );
            }
        }
    }

    #[test]
    fn anything_else_is_refused() {
        let mut cut_png = a_png(128, 128);
        cut_png.truncate(20);
        let mut cut_jpeg = a_jpeg(0xc0, 128, 128);
        cut_jpeg.truncate(cut_jpeg.len() - 1);
        let refused = [
            a_png(127, 128),
            a_png(128, 256),
            a_jpeg(0xc0, 128, 64),
            a_jpeg(0xc0, 64, 128),
            cut_png,
            cut_jpeg,
            // A table where the frame's header has to be, and a picture that begins before it.
            a_jpeg(0xc4, 128, 128),
            a_jpeg(0xda, 128, 128),
            b"\xff\xd8\xff\xe0\x00\x00".to_vec(),
            b"\xff\xd8".to_vec(),
            b"GIF89a\x80\x00\x80\x00".to_vec(),
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"/>"#.to_vec(),
            Vec::new(),
        ];
        for bytes in refused {
            assert!(Picture::of(&bytes, "").is_err(), "{bytes:?}");
        }
        let mut large = a_png(128, 128);
        large.resize(MAX_BYTES, 0);
        assert!(Picture::of(&large, "").is_ok());
        large.push(0);
        assert!(Picture::of(&large, "").is_err());
    }
}

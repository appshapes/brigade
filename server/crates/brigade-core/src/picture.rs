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

// SPDX-License-Identifier: MIT
//! The pictures of a chat message (mitcad#3312): the View's picture, the
//! pictures the user attached in the panel (drop, paste, Attach Image…) and
//! a caller's own (Refine with AI's screenshot), each PNG or JPEG as base64.
//!
//! Every picture is read before it goes: its real media type comes from
//! its data (a JPEG named `.png` goes as `image/jpeg`), and its size in
//! pixels from its header. The limits are checked when the panel takes a
//! picture (the op `pictures_check`) and again for every message an agent
//! is given ([`super::pictures`]):
//!
//! | limit | value |
//! |---|---|
//! | one picture's size | [`MAX_PICTURE_BYTES`] (4 MiB, as a comment's image) |
//! | one picture's width and height | [`MAX_PICTURE_SIDE`] pixels each |
//! | pictures in one message | [`MAX_PICTURES`], the View's picture counted |
//! | all pictures of one message | [`MAX_MESSAGE_PICTURE_BYTES`] together |
//!
//! Sizes count the picture's bytes, not its base64 (4/3 of them).

use serde_json::{Value, json};

/// The most bytes one picture may have.
pub const MAX_PICTURE_BYTES: usize = 4 << 20;
/// The most pixels a picture may be wide, and high.
pub const MAX_PICTURE_SIDE: u64 = 8000;
/// The most pictures one message may carry, the View's picture counted.
pub const MAX_PICTURES: usize = 10;
/// The most bytes all pictures of one message may have together.
pub const MAX_MESSAGE_PICTURE_BYTES: usize = 16 << 20;

/// One picture read: its real media type, size in pixels and bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    pub media_type: &'static str,
    pub width: u64,
    pub height: u64,
    pub bytes: usize,
}

/// Why pictures cannot go, with the numbers of the limit passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// A media type other than PNG or JPEG was given, or the data is
    /// neither.
    NotPicture {
        index: usize,
    },
    /// The data is no base64, or a PNG or JPEG whose header cannot be read.
    Unreadable {
        index: usize,
    },
    TooLarge {
        index: usize,
        bytes: usize,
    },
    TooWide {
        index: usize,
        width: u64,
        height: u64,
    },
    TooMany {
        count: usize,
    },
    TotalTooLarge {
        bytes: usize,
    },
}

impl Problem {
    /// The problem as the op's answer: `problem` (its code), `index` (of
    /// the picture, where one is meant), `limit` and the values passed.
    pub fn to_json(&self) -> Value {
        match *self {
            Problem::NotPicture { index } => json!({"problem": "not_picture", "index": index}),
            Problem::Unreadable { index } => json!({"problem": "unreadable", "index": index}),
            Problem::TooLarge { index, bytes } => json!({"problem": "too_large", "index": index,
                "bytes": bytes, "limit": MAX_PICTURE_BYTES}),
            Problem::TooWide {
                index,
                width,
                height,
            } => json!({"problem": "too_wide", "index": index, "width": width,
                "height": height, "limit": MAX_PICTURE_SIDE}),
            Problem::TooMany { count } => {
                json!({"problem": "too_many", "count": count, "limit": MAX_PICTURES})
            }
            Problem::TotalTooLarge { bytes } => json!({"problem": "total_too_large",
                "bytes": bytes, "limit": MAX_MESSAGE_PICTURE_BYTES}),
        }
    }

    /// The problem in words for an agent's error (the panel words its own
    /// from [`Problem::to_json`]).
    pub fn message(&self) -> String {
        const MIB: f64 = (1 << 20) as f64;
        match *self {
            Problem::NotPicture { .. } => "a picture must be PNG or JPEG".to_owned(),
            Problem::Unreadable { .. } => {
                "a picture must be base64 data of a readable PNG or JPEG image".to_owned()
            }
            Problem::TooLarge { bytes, .. } => format!(
                "a picture is {:.1} MB, more than the {} MB a picture may be",
                bytes as f64 / MIB,
                MAX_PICTURE_BYTES >> 20
            ),
            Problem::TooWide { width, height, .. } => format!(
                "a picture is {width} x {height} pixels, more than {MAX_PICTURE_SIDE} pixels wide or high"
            ),
            Problem::TooMany { count } => format!(
                "the message has {count} pictures, more than the {MAX_PICTURES} a message may carry"
            ),
            Problem::TotalTooLarge { bytes } => format!(
                "the message's pictures are {:.1} MB together, more than the {} MB a message may carry",
                bytes as f64 / MIB,
                MAX_MESSAGE_PICTURE_BYTES >> 20
            ),
        }
    }
}

/// The pictures of `images` (`media_type` optional, `data`: base64), read
/// and checked against every limit, or the first problem.
pub fn check(images: &[Value]) -> Result<Vec<Picture>, Problem> {
    if images.len() > MAX_PICTURES {
        return Err(Problem::TooMany {
            count: images.len(),
        });
    }
    let mut found = Vec::with_capacity(images.len());
    let mut total = 0usize;
    for (index, image) in images.iter().enumerate() {
        let declared = image
            .get("media_type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !matches!(declared, "" | "image/png" | "image/jpeg") {
            return Err(Problem::NotPicture { index });
        }
        let data = image
            .get("data")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let picture = read(data).map_err(|unreadable| {
            if unreadable {
                Problem::Unreadable { index }
            } else {
                Problem::NotPicture { index }
            }
        })?;
        if picture.bytes > MAX_PICTURE_BYTES {
            return Err(Problem::TooLarge {
                index,
                bytes: picture.bytes,
            });
        }
        if picture.width > MAX_PICTURE_SIDE || picture.height > MAX_PICTURE_SIDE {
            return Err(Problem::TooWide {
                index,
                width: picture.width,
                height: picture.height,
            });
        }
        total += picture.bytes;
        found.push(picture);
    }
    if total > MAX_MESSAGE_PICTURE_BYTES {
        return Err(Problem::TotalTooLarge { bytes: total });
    }
    Ok(found)
}

/// The op `pictures_check`: `images` (`media_type` optional, `data`) →
/// `ok`, `pictures` (`media_type`, `width`, `height`, `bytes`), `bytes`
/// (all together) and the limits; or `ok: false` with the problem
/// ([`Problem::to_json`]).
pub fn check_request(request: &Value) -> Value {
    let images = request
        .get("images")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut limits = json!({
        "picture_bytes": MAX_PICTURE_BYTES,
        "picture_side": MAX_PICTURE_SIDE,
        "pictures": MAX_PICTURES,
        "message_bytes": MAX_MESSAGE_PICTURE_BYTES,
    });
    // The WebP, SVG and PDF references converted into pictures
    // (mitcad#3550).
    if let (Some(all), Value::Object(references)) =
        (limits.as_object_mut(), super::references::limits())
    {
        all.extend(references);
    }
    match check(images) {
        Ok(pictures) => json!({
            "ok": true,
            "bytes": pictures.iter().map(|picture| picture.bytes).sum::<usize>(),
            "pictures": pictures.iter().map(|picture| json!({
                "media_type": picture.media_type,
                "width": picture.width,
                "height": picture.height,
                "bytes": picture.bytes,
            })).collect::<Vec<_>>(),
            "limits": limits,
        }),
        Err(problem) => {
            let mut answer = problem.to_json();
            answer["ok"] = json!(false);
            answer["limits"] = limits;
            answer
        }
    }
}

/// One picture's base64 `data` read: Err(true) when it is no base64 or its
/// header cannot be read, Err(false) when it is no PNG or JPEG.
fn read(data: &str) -> Result<Picture, bool> {
    let bytes = decode_base64(data).ok_or(true)?;
    let (media_type, size) = if bytes.starts_with(PNG_SIGNATURE) {
        ("image/png", png_size(&bytes))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ("image/jpeg", jpeg_size(&bytes))
    } else {
        return Err(false);
    };
    let (width, height) = size.ok_or(true)?;
    if width == 0 || height == 0 {
        return Err(true);
    }
    Ok(Picture {
        media_type,
        width,
        height,
        bytes: bytes.len(),
    })
}

const PNG_SIGNATURE: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// A PNG's size from its first chunk, which must be `IHDR`.
fn png_size(bytes: &[u8]) -> Option<(u64, u64)> {
    if bytes.len() < 24 || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let be = |at: usize| {
        u64::from(u32::from_be_bytes([
            bytes[at],
            bytes[at + 1],
            bytes[at + 2],
            bytes[at + 3],
        ]))
    };
    Some((be(16), be(20)))
}

/// A JPEG's size from its frame header (an SOF marker), the segments
/// before it skipped.
fn jpeg_size(bytes: &[u8]) -> Option<(u64, u64)> {
    let mut at = 2usize;
    loop {
        // Fill bytes before a marker.
        while *bytes.get(at)? == 0xFF && *bytes.get(at + 1)? == 0xFF {
            at += 1;
        }
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        at += 2;
        // Markers without a length.
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        // The scan starts (or the image ends) before a frame header.
        if marker == 0xDA || marker == 0xD9 {
            return None;
        }
        let length = usize::from(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        if length < 2 {
            return None;
        }
        let frame = (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if frame {
            // Length, precision, height, width.
            let height = u16::from_be_bytes([*bytes.get(at + 3)?, *bytes.get(at + 4)?]);
            let width = u16::from_be_bytes([*bytes.get(at + 5)?, *bytes.get(at + 6)?]);
            return Some((u64::from(width), u64::from(height)));
        }
        at += length;
    }
}

/// Standard base64 (with or without its padding) as bytes; None for any
/// other character or a length no base64 has.
pub(crate) fn decode_base64(data: &str) -> Option<Vec<u8>> {
    let text = data.trim_end_matches('=');
    if data.len() - text.len() > 2 || text.len() % 4 == 1 || text.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Bytes as standard base64 with its padding (tests).
#[cfg(test)]
pub(crate) fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for (i, shift) in [18u32, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> shift) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The start of a PNG of `width` x `height` pixels, padded to `bytes`
/// (tests: the header is all a check reads).
#[cfg(test)]
pub(crate) fn test_png(width: u32, height: u32, bytes: usize) -> String {
    let mut data = PNG_SIGNATURE.to_vec();
    data.extend_from_slice(&13u32.to_be_bytes());
    data.extend_from_slice(b"IHDR");
    data.extend_from_slice(&width.to_be_bytes());
    data.extend_from_slice(&height.to_be_bytes());
    data.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    data.resize(bytes.max(data.len()), 0);
    encode_base64(&data)
}

/// The start of a JPEG of `width` x `height` pixels: an APP0 segment, then
/// its frame header (tests).
#[cfg(test)]
pub(crate) fn test_jpeg(width: u16, height: u16) -> String {
    let mut data = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
    data.extend_from_slice(b"JFIF\0");
    data.extend_from_slice(&[1, 1, 0, 0, 1, 0, 1, 0, 0]);
    data.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 8]);
    data.extend_from_slice(&height.to_be_bytes());
    data.extend_from_slice(&width.to_be_bytes());
    data.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    data.extend_from_slice(&[0xFF, 0xD9]);
    encode_base64(&data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(media: &str, data: &str) -> Value {
        json!({"media_type": media, "data": data})
    }

    #[test]
    fn base64_round_trips_and_refuses_other_text() {
        for length in 0..9 {
            let bytes: Vec<u8> = (0..length).map(|i| (i * 37 + 11) as u8).collect();
            let text = encode_base64(&bytes);
            if length > 0 {
                assert_eq!(decode_base64(&text).unwrap(), bytes);
                assert_eq!(decode_base64(text.trim_end_matches('=')).unwrap(), bytes);
            }
        }
        assert!(decode_base64("").is_none());
        assert!(decode_base64("ab$d").is_none());
        assert!(decode_base64("abcde").is_none());
        assert!(decode_base64("ab===").is_none());
    }

    #[test]
    fn the_media_type_comes_from_the_data() {
        // A JPEG given as PNG goes as image/jpeg; a PNG without a media
        // type as image/png.
        let pictures = check(&[
            image("image/png", &test_jpeg(640, 480)),
            json!({"data": test_png(30, 20, 100)}),
        ])
        .unwrap();
        assert_eq!(pictures[0].media_type, "image/jpeg");
        assert_eq!((pictures[0].width, pictures[0].height), (640, 480));
        assert_eq!(pictures[1].media_type, "image/png");
        assert_eq!((pictures[1].width, pictures[1].height), (30, 20));
        assert_eq!(pictures[1].bytes, 100);
    }

    #[test]
    fn other_formats_and_broken_data_are_refused() {
        assert_eq!(
            check(&[image("image/gif", &test_png(1, 1, 0))]),
            Err(Problem::NotPicture { index: 0 })
        );
        // GIF data given as PNG.
        assert_eq!(
            check(&[image(
                "image/png",
                &encode_base64(b"GIF89a\x01\x00\x01\x00")
            )]),
            Err(Problem::NotPicture { index: 0 })
        );
        // Only a PNG's signature: no size to read.
        assert_eq!(
            check(&[image("image/png", "iVBORw0KGgo=")]),
            Err(Problem::Unreadable { index: 0 })
        );
        assert_eq!(
            check(&[
                image("image/png", &test_png(4, 4, 0)),
                image("image/png", "not base64!")
            ]),
            Err(Problem::Unreadable { index: 1 })
        );
        assert_eq!(
            check(&[image(
                "image/jpeg",
                &encode_base64(&[0xFF, 0xD8, 0xFF, 0xD9])
            )]),
            Err(Problem::Unreadable { index: 0 })
        );
        // The words the panel reads them by.
        assert_eq!(
            Problem::NotPicture { index: 0 }.to_json(),
            json!({"problem": "not_picture", "index": 0})
        );
        assert_eq!(
            Problem::Unreadable { index: 1 }.to_json(),
            json!({"problem": "unreadable", "index": 1})
        );
    }

    #[test]
    fn limits_are_named_with_their_values() {
        let large = test_png(100, 100, MAX_PICTURE_BYTES + 1);
        let problem = check(&[image("image/png", &large)]).unwrap_err();
        assert_eq!(
            problem,
            Problem::TooLarge {
                index: 0,
                bytes: MAX_PICTURE_BYTES + 1
            }
        );
        assert_eq!(problem.to_json()["limit"], MAX_PICTURE_BYTES);
        assert!(problem.message().contains("4 MB"));
        // Exactly at the limit is taken.
        assert!(check(&[image("image/png", &test_png(100, 100, MAX_PICTURE_BYTES))]).is_ok());

        let wide = check(&[image("image/jpeg", &test_jpeg(8001, 10))]).unwrap_err();
        assert_eq!(
            wide,
            Problem::TooWide {
                index: 0,
                width: 8001,
                height: 10
            }
        );
        assert!(check(&[image("image/jpeg", &test_jpeg(8000, 8000))]).is_ok());

        let small = image("image/png", &test_png(10, 10, 0));
        let pictures = |count: usize| (0..count).map(|_| small.clone()).collect::<Vec<_>>();
        assert_eq!(
            check(&pictures(MAX_PICTURES + 1)),
            Err(Problem::TooMany {
                count: MAX_PICTURES + 1
            })
        );
        assert_eq!(
            Problem::TooMany { count: 11 }.to_json(),
            json!({"problem": "too_many", "count": 11, "limit": 10})
        );
        assert!(check(&pictures(MAX_PICTURES)).is_ok());

        let big = image("image/png", &test_png(10, 10, MAX_PICTURE_BYTES));
        let five: Vec<Value> = (0..5).map(|_| big.clone()).collect();
        let total = check(&five).unwrap_err();
        assert_eq!(
            total,
            Problem::TotalTooLarge {
                bytes: 5 * MAX_PICTURE_BYTES
            }
        );
        assert_eq!(total.to_json()["limit"], MAX_MESSAGE_PICTURE_BYTES);
        assert!(total.message().contains("16 MB"));
    }

    #[test]
    fn the_op_answers_the_pictures_or_the_problem() {
        let answer = check_request(&json!({"images": [
            {"data": test_jpeg(200, 100)},
            {"data": test_png(3, 2, 64)},
        ]}));
        assert_eq!(answer["ok"], true);
        assert_eq!(answer["pictures"][0]["media_type"], "image/jpeg");
        assert_eq!(answer["pictures"][0]["width"], 200);
        assert_eq!(answer["pictures"][1]["height"], 2);
        assert_eq!(answer["limits"]["pictures"], MAX_PICTURES);
        // The references' limits beside them (mitcad#3550).
        assert_eq!(answer["limits"]["reference_bytes"], 32 << 20);
        assert_eq!(answer["limits"]["reference_side"], 4096);
        let refused = check_request(&json!({"images": [{"data": test_png(9000, 2, 0)}]}));
        assert_eq!(refused["ok"], false);
        assert_eq!(refused["problem"], "too_wide");
        assert_eq!(refused["limit"], MAX_PICTURE_SIDE);
        assert_eq!(check_request(&json!({}))["ok"], true);
    }
}

// SPDX-License-Identifier: MIT
//! The fonts a board file carries with it (mitcad#3192): the board
//! program writes the files it embeds (`embedded_files`, the board's and
//! each footprint's) as
//!
//! ```text
//! (embedded_files
//!     (file
//!         (name "Font-Regular.ttf")
//!         (type font)
//!         (data |KLUv/…
//!               …|)
//!         (checksum "…")))
//! ```
//!
//! the file's bytes compressed with Zstandard and written in Base64, in
//! lines between two bars. A font's bytes are read back here; whether they
//! are a font that can be drawn is the caller's to find (the model reads
//! them with its font reader). The checksum is not checked: data that
//! does not decode, or is no font, is a copy that cannot be read.

use crate::sexpr::Node;

/// The most a font embedded in a board may hold once decompressed (bytes):
/// larger data is taken for a damaged copy.
pub const MAX_EMBEDDED_FONT: usize = 64 << 20;

/// A font file embedded in the board file.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedFont {
    /// Its file name as the board program wrote it (`Font-Regular.ttf`).
    pub name: String,
    /// Its bytes; None when its data cannot be decoded (not Base64, not
    /// Zstandard, empty or larger than [`MAX_EMBEDDED_FONT`]).
    pub data: Option<Vec<u8>>,
}

/// Whether an embedded file is a font: its type `font`, or a font file's
/// name when the file gives no type.
fn is_font(file: &Node) -> bool {
    match file.text("type") {
        Some(kind) => kind == "font",
        None => file.text("name").is_some_and(|n| {
            let n = n.to_ascii_lowercase();
            [".ttf", ".otf", ".ttc", ".woff", ".woff2"]
                .iter()
                .any(|e| n.ends_with(e))
        }),
    }
}

/// The fonts of an `embedded_files` list.
pub(crate) fn embedded_fonts(node: &Node) -> Vec<EmbeddedFont> {
    node.children("file")
        .filter(|f| is_font(f))
        .map(|f| {
            let data = f.child("data").and_then(|d| {
                // The Base64 lines are words of their own, the first one
                // after its opening bar, the last one before its closing
                // one.
                let mut text = String::new();
                for item in &d.items()[1..] {
                    text.push_str(item.as_str()?);
                }
                decode(&text)
            });
            EmbeddedFont {
                name: f.text("name").unwrap_or_default().to_owned(),
                data,
            }
        })
        .collect()
}

/// An embedded file's bytes from its data as written: Base64 of its
/// Zstandard compressed bytes.
pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    unzstd(&base64(text)?)
}

/// Base64 (the standard alphabet, padded or not) decoded; the bars and
/// white space between its lines are passed over.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    let mut padded = false;
    for b in text.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                padded = true;
                continue;
            }
            b'|' => continue,
            _ if b.is_ascii_whitespace() => continue,
            _ => return None,
        };
        if padded {
            // Data after the padding.
            return None;
        }
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// One Zstandard frame decompressed, at most [`MAX_EMBEDDED_FONT`] bytes.
fn unzstd(raw: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    if !raw.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        return None;
    }
    let limit = MAX_EMBEDDED_FONT as u64;
    let mut source = raw;
    let decoder =
        ruzstd::decoding::StreamingDecoder::new_with_max_window_size(&mut source, limit).ok()?;
    let mut out = Vec::new();
    decoder.take(limit + 1).read_to_end(&mut out).ok()?;
    (!out.is_empty() && out.len() <= MAX_EMBEDDED_FONT).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_read_across_its_lines_and_bars() {
        assert_eq!(base64("|TWl0\nQ2Fk|").unwrap(), b"MitCad");
        assert_eq!(base64("TWk=").unwrap(), b"Mi");
        assert_eq!(base64("TQ==").unwrap(), b"M");
        assert!(base64("TQ==TQ").is_none());
        assert!(base64("T*Q").is_none());
    }

    #[test]
    fn data_that_is_not_zstandard_is_no_font() {
        // "MitCad" in Base64: no Zstandard frame.
        assert!(decode("|TWl0Q2Fk|").is_none());
        // A frame's magic number alone: no frame.
        assert!(decode("KLUv/Q==").is_none());
    }
}

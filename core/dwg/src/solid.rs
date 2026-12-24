// SPDX-License-Identifier: MIT
//! The B-rep record of solids, bodies, regions and surfaces (the
//! specification's 20.4.41 and 24.2.2.3): an ASM file of the same family
//! as the `.f3d` and `.ipt` body records, in its binary form (in the
//! entity, or from R2013 on in the data storage) or its text form (up to
//! R2010, in blocks whose printable characters are mirrored: c becomes
//! 0x9F - c). Both are parsed by the `.f3d` reader's ASM code
//! (`mitcad_asm::asm`), the text form through its text tokeniser.

#[cfg(feature = "solids")]
use mitcad_asm::asm::AsmFile;

use crate::objects::BrepData;

/// The older naming's binary magic, as `mitcad_asm::asm::file` has it: here
/// too, so that the data storage reads without the feature `solids`.
const OLDER_MAGIC: &[u8] = &[
    0x41, 0x43, 0x49, 0x53, b' ', b'B', b'i', b'n', b'a', b'r', b'y', b'F', b'i', b'l', b'e',
];

/// The binary form's magic, in the ASM and the older naming.
pub fn is_binary(data: &[u8]) -> bool {
    data.starts_with(b"ASM BinaryFile") || data.starts_with(OLDER_MAGIC)
}

/// The text form as stored in the entity, unmasked.
pub fn unmask(data: &[u8]) -> Vec<u8> {
    data.iter()
        .map(|&b| match b {
            0x21..=0x7e => 0x9f - b,
            0x7f => b' ',
            b'\t' => b' ',
            _ => b,
        })
        .collect()
}

/// Masks text as the entity stores it (the test files).
pub fn mask(text: &[u8]) -> Vec<u8> {
    text.iter()
        .map(|&b| match b {
            0x21..=0x7e => 0x9f - b,
            b' ' => 0x7f,
            _ => b,
        })
        .collect()
}

/// Where an entity's B-rep record came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Text,
    Binary,
    /// The binary form from the data storage.
    Stored,
}

impl Form {
    pub fn name(self) -> &'static str {
        match self {
            Form::Text => "text",
            Form::Binary => "binary",
            Form::Stored => "binary (data storage)",
        }
    }
}

/// The entity's record as bytes to parse, or None when it has none.
pub fn record(data: &BrepData, stored: Option<&Vec<u8>>) -> Option<(Form, Vec<u8>)> {
    if let Some(s) = stored {
        return Some((Form::Stored, s.clone()));
    }
    match data {
        BrepData::Empty | BrepData::Unreadable(_) => None,
        BrepData::Binary(b) => Some((Form::Binary, b.clone())),
        BrepData::Text(t) => Some((Form::Text, unmask(t))),
    }
}

/// Parses a record of either form (the feature `solids`).
#[cfg(feature = "solids")]
pub fn parse(form: Form, bytes: &[u8]) -> Result<AsmFile, String> {
    match form {
        Form::Text => mitcad_asm::asm::text::parse(bytes).map_err(|e| e.to_string()),
        _ => AsmFile::parse(bytes).map_err(|e| e.to_string()),
    }
}

/// A byte of the text form as DXF's groups hold it (mitcad#4877): a
/// printable character c mirrored to 0x9F - c as in the entity, the space
/// kept (the entity stores it as 0x7F). Its own inverse.
pub fn dxf_mask_byte(b: u8) -> u8 {
    match b {
        0x21..=0x7e => 0x9f - b,
        _ => b,
    }
}

/// The text form (unmasked) as DXF's groups of a region or a solid: each
/// line in a group 1, a line of more than 255 characters continued in
/// groups 3, each piece ended and begun away from a space (a DXF reader
/// drops a value's trailing spaces); the characters masked
/// ([`dxf_mask_byte`]) and a `^` among them (a masked `A`) written as
/// DXF's `^ `. Empty lines are left out.
pub fn dxf_lines(text: &[u8]) -> Vec<(i32, String)> {
    let mut out = Vec::new();
    for bytes in text.split(|&b| b == b'\n') {
        let mut line: Vec<char> = Vec::with_capacity(bytes.len());
        for &b in bytes.iter().filter(|&&b| b != b'\r') {
            let c = char::from(dxf_mask_byte(b));
            line.push(c);
            if c == '^' {
                line.push(' ');
            }
        }
        let mut rest = &line[..];
        let mut code = 1;
        while !rest.is_empty() {
            let mut n = rest.len().min(255);
            while n > 1 && n < rest.len() && (rest[n - 1] == ' ' || rest[n] == ' ') {
                n -= 1;
            }
            out.push((code, rest[..n].iter().collect()));
            rest = &rest[n..];
            code = 3;
        }
    }
    out
}

/// The text form (unmasked) from DXF's groups (the inverse of
/// [`dxf_lines`]): each group 1 a line, the groups 3 after it its
/// continuation, DXF's `^ ` a `^`; other groups are passed over. A space
/// left after a `^` would lengthen a name whose length the text gives
/// before it (`3 ASM`), and a modeller stops on that. None without a
/// group 1.
pub fn from_dxf_lines<'a>(groups: impl IntoIterator<Item = (i32, &'a str)>) -> Option<Vec<u8>> {
    let mut text = Vec::new();
    let mut lines = 0usize;
    for (code, value) in groups {
        match code {
            1 => {
                if lines > 0 {
                    text.push(b'\n');
                }
                lines += 1;
            }
            3 if lines > 0 => {}
            _ => continue,
        }
        for c in value.replace("^ ", "^").chars() {
            let b = u8::try_from(u32::from(c)).unwrap_or(b'?');
            text.push(dxf_mask_byte(b));
        }
    }
    if lines == 0 {
        return None;
    }
    text.push(b'\n');
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dxf_lines_come_back() {
        let mut long = String::from("sphere-surface $-1 0 0 0");
        while long.len() < 600 {
            long.push_str(" 1.25 x");
        }
        let text = format!("700 0 1 0\n@7 unknown 15 ASM 7.0 #\n{long} #\nEnd-of-ASM-data\n");
        let groups = dxf_lines(text.as_bytes());
        assert_eq!(groups[0].0, 1);
        assert!(groups.iter().any(|g| g.0 == 3));
        for (_, value) in &groups {
            assert!(value.chars().count() <= 255);
            assert!(
                !value.starts_with(' ') && !value.ends_with(' '),
                "{value:?}"
            );
            // Masked: no letter of the text is left as it was.
            assert!(!value.contains("ASM"));
        }
        let back = from_dxf_lines(groups.iter().map(|(c, v)| (*c, v.as_str()))).unwrap();
        assert_eq!(back, text.as_bytes());
        assert_eq!(from_dxf_lines([(70, "1")]), None);
    }

    /// A masked `A` is a `^`, which DXF writes as `^ `: the text's own
    /// spaces after it, and an `A` that ends a line (its space dropped by
    /// a DXF reader), come back as they were.
    #[test]
    fn a_masked_a_is_dxf_s_caret() {
        let text = b"3 ASM A B\n1 A\n";
        let groups = dxf_lines(text);
        assert!(groups[0].1.contains("^ "), "{groups:?}");
        assert_eq!(groups[0].1.matches('^').count(), 2);
        let back =
            |g: &[(i32, String)]| from_dxf_lines(g.iter().map(|(c, v)| (*c, v.as_str()))).unwrap();
        assert_eq!(back(&groups), text);
        let trimmed: Vec<(i32, String)> = groups
            .iter()
            .map(|(c, v)| (*c, v.trim_end().to_string()))
            .collect();
        assert_eq!(back(&trimmed), text);
    }

    #[cfg(feature = "solids")]
    #[test]
    fn the_older_magic_is_the_asm_readers() {
        assert_eq!(OLDER_MAGIC, mitcad_asm::asm::file::OLDER_MAGIC);
    }

    #[test]
    fn masking() {
        let text = b"700 0 1 0\n@7 unknown 15 ASM 7.0 #\tx";
        let masked = mask(text);
        assert_ne!(masked, text);
        let mut expected = text.to_vec();
        let tab = expected.len() - 2;
        expected[tab] = b' ';
        assert_eq!(unmask(&masked), expected);
        // The specification's rule: printable c is stored as 0x9F - c.
        assert_eq!(mask(b"A"), [0x9f - b'A']);
    }
}

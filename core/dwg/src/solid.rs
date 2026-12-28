// SPDX-License-Identifier: MIT
//! The B-rep record of solids, bodies, regions and surfaces (the
//! specification's 20.4.41 and 24.2.2.3): an ASM file of the same family
//! as the `.f3d` and `.ipt` body records, in its binary form (in the
//! entity, or from R2013 on in the data storage) or its text form (up to
//! R2010, in blocks whose printable characters are mirrored: c becomes
//! 0x9F - c, a space and a line's end stay). Both are parsed by the
//! `.f3d` reader's ASM code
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

/// Masks text as the entity stores it: its printable characters mirrored,
/// its spaces and line ends as they are. The specification's example of a
/// region has it so; a strict reader refused the files with regions that
/// had 0x7F there (mitcad#6601).
pub fn mask(text: &[u8]) -> Vec<u8> {
    text.iter().map(|&b| dxf_mask_byte(b)).collect()
}

/// The text form (unmasked, its lines ending in a line feed) as an entity
/// stores it: each line ends in a carriage return and a line feed, as in
/// the specification's example of a region (mitcad#6601), masked
/// ([`mask`]).
pub fn stored_text(text: &[u8]) -> Vec<u8> {
    let mut lines = Vec::with_capacity(text.len() + text.len() / 32);
    let mut last = 0;
    for &b in text {
        if b == b'\n' && last != b'\r' {
            lines.push(b'\r');
        }
        lines.push(b);
        last = b;
    }
    mask(&lines)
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
/// kept. Its own inverse.
pub fn dxf_mask_byte(b: u8) -> u8 {
    match b {
        0x21..=0x7e => 0x9f - b,
        _ => b,
    }
}

/// The longest value of a group 1 or 3, in characters.
const DXF_LINE: usize = 255;

/// The first version of the text form whose strings are marked with an `@`
/// before their length, but for the header's.
const MARKED_STRINGS: usize = 700;

/// Which bytes of the text form (unmasked) are spaces between two fields,
/// where a line may end instead: not the space after a string's length nor
/// one inside the string. Before [`MARKED_STRINGS`], and in the header, a
/// string's length is a bare number: there each whole number that a field
/// ends that many characters after counts as one.
fn between_fields(text: &[u8]) -> Vec<bool> {
    let mut out = vec![false; text.len()];
    let word_at = |at: usize| {
        let rest = &text[at..];
        let n = rest.iter().position(u8::is_ascii_whitespace);
        &rest[..n.unwrap_or(rest.len())]
    };
    let number = |word: &[u8]| -> Option<usize> { std::str::from_utf8(word).ok()?.parse().ok() };
    let first = text.iter().position(|b| !b.is_ascii_whitespace());
    let marked = first
        .and_then(|at| number(word_at(at)))
        .is_some_and(|version| version >= MARKED_STRINGS);
    // The header's strings are on its second line; its first has none.
    let line_end = |from: usize| {
        let n = text[from..].iter().position(|&b| b == b'\n');
        n.map_or(text.len(), |n| from + n + 1)
    };
    let counts = line_end(0);
    let header = line_end(counts);
    let mut at = 0;
    // Where the strings begun so far end.
    let mut held = 0;
    while at < text.len() {
        if text[at].is_ascii_whitespace() {
            out[at] = at >= held;
            at += 1;
            continue;
        }
        let word = word_at(at);
        let bare = at >= counts && (!marked || at < header);
        let end = at + word.len();
        at = end;
        let (mark, length) = match word.strip_prefix(b"@") {
            Some(length) => (true, number(length)),
            None => (false, number(word).filter(|n| bare && *n > 0)),
        };
        let Some(last) = length.and_then(|n| n.checked_add(end + 1)) else {
            continue;
        };
        let ends = match text.get(last) {
            Some(b) => b.is_ascii_whitespace() || *b == b'#',
            None => last == text.len(),
        };
        if mark {
            at = last.min(text.len());
        } else if ends {
            held = held.max(last);
        }
    }
    out
}

/// The text form (unmasked) as DXF's groups of a region or a solid: each
/// line in a group 1, one of more than 255 characters broken between two
/// fields into further groups 1 (mitcad#6446), as strict writers have a
/// record on many short lines (a space and a line's end are the same to a
/// reader). Only a string too long for a line goes on in groups 3, each
/// piece ended and begun away from a space (a DXF reader drops a value's
/// trailing spaces). The characters are masked ([`dxf_mask_byte`]) and a
/// `^` among them (a masked `A`) written as DXF's `^ `. Empty lines are
/// left out.
pub fn dxf_lines(text: &[u8]) -> Vec<(i32, String)> {
    let between = between_fields(text);
    let mut out = Vec::new();
    let mut start = 0;
    for bytes in text.split(|&b| b == b'\n') {
        let own = &between[start..start + bytes.len()];
        start += bytes.len() + 1;
        let mut line: Vec<char> = Vec::with_capacity(bytes.len());
        // Per character of the line, whether it may end there instead.
        let mut breaks: Vec<bool> = Vec::with_capacity(bytes.len());
        for (&b, &may) in bytes.iter().zip(own).filter(|(b, _)| **b != b'\r') {
            let c = char::from(dxf_mask_byte(b));
            line.push(c);
            breaks.push(may);
            if c == '^' {
                line.push(' ');
                breaks.push(false);
            }
        }
        let mut rest = &line[..];
        let mut code = 1;
        while !rest.is_empty() {
            let own = &breaks[line.len() - rest.len()..];
            if rest.len() > DXF_LINE
                && let Some(n) = (1..=DXF_LINE).rev().find(|&n| own[n])
            {
                out.push((code, rest[..n].iter().collect()));
                rest = &rest[n + 1..];
                code = 1;
                continue;
            }
            let mut n = rest.len().min(DXF_LINE);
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
/// [`dxf_lines`], but for the spaces where it broke a long line): each
/// group 1 a line, the groups 3 after it its continuation, DXF's `^ ` a `^`; other groups are passed over. A space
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
        // Broken between two fields: no group 3, no field cut (mitcad#6446).
        assert!(groups.iter().all(|g| g.0 == 1), "{groups:?}");
        assert!(groups.len() > 4, "{groups:?}");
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
        assert_eq!(fields(&back), fields(text.as_bytes()));
        assert_eq!(from_dxf_lines([(70, "1")]), None);
    }

    /// A text's words.
    fn fields(text: &[u8]) -> Vec<&[u8]> {
        text.split(|b| b.is_ascii_whitespace())
            .filter(|w| !w.is_empty())
            .collect()
    }

    /// The groups' text again; no value is longer than a group's.
    fn back_of(groups: &[(i32, String)]) -> String {
        for (_, value) in groups {
            assert!(value.chars().count() <= 255, "{value:?}");
        }
        String::from_utf8(from_dxf_lines(groups.iter().map(|(c, v)| (*c, v.as_str()))).unwrap())
            .unwrap()
    }

    /// A spline's record on one long line, as another writer's `.dwg` may
    /// have it, is broken between its numbers in every version of the text
    /// form (mitcad#6446); short lines stay as they are.
    #[test]
    fn a_long_record_is_broken_between_its_numbers() {
        for version in [400, 700] {
            let mut record = String::from("intcurve-curve $-1 forward { exactcur nubs 3 open 2");
            record.push_str(" 0 3 1 3");
            for i in 0..40 {
                record.push_str(&format!(" {}.123456789012345 -{i}.5 0", 100 + i));
            }
            record.push_str(" 0 null_surface null_surface nullbs nullbs I I 0 0 0 F 1 F 0 } I I #");
            let head = format!("{version} 2 1 0\n6 Writer 3 1.0 4 date\n1 1e-06 1e-10\n");
            let text = format!("{head}{record}\npoint $-1 1 2 0 #\n");
            let groups = dxf_lines(text.as_bytes());
            assert!(groups.iter().all(|g| g.0 == 1), "{version}: {groups:?}");
            let back = back_of(&groups);
            assert_eq!(fields(back.as_bytes()), fields(text.as_bytes()));
            assert!(back.starts_with(&head) && back.ends_with("\npoint $-1 1 2 0 #\n"));
        }
    }

    /// No line ends inside a string, marked or not: its spaces are its own.
    /// One too long for a line goes on in groups 3.
    #[test]
    fn a_long_line_is_not_broken_inside_a_string() {
        let words = "some words ".repeat(8) + "end";
        let filler = "1.25 ".repeat(45);
        for (version, mark) in [(400, ""), (700, "@")] {
            let string = format!("{mark}{} {words}", words.len());
            let text = format!(
                "{version} 1 1 0\n6 Writer 3 1.0 4 date\n1 1e-06 1e-10\n\
                 name-attrib $-1 {filler}{string} 2.5 #\n"
            );
            let groups = dxf_lines(text.as_bytes());
            assert!(groups.iter().all(|g| g.0 == 1), "{version}: {groups:?}");
            assert_eq!(groups.len(), 5, "{version}: {groups:?}");
            assert!(back_of(&groups).contains(&string), "{version}");

            let long = "some words ".repeat(40) + "end";
            let string = format!("{mark}{} {long}", long.len());
            let text = format!("{version} 1 1 0\nname-attrib $-1 {string} 2.5 #\n");
            let groups = dxf_lines(text.as_bytes());
            assert!(groups.iter().any(|g| g.0 == 3), "{version}: {groups:?}");
            assert!(back_of(&groups).contains(&string), "{version}");
        }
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

    /// The specification's example of a region begins so (mitcad#6601): a
    /// space is stored as a space, a line ends in a carriage return and a
    /// line feed; both come back.
    #[test]
    fn the_stored_text_keeps_its_spaces_and_ends_its_lines() {
        let text = b"106 11 1 0\nbody $1 $2 #\n";
        let stored = stored_text(text);
        assert_eq!(&stored[..12], b"\x6e\x6f\x69 \x6e\x6e \x6e \x6f\r\n");
        assert!(!stored.contains(&0x7f));
        assert!(stored.ends_with(b" \x7c\r\n"));
        // Lines that end so already stay.
        assert_eq!(stored_text(b"1\r\n2\r\n"), mask(b"1\r\n2\r\n"));
        assert_eq!(dxf_lines(&unmask(&stored)), dxf_lines(text));
    }
}

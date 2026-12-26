// SPDX-License-Identifier: MIT
//! The document's styles: the colours its bodies and faces name by key.
//!
//! The library is a stream of zlib blocks, each after its two sizes, that
//! holds one record after another: a header, the style's kind, its key and
//! name, and its colours and scalars. What follows them (textures, blocks
//! of the view) is not read: the next record is found by its header.

use std::collections::HashMap;

use mitcad_cfb::{CompoundFile, EntryKind};

use crate::bytes::{count_at, f32_at, u32_at, utf16_at};

/// A style: its diffuse colour (sRGB in [0, 1]) and how much shines
/// through (0 opaque).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub colour: [f64; 3],
    pub transparency: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Styles {
    by_key: HashMap<u32, Style>,
    /// The styles of the bodies that name none: the component's own and
    /// construction bodies.
    model: Option<u32>,
    construction: Option<u32>,
}

/// Most bytes one block of the library unpacks to, and all of them.
const MAX_BLOCK: usize = 0x1_0000;
const MAX_LIBRARY: usize = 64 << 20;

impl Styles {
    /// The document's styles; none where it keeps none that read.
    pub fn read(file: &CompoundFile) -> Styles {
        let mut styles = Styles::default();
        for (_, entry) in file.children("/Display/Styles") {
            let is_library = entry
                .name
                .strip_prefix("Library")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()));
            if entry.kind != EntryKind::Stream || !is_library {
                continue;
            }
            if let Some(library) = file.read(entry).ok().and_then(|b| unpack(&b)) {
                for (key, style) in records(&library) {
                    styles.by_key.entry(key).or_insert(style);
                }
            }
        }
        if let Ok(b) = file.read_path("/Display/Styles/DefaultStyles")
            && u32_at(&b, 0) == Some(1)
        {
            styles.model = u32_at(&b, 4);
            styles.construction = u32_at(&b, 8);
        }
        styles
    }

    pub fn style(&self, key: u32) -> Option<Style> {
        self.by_key.get(&key).copied()
    }

    /// The style of a body that names none.
    pub fn default_style(&self, construction: bool) -> Option<Style> {
        let key = if construction {
            self.construction
        } else {
            self.model
        };
        self.style(key?)
    }
}

/// The blocks of a packed stream together; None when one does not unpack
/// to its stated size.
fn unpack(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = 0;
    loop {
        let size = count_at(b, at)?;
        let packed = count_at(b, at + 4)?;
        if size == 0 || packed == 0 {
            return Some(out);
        }
        let end = (at + 8).checked_add(packed)?;
        let block = b.get(at + 8..end)?;
        if size > MAX_BLOCK || out.len() + size > MAX_LIBRARY {
            return None;
        }
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(block, size).ok()?;
        if raw.len() != size {
            return None;
        }
        out.extend(raw);
        at = end;
        if at == b.len() {
            return Some(out);
        }
    }
}

/// The styles of the library's records, in their order.
fn records(b: &[u8]) -> Vec<(u32, Style)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < b.len() {
        match record(b, at) {
            Some((key, style, end)) => {
                if let Some(style) = style {
                    out.push((key, style));
                }
                at = end;
            }
            None => at += 1,
        }
    }
    out
}

/// The record at an offset: its key, its style (None: a style of views) and
/// where its colours end. None when no record begins there.
fn record(b: &[u8], at: usize) -> Option<(u32, Option<Style>, usize)> {
    /// The kinds of the faces' and bodies' styles, and of the views'.
    const SURFACES: [u32; 3] = [5, 6, 10];
    const VIEW: u32 = 3;
    let head = b.get(at..at + 8)?;
    let is_head = head[..2] == [7, 0]
        && head[2] <= 9
        && (1..=2).contains(&head[3])
        && head[4..] == [5, 0, 0, 0];
    if !is_head {
        return None;
    }
    let kind = u32_at(b, at + 8)?;
    if kind != VIEW && !SURFACES.contains(&kind) {
        return None;
    }
    let key = u32_at(b, at + 12)?;
    let units = count_at(b, at + 16)?;
    if units > 1024 {
        return None;
    }
    utf16_at(b, at + 20, units)?;
    // Sixteen bytes, five colours of four numbers, four scalars.
    let colours = at + 20 + 2 * units + 16;
    let end = colours + 4 * 24;
    if kind == VIEW {
        return b.get(..end).map(|_| (key, None, end));
    }
    let mut values = [0.0f64; 24];
    for (i, v) in values.iter_mut().enumerate() {
        *v = f64::from(f32_at(b, colours + 4 * i)?);
        if !v.is_finite() {
            return None;
        }
    }
    let diffuse = [values[4], values[5], values[6]];
    let transparency = values[21];
    let in_range = |v: &f64| (0.0..=1.0).contains(v);
    if !diffuse.iter().all(in_range) || !in_range(&transparency) {
        return None;
    }
    let style = Style {
        colour: diffuse,
        transparency,
    };
    Some((key, Some(style), end))
}

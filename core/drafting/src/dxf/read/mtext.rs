// SPDX-License-Identifier: MIT
//! The DXF reader's multiline texts (mitcad#5222): `MTEXT` with its
//! defined height (46), line spacing style (73) and factor (44), its
//! background mask (90, 63, 421, 45) and its columns, which the versions
//! write in three ways: the groups 75 to 79 and 48 to 50 among its own,
//! an embedded object after `101 Embedded Object` (R2018), or extended
//! data of the application `ACAD` (R2007 to R2013). The embedded object's
//! groups reuse the text's own codes (10, 11, 40, 45, 46), so the text's
//! own groups are read only before it.
//!
//! R2007 to R2013 may also keep each further column as an `MTEXT` of its
//! own, listed by the first text's `ACAD_MTEXT_COLUMNS` block (`1070 47`,
//! the count of the columns, then a `1005` handle per further column):
//! those linked texts are read into the first one's text, `\N` between
//! the columns, and are no entities of their own (mitcad#5249).

use std::collections::{HashMap, HashSet};

use mitcad_dxf::{Pair, Record, unicode_escapes};

use super::{Reader, Skip, color_index, handle_of, positive};
use crate::entity::{self, Color, EntityKind};
use crate::handle::Handle;
use crate::raw::{Attached, RawGroup};
use crate::text::frame::{ColumnKind, Columns, MASK_OFFSET, Mask, SpacingStyle};

/// The extended data blocks of the application `ACAD` an MTEXT's columns
/// and defined height are in.
const XDATA_BLOCKS: [&str; 3] = [
    "ACAD_MTEXT_COLUMN_INFO",
    "ACAD_MTEXT_COLUMNS",
    "ACAD_MTEXT_DEFINED_HEIGHT",
];

fn f64_of(p: &Pair) -> Option<f64> {
    p.value.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn int_of(p: &Pair) -> Option<i64> {
    let t = p.value.trim();
    t.parse::<i64>().ok().or_else(|| {
        t.parse::<f64>()
            .ok()
            .filter(|v| v.fract() == 0.0)
            .map(|v| v as i64)
    })
}

/// Columns from groups that carry a code and its value pairwise or
/// directly: `kind`, `count`, `reversed`, `auto`, `width`, `gutter` and
/// `heights` as read; none without a known kind.
#[derive(Default)]
struct ColumnGroups {
    kind: Option<i64>,
    count: Option<i64>,
    reversed: bool,
    auto_height: bool,
    width: f64,
    gutter: f64,
    heights: Vec<f64>,
}

impl ColumnGroups {
    fn columns(self) -> Option<Columns> {
        let kind = ColumnKind::of_code(self.kind?)?;
        let count = self
            .count
            .and_then(|c| u16::try_from(c).ok())
            .filter(|c| *c >= 1)
            .unwrap_or(1);
        Some(Columns {
            kind,
            count,
            width: self.width.max(0.0),
            gutter: self.gutter.max(0.0),
            auto_height: self.auto_height,
            reversed: self.reversed,
            heights: self.heights.into_iter().map(|h| h.max(0.0)).collect(),
        })
    }
}

/// The columns among the text's own groups (75 to 79, 48, 49, 50 after
/// 75).
fn own_columns(main: &[Pair]) -> Option<Columns> {
    let at = main.iter().position(|p| p.code == 75)?;
    let mut groups = ColumnGroups::default();
    let mut heights_left = 0usize;
    for p in &main[at..] {
        match p.code {
            75 => groups.kind = int_of(p),
            76 => groups.count = int_of(p),
            78 => groups.reversed = int_of(p).unwrap_or(0) != 0,
            79 => groups.auto_height = int_of(p).unwrap_or(0) != 0,
            48 => groups.width = f64_of(p).unwrap_or(0.0),
            49 => groups.gutter = f64_of(p).unwrap_or(0.0),
            50 => {
                if heights_left == 0 && groups.heights.is_empty() {
                    // The first 50 is the count of heights after it.
                    heights_left = f64_of(p).map_or(0, |n| n.max(0.0) as usize);
                } else if heights_left > 0 {
                    groups.heights.push(f64_of(p).unwrap_or(0.0));
                    heights_left -= 1;
                }
            }
            _ => {}
        }
    }
    groups.columns()
}

/// The columns of the embedded object (R2018): 71 kind, 72 count, 44
/// width, 45 gutter, 73 auto height, 74 reversed, 46 the heights.
fn embedded_columns(embedded: &[Pair]) -> Option<Columns> {
    let mut groups = ColumnGroups::default();
    for p in embedded {
        match p.code {
            71 => groups.kind = int_of(p),
            72 => groups.count = int_of(p),
            73 => groups.auto_height = int_of(p).unwrap_or(0) != 0,
            74 => groups.reversed = int_of(p).unwrap_or(0) != 0,
            44 => groups.width = f64_of(p).unwrap_or(0.0),
            45 => groups.gutter = f64_of(p).unwrap_or(0.0),
            46 => groups.heights.push(f64_of(p).unwrap_or(0.0)),
            _ => {}
        }
    }
    groups.columns()
}

/// The groups of one block of the `ACAD` extended data (between its
/// `1000 <name>_BEGIN` and `1000 <name>_END`).
fn xdata_block<'a>(xdata: &'a [Pair], name: &str) -> Option<&'a [Pair]> {
    let begin = format!("{name}_BEGIN");
    let end = format!("{name}_END");
    let start = xdata
        .iter()
        .position(|p| p.code == 1000 && p.value.trim() == begin)?
        + 1;
    let len = xdata[start..]
        .iter()
        .position(|p| p.code == 1000 && p.value.trim() == end)
        .unwrap_or(xdata.len() - start);
    Some(&xdata[start..start + len])
}

/// A block's values by the code each `1070` before them names.
fn xdata_values(block: &[Pair]) -> Vec<(i64, &Pair)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < block.len() {
        if block[i].code == 1070
            && let Some(code) = int_of(&block[i])
        {
            out.push((code, &block[i + 1]));
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}

/// The `ACAD` application's extended data of a record: its groups after
/// `1001 ACAD` up to the next application.
fn acad_xdata(pairs: &[Pair]) -> &[Pair] {
    let Some(start) = pairs
        .iter()
        .position(|p| p.code == 1001 && p.value.trim().eq_ignore_ascii_case("ACAD"))
    else {
        return &[];
    };
    let rest = &pairs[start + 1..];
    let len = rest
        .iter()
        .position(|p| p.code == 1001)
        .unwrap_or(rest.len());
    &rest[..len]
}

/// The columns and the defined height in the `ACAD` extended data
/// (R2007 to R2013).
fn xdata_columns(xdata: &[Pair]) -> (Option<Columns>, Option<f64>) {
    let columns = xdata_block(xdata, "ACAD_MTEXT_COLUMN_INFO").and_then(|block| {
        let mut groups = ColumnGroups::default();
        let mut heights_left = 0usize;
        for (code, value) in xdata_values(block) {
            match code {
                75 => groups.kind = int_of(value),
                76 => groups.count = int_of(value),
                78 => groups.reversed = int_of(value).unwrap_or(0) != 0,
                79 => groups.auto_height = int_of(value).unwrap_or(0) != 0,
                48 => groups.width = f64_of(value).unwrap_or(0.0),
                49 => groups.gutter = f64_of(value).unwrap_or(0.0),
                50 => heights_left = int_of(value).map_or(0, |n| n.max(0) as usize),
                _ => {}
            }
        }
        if heights_left > 0 {
            // The heights follow the count, each a 1040.
            let at = block
                .iter()
                .position(|p| p.code == 1070 && int_of(p) == Some(50))
                .map_or(block.len(), |i| i + 2);
            groups.heights = block[at.min(block.len())..]
                .iter()
                .filter(|p| p.code == 1040)
                .take(heights_left)
                .filter_map(f64_of)
                .collect();
        }
        groups.columns()
    });
    let defined = xdata_block(xdata, "ACAD_MTEXT_DEFINED_HEIGHT").and_then(|block| {
        xdata_values(block)
            .into_iter()
            .find(|(code, _)| *code == 46)
            .and_then(|(_, v)| f64_of(v))
    });
    (columns, defined)
}

/// The handles of an MTEXT's linked column texts: the `1005` groups of
/// its `ACAD_MTEXT_COLUMNS` block, in their order (the block's `1070 47`
/// count is that of all the columns, the first text's among them).
fn linked_handles(record: &Record<'_>) -> Vec<Handle> {
    xdata_block(acad_xdata(record.pairs), "ACAD_MTEXT_COLUMNS").map_or_else(Vec::new, |block| {
        block
            .iter()
            .filter(|p| p.code == 1005)
            .filter_map(|p| Handle::parse_hex(&p.value))
            .filter(|h| !h.is_none())
            .collect()
    })
}

/// The text of a linked column's MTEXT: its 3 groups, then its 1, among
/// its own groups (before an embedded object or extended data).
fn own_text(record: &Record<'_>) -> String {
    let end = record
        .pairs
        .iter()
        .position(|p| p.code == 101 || p.code == 1001)
        .unwrap_or(record.pairs.len());
    let own = &record.pairs[..end];
    let mut text: String = own
        .iter()
        .filter(|p| p.code == 3)
        .map(|p| p.value.as_str())
        .collect();
    if let Some(last) = own.iter().find(|p| p.code == 1) {
        text.push_str(&last.value);
    }
    text
}

/// The linked column texts of a run of entity records (R2007 to R2013):
/// by the index of each MTEXT that lists some, the indexes of the MTEXTs
/// of its further columns in its list's order. A handle of no MTEXT of
/// the run, the text's own, or one another text already took is passed
/// over (that text is read as one of its own).
pub(super) fn linked_columns(records: &[Record<'_>]) -> HashMap<usize, Vec<usize>> {
    let mut out = HashMap::new();
    let listing: Vec<(usize, Vec<Handle>)> = records
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == "MTEXT")
        .map(|(i, r)| (i, linked_handles(r)))
        .filter(|(_, handles)| !handles.is_empty())
        .collect();
    if listing.is_empty() {
        return out;
    }
    let by_handle: HashMap<Handle, usize> = records
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == "MTEXT")
        .filter_map(|(i, r)| handle_of(r, 5).map(|h| (h, i)))
        .collect();
    let leads: HashSet<usize> = listing.iter().map(|(i, _)| *i).collect();
    let mut taken: HashSet<usize> = HashSet::new();
    for (i, handles) in listing {
        if taken.contains(&i) {
            continue;
        }
        let mut columns = Vec::new();
        for h in handles {
            if let Some(&k) = by_handle.get(&h)
                && k != i
                && !leads.contains(&k)
                && taken.insert(k)
            {
                columns.push(k);
            }
        }
        if !columns.is_empty() {
            out.insert(i, columns);
        }
    }
    out
}

/// The texts of the linked columns `columns` lists, each in its record's
/// own form (before its escapes are read).
pub(super) fn linked_texts(records: &[Record<'_>], columns: &[usize]) -> Vec<String> {
    columns.iter().map(|&k| own_text(&records[k])).collect()
}

/// The mask: 90 flags (1 on with its color, 2 the background's, 16 a
/// frame), 63 and 421 its color, 45 its border offset factor.
fn mask_of(main: &Record<'_>) -> Result<Option<Mask>, Skip> {
    let flags = main.int_or(90, 0)?;
    if flags & 3 == 0 {
        return Ok(None);
    }
    let color = if flags & 2 != 0 {
        None
    } else {
        let rgb = main
            .int_or(421, -1)?
            .try_into()
            .ok()
            .filter(|v: &u32| *v <= 0x00FF_FFFF)
            .map(|v| {
                Color::Rgb([
                    ((v >> 16) & 0xFF) as u8,
                    ((v >> 8) & 0xFF) as u8,
                    (v & 0xFF) as u8,
                ])
            });
        Some(rgb.unwrap_or_else(|| color_index(main.int_or(63, 7).unwrap_or(7))))
    };
    let offset = main.f64_or(45, MASK_OFFSET)?;
    Ok(Some(Mask {
        color,
        offset: if offset.is_finite() && offset > 0.0 {
            offset
        } else {
            MASK_OFFSET
        },
        frame: flags & 16 != 0,
    }))
}

impl Reader {
    pub(super) fn mtext(&mut self, record: &Record<'_>) -> Result<EntityKind, Skip> {
        // The text's own groups: before the embedded object and the
        // extended data.
        let end = record
            .pairs
            .iter()
            .position(|p| p.code == 101 || p.code == 1001)
            .unwrap_or(record.pairs.len());
        let main = Record {
            kind: record.kind.clone(),
            pairs: &record.pairs[..end],
            line: record.line,
        };
        let embedded = match record.pairs[end..].first() {
            Some(p) if p.code == 101 => {
                let rest = &record.pairs[end + 1..];
                let len = rest
                    .iter()
                    .position(|p| p.code == 1001)
                    .unwrap_or(rest.len());
                &rest[..len]
            }
            _ => &[][..],
        };
        let height = positive(self.length(&main, 40, 0.0)?, "height")?;
        // The text in pieces of 3 groups, the last piece in 1.
        let mut text = String::new();
        for pair in main.pairs.iter().filter(|p| p.code == 3) {
            text.push_str(&pair.value);
        }
        text.push_str(main.string(1).unwrap_or_default());
        // The rotation: its direction (11), else 50 before the columns'
        // groups (where 50 is their heights).
        let before_columns = main
            .pairs
            .iter()
            .position(|p| p.code == 75)
            .unwrap_or(main.pairs.len());
        let rotation = if main.first(11).is_some() {
            let d = main.point(11)?;
            d[1].atan2(d[0])
        } else {
            main.pairs[..before_columns]
                .iter()
                .find(|p| p.code == 50)
                .map_or(Ok(0.0), Pair::f64)?
                .to_radians()
        };
        let (xdata_cols, xdata_defined) = xdata_columns(acad_xdata(record.pairs));
        let embedded_cols = embedded_columns(embedded);
        let columns = embedded_cols
            .or_else(|| own_columns(main.pairs))
            .or(xdata_cols);
        let defined_height = if main.first(46).is_some() {
            self.length(&main, 46, 0.0)?
        } else if !embedded.is_empty() {
            embedded
                .iter()
                .find(|p| p.code == 41)
                .and_then(f64_of)
                .unwrap_or(0.0)
        } else {
            xdata_defined.unwrap_or(0.0)
        };
        let spacing_style = SpacingStyle::of_code(main.int_or(73, 1)?);
        let mut m = entity::MText {
            at: self.wcs(&main, 10)?,
            height,
            width: self.length(&main, 41, 0.0)?.max(0.0),
            attachment: u8::try_from(main.int_or(71, 1)?)
                .ok()
                .filter(|a| (1..=9).contains(a))
                .unwrap_or(1),
            rotation,
            style: self.style(main.string(7)),
            text: unicode_escapes(&text),
            line_spacing: main.f64_or(44, 1.0)?,
            spacing_style,
            defined_height: if defined_height.is_finite() {
                defined_height.max(0.0)
            } else {
                0.0
            },
            mask: mask_of(&main)?.map(Box::new),
            columns: columns.map(Box::new),
        };
        // Its further columns kept as linked texts (R2007 to R2013),
        // taken once the text has read: a column break before each.
        for column in std::mem::take(&mut self.column_texts) {
            m.text.push_str("\\N");
            m.text.push_str(&unicode_escapes(&column));
        }
        Ok(EntityKind::MText(m))
    }
}

/// Takes the `ACAD` extended data an MTEXT's columns and defined height
/// were read from out of what it carries for other applications (they are
/// written from the text's own fields); the application's other data
/// stays.
pub(super) fn strip_xdata(kind: &EntityKind, attached: &mut Attached) {
    if !matches!(kind, EntityKind::MText(_)) {
        return;
    }
    for x in attached
        .xdata
        .iter_mut()
        .filter(|x| x.app.eq_ignore_ascii_case("ACAD"))
    {
        let mut kept: Vec<RawGroup> = Vec::with_capacity(x.groups.len());
        let mut inside: Option<String> = None;
        for g in x.groups.drain(..) {
            let value = g.1.trim().to_string();
            match &inside {
                Some(end) => {
                    if g.0 == 1000 && value == *end {
                        inside = None;
                    }
                }
                None => {
                    let begins = value
                        .strip_suffix("_BEGIN")
                        .filter(|name| g.0 == 1000 && XDATA_BLOCKS.contains(name));
                    match begins {
                        Some(name) => inside = Some(format!("{name}_END")),
                        None => kept.push(g),
                    }
                }
            }
        }
        x.groups = kept;
    }
    attached
        .xdata
        .retain(|x| !(x.app.eq_ignore_ascii_case("ACAD") && x.groups.is_empty()));
}

// SPDX-License-Identifier: MIT
//! Fields (`FIELD`) and the drawing's list of them (`FIELDLIST`), class
//! objects, as DXF's groups, and the text a field shows (mitcad#5155).
//!
//! The layouts were read byte by byte from the real drawings of
//! `mitcad_testfiles` (`dwg/samples/a/blocks_and_tables_-_imperial.dwg`
//! and `-_metric.dwg`, `architectural_-_annotation_scaling_and_multileaders.dwg`,
//! all R2007, and `dwg/eurotruss/BLK-31.dwg`, R2013): every one of their
//! 373 fields and four field lists reads to its data's end with no string
//! or handle left. A field, after its common data:
//!
//! - its evaluator (TV), its code (TV), its child fields (BL, then a
//!   handle each in the handle stream), the objects its code uses (BL,
//!   then a handle each);
//! - its evaluation option, filing option, state and evaluation status
//!   flags, its evaluation error code (BL each) and error message (TV);
//! - its value (a typed value, [`value`]), its value's text (TV) and that
//!   text's length (BL);
//! - its data sets (BL), each a key (TV) and a typed value.
//!
//! A typed value: its flags and data type (BL each), its data unless the
//! flags' first bit says none is stored (a long or unknown: BL; a double:
//! BD; a string: its byte count (BL) and its bytes, UTF-16 ending in a
//! zero; a date or buffer: the same count and bytes; an object: a handle
//! in the handle stream), its unit type (BL), format (TV) and the text it
//! shows (TV). A result buffer (256), whose layout the specification does
//! not give, is read as a buffer: its byte count and its bytes, kept as
//! they are (mitcad#4877). A field list: its count (BL), a bit (clear in every
//! sample) and a handle per field.
//!
//! R2004, the first version with fields, lays them out as the
//! specification gives them (no sample drawing of R2004 has one;
//! mitcad#4877): after the objects its format (TV, DXF 4), and each typed
//! value only its data type (BL) and its data, a string's as a TV, with
//! no flags, unit, format or text shown ([`value_r2004`]). A field's own
//! text holds no value of its children: the text a field shows is its
//! value's text, or for a text field (evaluator `_text`) its code with
//! each `%<\_FldIdx N>%` replaced by its child N's text ([`shown`]), as
//! the drawings' texts store it. MitCad does not evaluate a field again.

use std::collections::{BTreeMap, HashMap};

use crate::{DwgError, Version};

use super::entities::count;
use super::frame::{Obj, binary};
use super::{G, Item, V};

/// A typed value's data as stored.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Data {
    /// None stored (the flags' first bit).
    None,
    /// A long, or the data of an unknown type (0).
    Long(i32),
    Double(f64),
    /// A string's (4) or a general value's (512) text.
    Text(String),
    /// A date's (8), a buffer's (128) or a result buffer's (256) bytes.
    Bytes(Vec<u8>),
    Point2([f64; 2]),
    Point3([f64; 3]),
    /// An object (64).
    Object(u64),
}

/// A typed value (R2007 on).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Value {
    pub flags: i32,
    pub data_type: i32,
    pub data: Data,
    pub unit: i32,
    pub format: String,
    /// The text shown.
    pub shown: String,
}

impl Value {
    /// The text shown, or the data's text where none is shown.
    pub fn text(&self) -> String {
        if !self.shown.is_empty() {
            return self.shown.clone();
        }
        match &self.data {
            Data::Text(t) => t.clone(),
            _ => String::new(),
        }
    }

    /// The value as DXF's groups: its flags (93), type (90), data (91
    /// long, 140 double, 1 string, 92 and 310 bytes, 10 and 20 (30) a
    /// point, 330 an object), unit type (94), format (300) and text
    /// shown (302), ended by 304 `ACVALUE_END`.
    fn groups(&self, g: &mut G) {
        g.i(93, i64::from(self.flags));
        g.i(90, i64::from(self.data_type));
        match &self.data {
            Data::None => {}
            Data::Long(n) => g.i(91, i64::from(*n)),
            Data::Double(x) => g.r(140, *x),
            Data::Text(t) => g.s(1, t.clone()),
            Data::Bytes(b) => {
                g.i(92, b.len() as i64);
                binary(g, 310, b);
            }
            Data::Point2(p) => g.p2(10, *p),
            Data::Point3(p) => g.p3(10, *p),
            Data::Object(h) => g.h(330, *h),
        }
        g.i(94, i64::from(self.unit));
        g.s(300, self.format.clone());
        g.s(302, self.shown.clone());
        g.s(304, "ACVALUE_END");
    }
}

/// A byte count (BL) and the bytes.
fn counted_bytes(o: &mut Obj) -> Result<Vec<u8>, DwgError> {
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    o.data.bytes(n)
}

/// UTF-16 bytes as text, up to the first zero.
fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .take_while(|u| *u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// Reads a typed value (R2007 on). An object's handle is taken from the
/// handle stream where it stands (`objects`, a field's values); else a
/// value of an object is refused, as a value of a type not known.
pub(super) fn value(o: &mut Obj, objects: bool) -> Result<Value, DwgError> {
    let flags = o.data.bl()?;
    let data_type = o.data.bl()?;
    let data = if flags & 1 != 0 {
        Data::None
    } else {
        match data_type {
            0 | 1 => Data::Long(o.data.bl()?),
            2 => Data::Double(o.data.bd()?),
            4 | 512 => Data::Text(utf16(&counted_bytes(o)?)),
            8 | 128 | 256 => Data::Bytes(counted_bytes(o)?),
            16 => {
                o.data.bl()?;
                Data::Point2(o.data.rd2()?)
            }
            32 => {
                o.data.bl()?;
                Data::Point3(o.data.rd3()?)
            }
            64 if objects => Data::Object(o.h()?),
            _ => {
                return Err(DwgError::Unsupported(format!(
                    "a typed value of the type {data_type}"
                )));
            }
        }
    };
    let unit = o.data.bl()?;
    let format = o.text()?;
    let shown = o.text()?;
    Ok(Value {
        flags,
        data_type,
        data,
        unit,
        format,
        shown,
    })
}

/// Reads a typed value of R2004: its data type (BL) and its data, a
/// string's or a general value's as a TV; no flags, unit, format or text
/// shown (read as none).
pub(super) fn value_r2004(o: &mut Obj, objects: bool) -> Result<Value, DwgError> {
    let data_type = o.data.bl()?;
    let data = match data_type {
        0 | 1 => Data::Long(o.data.bl()?),
        2 => Data::Double(o.data.bd()?),
        4 | 512 => Data::Text(o.text()?),
        8 | 128 | 256 => Data::Bytes(counted_bytes(o)?),
        16 => {
            o.data.bl()?;
            Data::Point2(o.data.rd2()?)
        }
        32 => {
            o.data.bl()?;
            Data::Point3(o.data.rd3()?)
        }
        64 if objects => Data::Object(o.h()?),
        _ => {
            return Err(DwgError::Unsupported(format!(
                "a typed value of the type {data_type}"
            )));
        }
    };
    Ok(Value {
        flags: 0,
        data_type,
        data,
        unit: 0,
        format: String::new(),
        shown: String::new(),
    })
}

/// A typed value of the version: [`value`] from R2007, [`value_r2004`]
/// before.
fn value_of(o: &mut Obj, objects: bool) -> Result<Value, DwgError> {
    if o.v >= Version::R2007 {
        value(o, objects)
    } else {
        value_r2004(o, objects)
    }
}

/// What a field shows, kept for the texts that use it ([`shown`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shown {
    pub evaluator: String,
    pub code: String,
    /// Its value's text (the value's own where the field has none).
    pub text: String,
    pub children: Vec<u64>,
}

/// The data types of the values a field's DXF form is written for (the
/// sample drawings' fields hold 0, 1, 2, 4, 8 and 64; the others as the
/// specification gives them, a result buffer as a buffer, mitcad#4877); a
/// field with another is kept as stored.
const FIELD_TYPES: [i32; 11] = [0, 1, 2, 4, 8, 16, 32, 64, 128, 256, 512];

/// Splits a text into DXF's pieces of 250 characters: the first with
/// `first`, the rest with `rest`.
fn pieces(g: &mut G, first: i32, rest: i32, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        g.s(first, "");
        return;
    }
    for (k, piece) in chars.chunks(250).enumerate() {
        g.s(
            if k == 0 { first } else { rest },
            piece.iter().collect::<String>(),
        );
    }
}

/// A `FIELD` (R2004 on) into its DXF groups (`AcDbField`): its evaluator
/// (1), code (2, 3 for more), children (90, 360 each), objects (97, 331
/// each), R2004's format (4, when it has one), flags (91, 92, 94, 95),
/// error (96, 300), data sets (93, each a key 6 and a value), its value (7 `ACFD_FIELD_VALUE` and the value),
/// its value's text (301, 9 for more) and that text's length (98). What
/// it shows is kept in `fields` by its handle.
pub(super) fn field(
    o: &mut Obj,
    item: &mut Item,
    fields: &mut HashMap<u64, Shown>,
) -> Result<(), DwgError> {
    let evaluator = o.text()?;
    let code = o.text()?;
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    let mut children = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        children.push(o.h()?);
    }
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    let mut objects = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        objects.push(o.h()?);
    }
    let format = if o.v < Version::R2007 {
        o.text()?
    } else {
        String::new()
    };
    let mut flags = [0i32; 5];
    for f in &mut flags {
        *f = o.data.bl()?;
    }
    let error = o.text()?;
    let main = value_of(o, true)?;
    let text = o.text()?;
    let length = o.data.bl()?;
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    let mut sets = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        let key = o.text()?;
        sets.push((key, value_of(o, true)?));
    }
    o.at_data_end()?;
    for v in std::iter::once(&main).chain(sets.iter().map(|(_, v)| v)) {
        if !FIELD_TYPES.contains(&v.data_type) {
            return Err(DwgError::Unsupported(format!(
                "a field's value of the type {}",
                v.data_type
            )));
        }
    }
    let g = &mut item.body;
    g.s(100, "AcDbField");
    g.s(1, evaluator.clone());
    pieces(g, 2, 3, &code);
    g.i(90, children.len() as i64);
    for h in &children {
        g.h(360, *h);
    }
    g.i(97, objects.len() as i64);
    for h in &objects {
        g.h(331, *h);
    }
    if !format.is_empty() {
        g.s(4, format);
    }
    let [option, filing, state, status, error_code] = flags;
    g.i(91, i64::from(option));
    g.i(92, i64::from(filing));
    g.i(94, i64::from(state));
    g.i(95, i64::from(status));
    g.i(96, i64::from(error_code));
    g.s(300, error);
    g.i(93, sets.len() as i64);
    for (key, v) in &sets {
        g.s(6, key.clone());
        v.groups(g);
    }
    g.s(7, "ACFD_FIELD_VALUE");
    main.groups(g);
    pieces(g, 301, 9, &text);
    g.i(98, i64::from(length));
    let text = if text.is_empty() { main.text() } else { text };
    fields.insert(
        o.handle,
        Shown {
            evaluator,
            code,
            text,
            children,
        },
    );
    Ok(())
}

/// A `FIELDLIST` (R2004 on) into its DXF groups: `AcDbIdSet` with its
/// count (90) and fields (330 each), then `AcDbFieldList`. Its bit, clear
/// in every sample, has no group: a list with it set is kept as stored.
pub(super) fn list(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    if o.data.bit()? {
        return Err(DwgError::Unsupported(
            "a field list with its flag set".to_string(),
        ));
    }
    o.at_data_end()?;
    let mut handles = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        handles.push(o.h()?);
    }
    g.s(100, "AcDbIdSet");
    g.i(90, handles.len() as i64);
    for h in handles {
        g.h(330, h);
    }
    g.s(100, "AcDbFieldList");
    Ok(())
}

/// The text a field shows: its value's text, or for a text field its code
/// with each `%<\_FldIdx N>%` replaced by its child N's text (a child
/// not read leaves its mark as it is). None for a field not read.
pub(crate) fn shown(fields: &HashMap<u64, Shown>, handle: u64) -> Option<String> {
    compose(fields, handle, 0)
}

fn compose(fields: &HashMap<u64, Shown>, handle: u64, depth: usize) -> Option<String> {
    // Fields nest a level or two; a deeper chain is a loop.
    if depth > 16 {
        return None;
    }
    let f = fields.get(&handle)?;
    if f.evaluator != "_text" {
        return Some(f.text.clone());
    }
    const MARK: &str = "%<\\_FldIdx ";
    let mut out = String::new();
    let mut rest = f.code.as_str();
    while let Some(at) = rest.find(MARK) {
        out.push_str(&rest[..at]);
        let after = &rest[at + MARK.len()..];
        let Some(end) = after.find(">%") else {
            out.push_str(&rest[at..]);
            rest = "";
            break;
        };
        let child = after[..end]
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|i| f.children.get(i))
            .and_then(|c| compose(fields, *c, depth + 1));
        match child {
            Some(text) => out.push_str(&text),
            None => out.push_str(&rest[at..at + MARK.len() + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Some(out)
}

/// Gives each table cell that holds a field and no text of its own (a
/// field cell stores none) the text its field shows: its last text group
/// (1, empty) before its field's handle (344) becomes the field's text in
/// pieces of 250 characters (2, the last one 1).
pub(super) fn fill_cells(items: &mut BTreeMap<u64, Item>, fields: &HashMap<u64, Shown>) {
    if fields.is_empty() {
        return;
    }
    for item in items.values_mut() {
        if item.kind != "ACAD_TABLE" {
            continue;
        }
        let groups = &mut item.body.0;
        let mut k = 1;
        while k < groups.len() {
            let (V::H(field), (1, V::S(text))) = (&groups[k].1, &groups[k - 1]) else {
                k += 1;
                continue;
            };
            if groups[k].0 != 344 || !text.is_empty() {
                k += 1;
                continue;
            }
            let Some(text) = shown(fields, *field).filter(|s| !s.is_empty()) else {
                k += 1;
                continue;
            };
            let chars: Vec<char> = text.chars().collect();
            let mut pieces: Vec<(i32, V)> = chars
                .chunks(250)
                .map(|c| (2, V::S(c.iter().collect())))
                .collect();
            if let Some(last) = pieces.last_mut() {
                last.0 = 1;
            }
            // The empty text out, the pieces in, before the field's handle.
            let tail = groups.split_off(k);
            groups.pop();
            groups.extend(pieces);
            k = groups.len() + 1;
            groups.extend(tail);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_field(code: &str, children: &[u64]) -> Shown {
        Shown {
            evaluator: "_text".to_string(),
            code: code.to_string(),
            text: String::new(),
            children: children.to_vec(),
        }
    }

    fn value_field(text: &str) -> Shown {
        Shown {
            evaluator: "AcExpr".to_string(),
            code: "\\AcExpr (G3*H3)".to_string(),
            text: text.to_string(),
            children: Vec::new(),
        }
    }

    /// A text field shows its code with its children's texts put in (as
    /// the samples' `%<\_FldIdx 0>%-%<\_FldIdx 1>%` of R2013); a child not
    /// read leaves its mark; a loop ends.
    #[test]
    fn a_text_field_shows_its_children_s_texts() {
        let mut fields = HashMap::new();
        fields.insert(1, text_field("%<\\_FldIdx 0>%-%<\\_FldIdx 1>%", &[2, 3]));
        fields.insert(2, value_field("$378.00"));
        fields.insert(3, value_field("----"));
        assert_eq!(shown(&fields, 1).as_deref(), Some("$378.00-----"));
        assert_eq!(shown(&fields, 2).as_deref(), Some("$378.00"));
        assert_eq!(shown(&fields, 9), None);

        fields.insert(
            4,
            text_field("Total %<\\_FldIdx 0>% and %<\\_FldIdx 1>%", &[2]),
        );
        assert_eq!(
            shown(&fields, 4).as_deref(),
            Some("Total $378.00 and %<\\_FldIdx 1>%")
        );
        fields.insert(5, text_field("%<\\_FldIdx 0>%", &[5]));
        assert_eq!(
            shown(&fields, 5).as_deref(),
            Some("%<\\_FldIdx 0>%"),
            "a field that holds itself"
        );
    }

    /// A table's field cell (an empty text before its field's handle)
    /// gets its field's text; a cell with a text of its own keeps it.
    #[test]
    fn a_field_cell_gets_its_field_s_text() {
        let mut fields = HashMap::new();
        fields.insert(0x70, text_field("%<\\_FldIdx 0>%", &[0x71]));
        fields.insert(0x71, value_field("$3005.00"));
        let mut items = BTreeMap::new();
        let mut table = Item::new(0x45, "ACAD_TABLE");
        let g = &mut table.body;
        g.i(171, 1);
        g.s(1, "A1");
        g.h(344, 0x70);
        g.i(171, 1);
        g.s(1, "");
        g.h(344, 0x70);
        g.i(171, 1);
        g.s(1, "");
        items.insert(0x45, table);
        fill_cells(&mut items, &fields);
        let texts: Vec<&V> = items[&0x45]
            .body
            .0
            .iter()
            .filter(|(c, _)| *c == 1)
            .map(|(_, v)| v)
            .collect();
        assert_eq!(
            texts,
            vec![
                &V::S("A1".to_string()),
                &V::S("$3005.00".to_string()),
                &V::S(String::new())
            ]
        );
    }
}

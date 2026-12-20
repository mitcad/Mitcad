// SPDX-License-Identifier: MIT
//! Fields (`FIELD`) and the drawing's list of them (`FIELDLIST`) from
//! their DXF groups (mitcad#4877), in the layouts [`crate::to_dxf`]'s
//! `field` reads back to the same groups, from R2004 (the first version
//! with fields; R2000 has none, so they are left out there):
//!
//! - a field: its evaluator, code, children and objects (a handle each),
//!   R2004's format, its evaluation and filing options, state, status,
//!   error code and message, its value, its value's text and that text's
//!   length, then its data sets (a key and a value each);
//! - a typed value: from R2007 its flags and data type, its data unless
//!   the flags' first bit says none is stored (a long, a double, a
//!   string's UTF-16 ending in a zero with its byte count, bytes with
//!   their count (a date, a buffer, a result buffer), a point with its
//!   size, an object's handle), its unit type, format and the text it
//!   shows; in R2004 its data type and its data only (a string as a TV);
//! - a field list: its count, its bit (clear) and a handle per field.
//!
//! A field's evaluated text is written as it was: MitCad does not
//! evaluate fields. A field with a value of a type that is none of the
//! specification's is left out.

use crate::Version;
use crate::fixture::ObjectWriter;

use super::common::tv;
use super::table::utf16z;
use super::{Cx, Gs, hex_handle, unhex};

/// A typed value's data as its groups give it.
#[derive(Clone, Debug, PartialEq)]
enum Data {
    Long(i64),
    Double(f64),
    Text(String),
    Bytes(Vec<u8>),
    Point([f64; 3]),
    Object(u64),
}

/// A typed value as its groups give it.
#[derive(Clone, Debug, PartialEq)]
struct Value {
    flags: i64,
    data_type: i64,
    data: Data,
    unit: i64,
    format: String,
    shown: String,
}

/// Whether a group ends a typed value that has no `ACVALUE_END`.
fn ends_value(code: i32) -> bool {
    matches!(code, 6 | 7 | 9 | 98 | 301)
}

/// A typed value from its groups (after its key), to its 304
/// `ACVALUE_END`; and the index after it.
fn value(groups: &[(i32, String)], from: usize) -> (Value, usize) {
    let mut end = from;
    while end < groups.len() && groups[end].0 != 304 && !ends_value(groups[end].0) {
        end += 1;
    }
    let g = Gs(&groups[from..end]);
    let next = if end < groups.len() && groups[end].0 == 304 {
        end + 1
    } else {
        end
    };
    let data_type = g.id(90, 0);
    let data = match data_type {
        2 => Data::Double(g.fd(140, 0.0)),
        4 | 512 => Data::Text(g.text(1)),
        8 | 128 | 256 => Data::Bytes(g.all(310).into_iter().flat_map(unhex).collect()),
        16 | 32 => Data::Point(g.p3(10)),
        64 => Data::Object(g.h(330)),
        _ => Data::Long(g.id(91, 0)),
    };
    let value = Value {
        flags: g.id(93, 0),
        data_type,
        data,
        unit: g.id(94, 0),
        format: g.text(300),
        shown: g.text(302),
    };
    (value, next)
}

/// Writes a typed value; false for a type without a layout here.
fn write_value(w: &mut ObjectWriter, x: &Value) -> bool {
    if !matches!(
        x.data_type,
        0 | 1 | 2 | 4 | 8 | 16 | 32 | 64 | 128 | 256 | 512
    ) {
        return false;
    }
    let r2007 = w.v >= Version::R2007;
    if r2007 {
        w.data.bl(x.flags as i32);
    }
    w.data.bl(x.data_type as i32);
    if !r2007 || x.flags & 1 == 0 {
        match (x.data_type, &x.data) {
            (2, Data::Double(d)) => {
                w.data.bd(*d);
            }
            (4 | 512, Data::Text(t)) if r2007 => {
                let bytes = utf16z(t);
                w.data.bl(bytes.len() as i32).bytes(&bytes);
            }
            (4 | 512, Data::Text(t)) => tv(w, t),
            (8 | 128 | 256, Data::Bytes(b)) => {
                w.data.bl(b.len() as i32).bytes(b);
            }
            (16, Data::Point(p)) => {
                w.data.bl(16).rd(p[0]).rd(p[1]);
            }
            (32, Data::Point(p)) => {
                w.data.bl(24).rd(p[0]).rd(p[1]).rd(p[2]);
            }
            (64, Data::Object(h)) => w.h(5, *h),
            (_, Data::Long(n)) => {
                w.data.bl(*n as i32);
            }
            // No data stored in R2007's form, the type's none in R2004's.
            (2, _) => {
                w.data.bd(0.0);
            }
            (4 | 512, _) if r2007 => {
                let bytes = utf16z("");
                w.data.bl(bytes.len() as i32).bytes(&bytes);
            }
            (4 | 512, _) => tv(w, ""),
            (16, _) => {
                w.data.bl(16).rd(0.0).rd(0.0);
            }
            (32, _) => {
                w.data.bl(24).rd(0.0).rd(0.0).rd(0.0);
            }
            (64, _) => w.h(5, 0),
            // A long's, or bytes' count of none.
            _ => {
                w.data.bl(0);
            }
        }
    }
    if r2007 {
        w.data.bl(x.unit as i32);
        tv(w, &x.format);
        tv(w, &x.shown);
    }
    true
}

/// A field as its groups give it.
struct Field {
    evaluator: String,
    code: String,
    children: Vec<u64>,
    objects: Vec<u64>,
    format: String,
    flags: [i64; 5],
    error: String,
    sets: Vec<(String, Value)>,
    main: Option<Value>,
    text: String,
    length: Option<i64>,
}

fn parse(g: Gs) -> Field {
    let groups = g.0;
    // Its own groups: up to its first data set's key or its value.
    let first = groups
        .iter()
        .position(|x| matches!(x.0, 6 | 7))
        .unwrap_or(groups.len());
    let head = Gs(&groups[..first]);
    let mut code = String::new();
    for (c, v) in head.0 {
        if matches!(c, 2 | 3) {
            code.push_str(v);
        }
    }
    let mut field = Field {
        evaluator: head.text(1),
        code,
        children: head.all(360).into_iter().map(hex_handle).collect(),
        objects: head.all(331).into_iter().map(hex_handle).collect(),
        format: head.text(4),
        flags: [91, 92, 94, 95, 96].map(|c| head.id(c, 0)),
        error: head.text(300),
        sets: Vec::new(),
        main: None,
        text: String::new(),
        length: None,
    };
    let mut k = first;
    let mut tail = groups.len();
    while k < groups.len() {
        match groups[k].0 {
            6 => {
                let key = groups[k].1.clone();
                let (v, next) = value(groups, k + 1);
                field.sets.push((key, v));
                k = next;
            }
            7 => {
                let (v, next) = value(groups, k + 1);
                field.main = Some(v);
                tail = next;
                break;
            }
            _ => k += 1,
        }
    }
    // The value's text: its first piece (301), then the rest (9); its
    // length.
    let rest = Gs(&groups[tail.min(groups.len())..]);
    let mut text = String::new();
    for (c, v) in rest.0 {
        if matches!(c, 301 | 9) {
            text.push_str(v);
        }
    }
    field.text = text;
    field.length = rest.i(98);
    field
}

/// Writes a `FIELD`'s own data and handles; why it is left out when it is
/// not written.
pub(super) fn field(w: &mut ObjectWriter, all: Gs) -> Result<(), String> {
    let g = all.sub("AcDbField");
    let g = if g.0.is_empty() { all } else { g };
    let f = parse(g);
    tv(w, &f.evaluator);
    tv(w, &f.code);
    w.data.bl(f.children.len() as i32);
    for h in &f.children {
        w.h(3, *h);
    }
    w.data.bl(f.objects.len() as i32);
    for h in &f.objects {
        w.h(5, *h);
    }
    if w.v < Version::R2007 {
        tv(w, &f.format);
    }
    for x in f.flags {
        w.data.bl(x as i32);
    }
    tv(w, &f.error);
    let none = Value {
        flags: 1,
        data_type: 0,
        data: Data::Long(0),
        unit: 0,
        format: String::new(),
        shown: String::new(),
    };
    let why = "a field's value of a type the writer has no layout for".to_string();
    if !write_value(w, f.main.as_ref().unwrap_or(&none)) {
        return Err(why);
    }
    tv(w, &f.text);
    let length = f
        .length
        .unwrap_or_else(|| f.text.encode_utf16().count() as i64);
    w.data.bl(length as i32);
    w.data.bl(f.sets.len() as i32);
    for (key, x) in &f.sets {
        tv(w, key);
        if !write_value(w, x) {
            return Err(why);
        }
    }
    Ok(())
}

/// Writes a `FIELDLIST`'s own data and handles: its fields (330 of
/// `AcDbIdSet`) and its bit, clear.
pub(super) fn list(w: &mut ObjectWriter, all: Gs) {
    let g = all.sub("AcDbIdSet");
    let fields: Vec<u64> = g.all(330).into_iter().map(hex_handle).collect();
    w.data.bl(fields.len() as i32).bit(false);
    for h in fields {
        w.h(4, h);
    }
}

/// Whether a version has fields (R2004 on).
pub(super) fn in_version(cx: &Cx) -> bool {
    cx.v >= Version::R2004
}

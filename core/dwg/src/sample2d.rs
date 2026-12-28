// SPDX-License-Identifier: MIT
//! A 2D test drawing of every version (mitcad#4752), written with
//! [`crate::fixture`] as the specification lays the objects out, for the
//! tests of [`crate::to_dxf`] and of the drafting crate's `.dwg` read.
//!
//! What it holds (handles in brackets):
//! - layers `0` and `Walls` (off and locked, red), the text style
//!   `Standard`, the line types `Continuous` and `Dashed`, the
//!   applications `ACAD` and `MITCADTEST`;
//! - the block `Bolt` (a circle and the attribute definition `SIZE`);
//! - in model space: a line on `Walls` with extended data [0x30], a circle,
//!   an arc of a quarter turn, a closed light polyline with a bulge and a
//!   width, a text, a multiline text, a reference to `Bolt` with the
//!   attribute `SIZE` = `M8`, a solid hatch, a linear dimension, an
//!   ellipse, a spline, a 3D polyline lifted off the plane, a 3D solid,
//!   an entity of a class shown by its proxy graphics (a line and a
//!   circle), an arc length dimension, a multileader with a text and a
//!   table of two rows and two columns with its block `*T1`;
//! - the dimension style `ISO-25` (its sizes, decimals, separator and
//!   text style set);
//! - the layout `Layout1` (A4 across) with its paper's viewport, a
//!   viewport onto model space (from above, or from a direction given:
//!   [`drawing_viewed_from`], or with a view target:
//!   [`drawing_with_view_target`]) and a line on the paper;
//! - the named objects: layouts, a group of the line and the circle, an
//!   object of an unknown class, the multileader style `Notes` and the
//!   table style `Parts list`;
//! - from R2007, fields as the sample drawings store them (mitcad#5155):
//!   the text's (its extension dictionary's `ACAD_FIELD`, a text field of
//!   a variable showing `Hello`), the table's last cell's (a text field of
//!   an expression showing `$378.00`, the cell storing no text) and the
//!   field list;
//! - in [`drawing_with_views`] only, a view table of a model space view
//!   and a paper space view (mitcad#5226);
//! - in [`drawing_with_bodies`] only, 3D entities with their bodies
//!   (mitcad#6601): a polyface mesh with a vertex, a face and its end,
//!   first in the model space; a 3D solid on `Walls` after the line, with
//!   an extension dictionary; a 3D face in the block `Bolt`; and no table
//!   (nor its block and fields), as a reference with one cannot be edited
//!   in place.

use std::collections::BTreeMap;

use crate::Version;
use crate::classes::Class;
use crate::fixture::{ObjectWriter, container};
use crate::header::HeaderVars;

/// Where an entity is.
#[derive(Clone, Copy)]
enum At {
    Model,
    Paper,
    Owner(u64),
}

/// The handles of the drawing's objects.
pub mod handles {
    pub const BLOCK_CONTROL: u64 = 1;
    pub const LAYER_CONTROL: u64 = 2;
    pub const STYLE_CONTROL: u64 = 3;
    pub const LTYPE_CONTROL: u64 = 4;
    pub const APPID_CONTROL: u64 = 5;
    pub const DIMSTYLE_CONTROL: u64 = 6;
    pub const LAYER_0: u64 = 0x10;
    pub const LAYER_WALLS: u64 = 0x11;
    pub const STANDARD: u64 = 0x12;
    pub const CONTINUOUS: u64 = 0x13;
    pub const DASHED: u64 = 0x14;
    pub const ACAD: u64 = 0x15;
    pub const MITCADTEST: u64 = 0x16;
    pub const ISO25: u64 = 0x17;
    pub const MODEL: u64 = 0x18;
    pub const PAPER: u64 = 0x19;
    pub const BOLT: u64 = 0x1A;
    /// The table's block `*T1`, its BLOCK and ENDBLK, its line.
    pub const TABLE_BLOCK: u64 = 0x23;
    pub const TABLE_LINE: u64 = 0x26;
    pub const LINE: u64 = 0x30;
    pub const CIRCLE: u64 = 0x31;
    pub const INSERT: u64 = 0x36;
    pub const POLYLINE_3D: u64 = 0x3D;
    pub const PROXY: u64 = 0x42;
    pub const ARC_DIMENSION: u64 = 0x43;
    pub const MLEADER: u64 = 0x44;
    pub const TABLE: u64 = 0x45;
    pub const PAPER_VIEWPORT: u64 = 0x50;
    pub const MODEL_VIEWPORT: u64 = 0x51;
    pub const PAPER_LINE: u64 = 0x52;
    pub const ROOT: u64 = 0x60;
    pub const LAYOUTS: u64 = 0x61;
    pub const MODEL_LAYOUT: u64 = 0x62;
    pub const LAYOUT1: u64 = 0x63;
    pub const GROUPS: u64 = 0x64;
    pub const GROUP: u64 = 0x65;
    pub const UNKNOWN: u64 = 0x66;
    pub const MLEADER_STYLE: u64 = 0x67;
    pub const MLEADER_STYLES: u64 = 0x68;
    pub const TABLE_STYLE: u64 = 0x69;
    pub const TABLE_STYLES: u64 = 0x6A;
    /// From R2007 (mitcad#5155): the text's extension dictionary, its
    /// `ACAD_FIELD` dictionary, its text field and that field's child.
    pub const TEXT_XDIC: u64 = 0x6B;
    pub const TEXT_FIELDS: u64 = 0x6C;
    pub const TEXT_FIELD: u64 = 0x6D;
    pub const TEXT_FIELD_VALUE: u64 = 0x6E;
    /// The table's last cell's text field and its child, the field list.
    pub const CELL_FIELD: u64 = 0x6F;
    pub const CELL_FIELD_VALUE: u64 = 0x70;
    pub const FIELD_LIST: u64 = 0x71;
    /// Only in [`super::drawing_with_views`] (mitcad#5226): the view
    /// table's control and its two views.
    pub const VIEW_CONTROL: u64 = 0x72;
    pub const VIEW_MODEL: u64 = 0x73;
    pub const VIEW_PAPER: u64 = 0x74;
    /// In [`super::drawing_with_bodies`] only: the solid and its extension
    /// dictionary, the 3D face, the mesh with its parts and end.
    pub const SOLID: u64 = 0x80;
    pub const SOLID_XDIC: u64 = 0x81;
    pub const FACE: u64 = 0x82;
    pub const MESH: u64 = 0x83;
    pub const MESH_PARTS: [u64; 3] = [0x84, 0x85, 0x86];
    /// The bare 3D solid every drawing has.
    pub const BARE_SOLID: u64 = 0x41;
}

use handles::*;

/// The classes of the drawing.
pub fn classes() -> Vec<Class> {
    classes_with("MITCADDATA")
}

/// The classes of the drawing, its object class (501) named `data` (an
/// object of a class the converter keeps otherwise, mitcad#5117).
pub fn classes_with(data: &str) -> Vec<Class> {
    vec![
        Class {
            number: 500,
            flags: 0,
            app_name: "MitCad test".into(),
            cpp_name: "MitCadThing".into(),
            dxf_name: "MITCADTHING".into(),
            entity: true,
        },
        Class {
            number: 501,
            flags: 0,
            app_name: "MitCad test".into(),
            cpp_name: "MitCadData".into(),
            dxf_name: data.into(),
            entity: false,
        },
        Class {
            number: 502,
            flags: 0,
            app_name: "ObjectDBX Classes".into(),
            cpp_name: "AcDbArcDimension".into(),
            dxf_name: "ARC_DIMENSION".into(),
            entity: true,
        },
        Class {
            number: 503,
            flags: 0,
            app_name: "ObjectDBX Classes".into(),
            cpp_name: "AcDbMLeader".into(),
            dxf_name: "MULTILEADER".into(),
            entity: true,
        },
        Class {
            number: 504,
            flags: 0,
            app_name: "ObjectDBX Classes".into(),
            cpp_name: "AcDbTable".into(),
            dxf_name: "ACAD_TABLE".into(),
            entity: true,
        },
        Class {
            number: 505,
            flags: 0,
            app_name: "ObjectDBX Classes".into(),
            cpp_name: "AcDbMLeaderStyle".into(),
            dxf_name: "MLEADERSTYLE".into(),
            entity: false,
        },
        Class {
            number: 506,
            flags: 0,
            app_name: "ObjectDBX Classes".into(),
            cpp_name: "AcDbTableStyle".into(),
            dxf_name: "TABLESTYLE".into(),
            entity: false,
        },
        Class {
            number: 507,
            flags: 0,
            app_name: "ObjectDBX Classes".into(),
            cpp_name: "AcDbField".into(),
            dxf_name: "FIELD".into(),
            entity: false,
        },
        Class {
            number: 508,
            flags: 0,
            app_name: "ObjectDBX Classes".into(),
            cpp_name: "AcDbFieldList".into(),
            dxf_name: "FIELDLIST".into(),
            entity: false,
        },
    ]
}

/// The proxy graphics of the class entity, as the specification lays
/// them out: their size and count, then each primitive's size, type and
/// data: a polyline (6) from (90, 0) to (100, 10) and a circle (2) at
/// (95, 5) of radius 2.
pub fn proxy_graphics() -> Vec<u8> {
    let mut prims: Vec<Vec<u8>> = Vec::new();
    let mut polyline = Vec::new();
    polyline.extend(2u32.to_le_bytes());
    for c in [90.0f64, 0.0, 0.0, 100.0, 10.0, 0.0] {
        polyline.extend(c.to_le_bytes());
    }
    prims.push(primitive(6, &polyline));
    let mut circle = Vec::new();
    for c in [95.0f64, 5.0, 0.0, 2.0, 0.0, 0.0, 1.0] {
        circle.extend(c.to_le_bytes());
    }
    prims.push(primitive(2, &circle));
    let body: Vec<u8> = prims.concat();
    let mut out = Vec::new();
    out.extend(((body.len() + 8) as u32).to_le_bytes());
    out.extend((prims.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

fn primitive(kind: u32, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(((data.len() + 8) as u32).to_le_bytes());
    out.extend(kind.to_le_bytes());
    out.extend_from_slice(data);
    out
}

/// CMC: a color by its index (from R2004 with no RGB value and no names).
fn cmc(w: &mut ObjectWriter, index: i16) {
    w.data.bs(index);
    if w.v >= Version::R2004 {
        w.data.bl(0).rc(0);
    }
}

fn object_common(w: &mut ObjectWriter, owner: u64) {
    w.data.bl(0);
    if w.v >= Version::R2004 {
        w.data.bit(true);
    }
    if w.v >= Version::R2013 {
        w.data.bit(false);
    }
    w.h(4, owner);
    if w.v < Version::R2004 {
        w.h(3, 0);
    }
}

fn entry(w: &mut ObjectWriter, name: &str) {
    w.text(name);
    w.data.bit(false);
    if w.v < Version::R2007 {
        w.data.bs(0);
    }
    w.data.bit(false);
}

fn entity_common(w: &mut ObjectWriter, at: At, layer: u64, color: i16) {
    entity_common_with(w, at, layer, color, None);
}

/// The common entity data with an extension dictionary (`xdic`).
fn entity_common_with(w: &mut ObjectWriter, at: At, layer: u64, color: i16, xdic: Option<u64>) {
    entity_common_stored(w, at, layer, color, xdic, false);
}

/// [`entity_common_with`] of an entity whose body is in the data storage
/// (R2013 on, `stored`).
fn entity_common_stored(
    w: &mut ObjectWriter,
    at: At,
    layer: u64,
    color: i16,
    xdic: Option<u64>,
    stored: bool,
) {
    let v = w.v;
    w.data.bb(match at {
        At::Owner(_) => 0,
        At::Paper => 1,
        At::Model => 2,
    });
    w.data.bl(0);
    if v >= Version::R2004 {
        w.data.bit(xdic.is_none());
    }
    if v >= Version::R2013 {
        w.data.bit(stored);
    }
    if v <= Version::R14 {
        w.data.bit(true);
    }
    if v <= Version::R2000 {
        w.data.bit(true);
    }
    w.data.bs(color);
    w.data.bd(1.0);
    if v >= Version::R2000 {
        w.data.bb(0).bb(0);
    }
    if v >= Version::R2007 {
        w.data.bb(0).rc(0);
    }
    if v >= Version::R2010 {
        w.data.bit(false).bit(false).bit(false);
    }
    w.data.bs(0);
    if v >= Version::R2000 {
        w.data.rc(29);
    }
    if let At::Owner(o) = at {
        w.h(4, o);
    }
    if v < Version::R2004 {
        w.h(3, xdic.unwrap_or(0));
    } else if let Some(x) = xdic {
        w.h(3, x);
    }
    w.h(5, layer);
}

/// A table control with its entries.
fn control(v: Version, code: u16, handle: u64, entries: &[u64]) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, code, handle, false);
    object_common(&mut w, 0);
    w.data.bl(entries.len() as i32);
    for e in entries {
        w.h(2, *e);
    }
    w.finish(false)
}

fn layer(v: Version, handle: u64, name: &str, color: i16, locked: bool) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x33, handle, false);
    object_common(&mut w, LAYER_CONTROL);
    entry(&mut w, name);
    if v <= Version::R14 {
        w.data.bit(false).bit(color >= 0).bit(false).bit(locked);
    } else {
        // Plotted, line weight by default (index 31).
        w.data.bs(16 | if locked { 8 } else { 0 } | (31 << 5));
    }
    w.data.bs(color);
    if v >= Version::R2004 {
        w.data.bl(0).rc(0);
    }
    w.h(5, 0);
    if v >= Version::R2000 {
        w.h(5, 0);
    }
    if v >= Version::R2007 {
        w.h(5, 0);
    }
    w.h(5, CONTINUOUS);
    w.finish(false)
}

fn style(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x35, STANDARD, false);
    object_common(&mut w, STYLE_CONTROL);
    entry(&mut w, "Standard");
    w.data
        .bit(false)
        .bit(false)
        .bd(0.0)
        .bd(1.0)
        .bd(0.0)
        .rc(0)
        .bd(2.5);
    w.text("arial.ttf");
    w.text("");
    w.h(5, 0);
    w.finish(false)
}

fn linetype(v: Version, handle: u64, name: &str, dashes: &[f64]) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x39, handle, false);
    object_common(&mut w, LTYPE_CONTROL);
    entry(&mut w, name);
    w.text(if dashes.is_empty() {
        "Solid line"
    } else {
        "Dashed __ __"
    });
    w.data
        .bd(dashes.iter().map(|d| d.abs()).sum())
        .rc(b'A')
        .rc(dashes.len() as u8);
    for d in dashes {
        w.data.bd(*d).bs(0).rd(0.0).rd(0.0).bd(1.0).bd(0.0).bs(0);
    }
    if v < Version::R2007 {
        w.data.bytes(&[0; 256]);
    }
    w.h(5, 0);
    for _ in dashes {
        w.h(5, 0);
    }
    w.finish(false)
}

fn appid(v: Version, handle: u64, name: &str) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x43, handle, false);
    object_common(&mut w, APPID_CONTROL);
    entry(&mut w, name);
    w.data.rc(0);
    w.h(5, 0);
    w.finish(false)
}

/// A block record with its BLOCK (`handle` + 3), its entities and its
/// ENDBLK (`handle` + 4).
fn block_record(
    v: Version,
    handle: u64,
    name: &str,
    entities: &[u64],
    layout: u64,
    begin: u64,
    end: u64,
) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x31, handle, false);
    object_common(&mut w, BLOCK_CONTROL);
    entry(&mut w, name);
    w.data.bit(false).bit(name == "Bolt").bit(false).bit(false);
    if v >= Version::R2000 {
        w.data.bit(false);
    }
    if v >= Version::R2004 {
        w.data.bl(entities.len() as i32);
    }
    w.data.bd3([0.0; 3]);
    w.text("");
    if v >= Version::R2000 {
        w.data.rc(0);
        w.text("");
        w.data.bl(0);
        if v >= Version::R2007 {
            w.data.bs(4).bit(true).rc(0);
        }
    }
    w.h(5, 0);
    w.h(3, begin);
    if v >= Version::R2004 {
        for e in entities {
            w.h(4, *e);
        }
    } else {
        w.h(4, entities.first().copied().unwrap_or(0));
        w.h(4, entities.last().copied().unwrap_or(0));
    }
    w.h(3, end);
    if v >= Version::R2000 {
        w.h(5, layout);
    }
    w.finish(false)
}

/// A block's BLOCK (type 4) or ENDBLK (5).
fn block_end(v: Version, code: u16, handle: u64, record: u64, name: &str) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, code, handle, true);
    entity_common(&mut w, At::Owner(record), LAYER_0, 256);
    if code == 4 {
        w.text(name);
    }
    w.finish(false)
}

fn line(v: Version, handle: u64, at: At, layer: u64, a: [f64; 3], b: [f64; 3]) -> ObjectWriter {
    let mut w = ObjectWriter::new(v, 0x13, handle, true);
    entity_common(&mut w, at, layer, 256);
    if v < Version::R2000 {
        w.data.bd3(a).bd3(b);
    } else {
        let flat = a[2] == 0.0 && b[2] == 0.0;
        w.data
            .bit(flat)
            .rd(a[0])
            .dd(b[0], a[0])
            .rd(a[1])
            .dd(b[1], a[1]);
        if !flat {
            w.data.rd(a[2]).dd(b[2], a[2]);
        }
    }
    w.data.bt(0.0).be([0.0, 0.0, 1.0]);
    w
}

fn circle(
    v: Version,
    handle: u64,
    at: At,
    center: [f64; 3],
    r: f64,
    arc: Option<(f64, f64)>,
) -> Vec<u8> {
    let code = if arc.is_some() { 0x11 } else { 0x12 };
    let mut w = ObjectWriter::new(v, code, handle, true);
    entity_common(&mut w, at, LAYER_0, 256);
    w.data.bd3(center).bd(r).bt(0.0).be([0.0, 0.0, 1.0]);
    if let Some((s, e)) = arc {
        w.data.bd(s).bd(e);
    }
    w.finish(false)
}

fn lwpolyline(v: Version, handle: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x4D, handle, true);
    entity_common(&mut w, At::Model, LAYER_0, 3);
    // Closed (512), a constant width (4), bulges (16).
    w.data.bs(512 | 4 | 16).bd(0.5).bl(3).bl(3);
    let points = [[0.0, 20.0], [10.0, 20.0], [10.0, 30.0]];
    for (k, p) in points.iter().enumerate() {
        if v < Version::R2000 || k == 0 {
            w.data.rd(p[0]).rd(p[1]);
        } else {
            let prev = points[k - 1];
            w.data.dd(p[0], prev[0]).dd(p[1], prev[1]);
        }
    }
    w.data.bd(1.0).bd(0.0).bd(0.0);
    w.finish(false)
}

/// A single-line text's own data, every field present.
fn text_data(w: &mut ObjectWriter, at: [f64; 2], height: f64, value: &str) {
    if w.v < Version::R2000 {
        w.data.bd(0.0).rd(at[0]).rd(at[1]).rd(at[0]).rd(at[1]);
        w.data
            .bd3([0.0, 0.0, 1.0])
            .bd(0.0)
            .bd(0.0)
            .bd(0.0)
            .bd(height)
            .bd(1.0);
        w.text(value);
        w.data.bs(0).bs(0).bs(0);
    } else {
        w.data
            .rc(0)
            .rd(0.0)
            .rd(at[0])
            .rd(at[1])
            .dd(at[0], at[0])
            .dd(at[1], at[1]);
        w.data
            .be([0.0, 0.0, 1.0])
            .bt(0.0)
            .rd(0.0)
            .rd(0.0)
            .rd(height)
            .rd(1.0);
        w.text(value);
        w.data.bs(0).bs(0).bs(0);
    }
}

fn text(v: Version, handle: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 1, handle, true);
    // From R2007 its text is a field's (mitcad#5155), held by its
    // extension dictionary.
    let xdic = (v >= Version::R2007).then_some(TEXT_XDIC);
    entity_common_with(&mut w, At::Model, LAYER_0, 256, xdic);
    text_data(&mut w, [0.0, 40.0], 2.5, "Hello");
    w.h(5, STANDARD);
    w.finish(false)
}

/// An attribute (`ATTRIB`, 2) or its definition (`ATTDEF`, 3).
fn attribute(v: Version, code: u16, handle: u64, at: At, value: &str) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, code, handle, true);
    entity_common(&mut w, at, LAYER_0, 256);
    text_data(&mut w, [0.0, 0.0], 1.0, value);
    if v >= Version::R2010 {
        w.data.rc(0);
    }
    if v >= Version::R2018 {
        w.data.rc(1);
    }
    w.text("SIZE");
    w.data.bs(0).rc(0);
    if v >= Version::R2007 {
        w.data.bit(false);
    }
    if code == 3 {
        if v >= Version::R2010 {
            w.data.rc(0);
        }
        w.text("Size?");
    }
    w.h(5, STANDARD);
    w.finish(false)
}

fn mtext(v: Version, handle: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x2C, handle, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    w.data
        .bd3([0.0, 50.0, 0.0])
        .bd3([0.0, 0.0, 1.0])
        .bd3([1.0, 0.0, 0.0]);
    if v >= Version::R2007 {
        w.data.bd(0.0);
    }
    w.data.bd(40.0).bd(2.5).bs(1).bs(1).bd(5.0).bd(20.0);
    w.text("Line\\Ptwo");
    if v >= Version::R2000 {
        w.data.bs(1).bd(1.0).bit(false);
    }
    if v >= Version::R2004 {
        w.data.bl(0);
    }
    w.h(5, STANDARD);
    w.finish(false)
}

fn insert(v: Version, handle: u64, attrib: u64, seqend: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 7, handle, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    w.data.bd3([20.0, 0.0, 0.0]);
    if v < Version::R2000 {
        w.data.bd3([1.0; 3]);
    } else {
        w.data.bb(3);
    }
    w.data.bd(0.0).bd3([0.0, 0.0, 1.0]).bit(true);
    if v >= Version::R2004 {
        w.data.bl(1);
    }
    w.h(5, BOLT);
    if v >= Version::R2004 {
        w.h(4, attrib);
    } else {
        w.h(4, attrib);
        w.h(4, attrib);
    }
    w.h(3, seqend);
    w.finish(false)
}

fn seqend(v: Version, handle: u64, owner: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 6, handle, true);
    entity_common(&mut w, At::Owner(owner), LAYER_0, 256);
    w.finish(false)
}

fn hatch(v: Version, handle: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x4E, handle, true);
    entity_common(&mut w, At::Model, LAYER_0, 5);
    if v >= Version::R2004 {
        w.data.bl(0).bl(0).bd(0.0).bd(0.0).bl(0).bd(0.0).bl(0);
        w.text("");
    }
    w.data.bd(0.0).bd3([0.0, 0.0, 1.0]);
    w.text("SOLID");
    w.data.bit(true).bit(false).bl(1);
    // One closed polyline loop, external (1) and a polyline (2).
    w.data.bl(3).bit(false).bit(true).bl(4);
    for p in [[30.0, 0.0], [40.0, 0.0], [40.0, 10.0], [30.0, 10.0]] {
        w.data.rd(p[0]).rd(p[1]);
    }
    w.data.bl(0);
    w.data.bs(0).bs(1).bl(0);
    w.finish(false)
}

fn dimension(v: Version, handle: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x15, handle, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    if v >= Version::R2010 {
        w.data.rc(0);
    }
    w.data.bd3([0.0, 0.0, 1.0]).rd(5.0).rd(-5.0).bd(0.0).rc(1);
    w.text("");
    w.data.bd(0.0).bd(0.0).bd3([1.0; 3]).bd(0.0);
    if v >= Version::R2000 {
        w.data.bs(5).bs(1).bd(1.0).bd(10.0);
    }
    if v >= Version::R2007 {
        w.data.bit(false).bit(false).bit(false);
    }
    w.data.rd(0.0).rd(0.0);
    w.data
        .bd3([0.0, 0.0, 0.0])
        .bd3([10.0, 0.0, 0.0])
        .bd3([10.0, -5.0, 0.0]);
    w.data.bd(0.0).bd(0.0);
    w.h(5, 0);
    w.h(5, 0);
    w.finish(false)
}

/// A dimension style's field: its kind and, where its value is set, its
/// DXF group.
#[derive(Clone, Copy)]
enum Dim {
    B,
    Rc(i32),
    Bs(i32),
    Bd(i32),
    T,
    C,
}

/// The fields of a dimension style record in the specification's order
/// (DIMSTYLE): R13 and R14 their own order, R2000 on another
/// with the fields of R2007 and R2010 among them.
fn dim_fields(v: Version) -> Vec<Dim> {
    use Dim::*;
    let mut f = Vec::new();
    if v <= Version::R14 {
        // DIMTOL to DIMSE2, DIMALT, DIMTOFL, DIMSAH, DIMTIX, DIMSOXD.
        f.extend([B; 11]);
        f.extend([Rc(171), Rc(78), B, B, Rc(283), Rc(280), Rc(287)]);
        f.extend([B, Rc(284), Rc(285), Rc(286), Rc(77)]);
        for c in [270, 275, 271, 272, 273, 274] {
            f.push(Bs(c));
        }
        for c in (40..=48).chain(140..=147) {
            f.push(Bd(c));
        }
        f.extend([T, T, T, T, T, C, C, C]);
        return f;
    }
    f.extend([T, T]);
    for c in 40..=48 {
        f.push(Bd(c));
    }
    if v >= Version::R2007 {
        f.extend([Bd(49), Bd(50), Bs(69), C]);
    }
    f.extend([B; 6]);
    f.extend([Bs(77), Bs(78), Bs(79)]);
    if v >= Version::R2007 {
        f.push(Bs(90));
    }
    for c in 140..=148 {
        f.push(Bd(c));
    }
    f.extend([B, Bs(171), B, B, B, B, C, C, C]);
    f.push(Bs(179));
    for c in 271..=280 {
        f.push(Bs(c));
    }
    f.extend([B, B]);
    for c in 283..=286 {
        f.push(Bs(c));
    }
    f.extend([B, Bs(289)]);
    if v >= Version::R2007 {
        f.push(B);
    }
    if v >= Version::R2010 {
        f.extend([B, Bd(0), T, Bd(0), T]);
    }
    f.extend([Bs(371), Bs(372)]);
    f
}

/// The dimension style `ISO-25`: scale 1, arrows 2.5, extension lines
/// 0.625 off and 1.25 past, baselines 3.75 apart, texts 3.5 high with a
/// gap of 0.625 above the line (DIMTAD 1), centre marks 2.5, two
/// decimals, trailing zeros left out (DIMZIN 8), a comma (DIMDSEP 44, from
/// R2000), the text style `Standard`.
fn dimstyle(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x45, ISO25, false);
    object_common(&mut w, DIMSTYLE_CONTROL);
    entry(&mut w, "ISO-25");
    for f in dim_fields(v) {
        match f {
            Dim::B => {
                w.data.bit(false);
            }
            Dim::Rc(c) => {
                w.data.rc(match c {
                    77 => 1,
                    78 => 8,
                    _ => 0,
                });
            }
            Dim::Bs(c) => {
                w.data.bs(match c {
                    77 => 1,
                    78 => 8,
                    271 => 2,
                    278 => 44,
                    _ => 0,
                });
            }
            Dim::Bd(c) => {
                w.data.bd(match c {
                    40 | 144 => 1.0,
                    41 | 141 => 2.5,
                    42 | 147 => 0.625,
                    43 => 3.75,
                    44 => 1.25,
                    140 => 3.5,
                    _ => 0.0,
                });
            }
            Dim::T => w.text(""),
            Dim::C => cmc(&mut w, 0),
        }
    }
    w.h(5, 0);
    w.h(5, STANDARD);
    let more = if v >= Version::R2007 { 7 } else { 4 };
    for _ in 0..more {
        w.h(5, 0);
    }
    w.finish(false)
}

/// The data every dimension starts with: the text at `mid`, the
/// measurement `measured` (R2000 on).
fn dim_common(w: &mut ObjectWriter, mid: [f64; 2], measured: f64) {
    let v = w.v;
    if v >= Version::R2010 {
        w.data.rc(0);
    }
    w.data
        .bd3([0.0, 0.0, 1.0])
        .rd(mid[0])
        .rd(mid[1])
        .bd(0.0)
        .rc(1);
    w.text("");
    w.data.bd(0.0).bd(0.0).bd3([1.0; 3]).bd(0.0);
    if v >= Version::R2000 {
        w.data.bs(5).bs(1).bd(1.0).bd(measured);
    }
    if v >= Version::R2007 {
        w.data.bit(false).bit(false).bit(false);
    }
    w.data.rd(0.0).rd(0.0);
}

/// An arc length dimension of the half circle about (120, 0) of radius
/// 10, its text above it, in the style `ISO-25`.
fn arc_dimension(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 502, ARC_DIMENSION, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    dim_common(&mut w, [120.0, 15.0], 10.0 * std::f64::consts::PI);
    w.data
        .bd3([120.0, 15.0, 0.0])
        .bd3([130.0, 0.0, 0.0])
        .bd3([110.0, 0.0, 0.0])
        .bd3([120.0, 0.0, 0.0]);
    w.data
        .bit(false)
        .bd(0.0)
        .bd(std::f64::consts::PI)
        .bit(false)
        .bd3([0.0; 3])
        .bd3([0.0; 3]);
    w.h(5, ISO25);
    w.h(5, 0);
    w.finish(false)
}

/// A multileader of the style `Notes`: one leader of one line from
/// (140, 0) to (148, 10), its landing at (150, 10), the text `Note`.
fn mleader(v: Version) -> Vec<u8> {
    let r2010 = v >= Version::R2010;
    let mut w = ObjectWriter::new(v, 503, MLEADER, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    if r2010 {
        w.data.bs(2);
    }
    // The context data: one leader root with one line.
    w.data.bl(1);
    w.data
        .bit(true)
        .bit(false)
        .bd3([150.0, 10.0, 0.0])
        .bd3([1.0, 0.0, 0.0])
        .bl(0)
        .bl(0)
        .bd(2.0)
        .bl(1);
    w.data
        .bl(2)
        .bd3([140.0, 0.0, 0.0])
        .bd3([148.0, 10.0, 0.0])
        .bl(0)
        .bl(0);
    if r2010 {
        w.data.bs(0);
        cmc(&mut w, 256);
        w.h(5, 0);
        w.data.bl(0).bd(2.5);
        w.h(5, 0);
        w.data.bl(0);
        w.data.bs(1);
    }
    w.data
        .bd(1.0)
        .bd3([150.0, 10.0, 0.0])
        .bd(2.5)
        .bd(2.5)
        .bd(1.0)
        .bs(1)
        .bs(1)
        .bs(0)
        .bs(0)
        .bit(true);
    w.text("Note");
    w.data.bd3([0.0, 0.0, 1.0]);
    w.h(5, STANDARD);
    w.data
        .bd3([151.0, 11.25, 0.0])
        .bd3([1.0, 0.0, 0.0])
        .bd(0.0)
        .bd(0.0)
        .bd(0.0)
        .bd(1.0)
        .bs(1);
    cmc(&mut w, 256);
    w.data.bs(1).bs(1);
    cmc(&mut w, 256);
    w.data
        .bd(1.5)
        .bl(0)
        .bit(false)
        .bit(false)
        .bs(0)
        .bit(false)
        .bd(0.0)
        .bd(0.0)
        .bit(false)
        .bl(0)
        .bit(false);
    // No block content; the plane.
    w.data
        .bit(false)
        .bd3([0.0; 3])
        .bd3([1.0, 0.0, 0.0])
        .bd3([0.0, 1.0, 0.0])
        .bit(false);
    if r2010 {
        w.data.bs(9).bs(9);
    }
    // Its own properties.
    w.h(5, MLEADER_STYLE);
    w.data.bl(0).bs(1);
    cmc(&mut w, 256);
    w.h(5, 0);
    w.data.bl(0).bit(true).bit(true).bd(2.0);
    w.h(5, 0);
    w.data.bd(2.5).bs(2);
    w.h(5, STANDARD);
    w.data.bs(1).bs(1).bs(0).bs(0);
    cmc(&mut w, 256);
    w.data.bit(false);
    w.h(5, 0);
    cmc(&mut w, 256);
    w.data.bd3([1.0; 3]).bd(0.0).bs(0).bit(false);
    if !r2010 {
        // The list of arrow heads, up to R2007.
        w.data.bl(0);
    }
    w.data.bl(0).bit(false).bs(0).bs(0).bd(1.0);
    if r2010 {
        w.data.bs(0).bs(9).bs(9);
    }
    if v >= Version::R2013 {
        w.data.bit(false);
    }
    w.finish(false)
}

/// The multileader style `Notes`: text content, straight leaders, a
/// landing 2 off and a dogleg 8 long, arrows 3 long, texts 3.5 high in
/// `Standard`.
fn mleader_style(v: Version) -> Vec<u8> {
    let r2010 = v >= Version::R2010;
    let mut w = ObjectWriter::new(v, 505, MLEADER_STYLE, false);
    object_common(&mut w, MLEADER_STYLES);
    if r2010 {
        w.data.bs(2);
    }
    w.data.bs(2).bs(1).bs(0).bl(2).bd(0.0).bd(0.0).bs(1);
    cmc(&mut w, 256);
    w.h(5, 0);
    w.data.bl(0).bit(true).bd(2.0).bit(true).bd(8.0);
    w.text("Notes of the test drawing");
    w.h(5, 0);
    w.data.bd(3.0);
    w.text("");
    w.h(5, STANDARD);
    w.data.bs(1).bs(1);
    if v >= Version::R2007 {
        w.data.bs(0);
    }
    w.data.bs(0);
    cmc(&mut w, 256);
    w.data.bd(3.5).bit(false);
    if v >= Version::R2007 {
        w.data.bit(false);
    }
    w.data.bd(4.0);
    w.h(5, 0);
    cmc(&mut w, 256);
    w.data
        .bd3([1.0; 3])
        .bit(false)
        .bd(0.0)
        .bit(false)
        .bs(0)
        .bd(1.0)
        .bit(false)
        .bit(false)
        .bd(3.75);
    if r2010 {
        w.data.bs(0).bs(9).bs(9);
    }
    if v >= Version::R2013 {
        w.data.bit(false);
    }
    w.finish(false)
}

/// A table of two rows 8 high and two columns 20 and 30 wide at (0, -40),
/// its cells `A1`, `B1`, `A2`, `B2`, of the style `Parts list`, drawn by
/// the block `*T1`: up to R2004 each cell with its text; in R2007 each
/// cell's text a typed value, `A1` with an override of its alignment and
/// `B1` a string stored with no text shown, as R2007's drawings store
/// them; from R2010 a table content.
fn table(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 504, TABLE, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    w.data.bd3([0.0, -40.0, 0.0]);
    if v < Version::R2000 {
        w.data.bd3([1.0; 3]);
    } else {
        w.data.bb(3);
    }
    w.data.bd(0.0).bd3([0.0, 0.0, 1.0]).bit(false);
    if v >= Version::R2010 {
        table_content(&mut w);
        return w.finish(false);
    }
    // Its flag for its values, 22 as drawings have it.
    w.data
        .bs(22)
        .bd3([1.0, 0.0, 0.0])
        .bl(2)
        .bl(2)
        .bd(20.0)
        .bd(30.0)
        .bd(8.0)
        .bd(8.0);
    let r2007 = v >= Version::R2007;
    for text in ["A1", "B1", "A2", "B2"] {
        w.data.bs(1).rc(0).bit(false).bit(false).bl(1).bl(1).bd(0.0);
        if !r2007 {
            w.text(text);
            w.data.bit(false);
            continue;
        }
        // Overrides: of A1 its alignment (middle center).
        if text == "A1" {
            w.data.bit(true).bl(1).rc(0).bs(5);
        } else {
            w.data.bit(false);
        }
        w.data.bl(0);
        if text == "B1" {
            // A string (its bytes), with no text shown.
            let bytes = utf16z(text);
            w.data.bl(0).bl(4).bl(bytes.len() as i32);
            w.data.bytes(&bytes).bl(0);
            w.text("");
            w.text("");
        } else if text == "B2" {
            // A field's cell: no data and no text (its field's).
            w.data.bl(3).bl(512).bl(0);
            w.text("");
            w.text("");
        } else {
            // A general value: its text in UTF-16 ending in a zero.
            let bytes = utf16z(text);
            w.data.bl(6).bl(512).bl(bytes.len() as i32).bytes(&bytes);
            w.data.bl(0);
            w.text("");
            w.text(text);
        }
    }
    w.data.bit(false).bit(false).bit(false).bit(false);
    w.h(5, TABLE_BLOCK);
    w.h(5, TABLE_STYLE);
    // Each text cell's field object: the last cell's in R2007, none for the
    // others.
    for cell in ["A1", "B1", "A2", "B2"] {
        w.h(5, if r2007 && cell == "B2" { CELL_FIELD } else { 0 });
    }
    w.finish(false)
}

/// An empty cell style of a table content's column (3), row (2), cell (1)
/// or the whole table (4).
fn no_cell_style(w: &mut ObjectWriter, kind: i32) {
    w.data.bl(kind).bs(0);
}

/// The table's content (R2010 on), as the specification lays it out: two
/// columns 20 and 30 wide, two rows 8 high of cells each holding its text
/// as a value (a string's bytes), the last cell a field, no overrides of
/// the cells' styles, no merged ranges, the style `Parts list`; then the
/// direction along x, no break data and one row range from the table's
/// place.
fn table_content(w: &mut ObjectWriter) {
    w.h(5, TABLE_BLOCK);
    w.data.rc(0);
    w.h(5, 0);
    w.data.bl(0);
    if w.v == Version::R2010 {
        w.data.bit(true);
    } else {
        w.data.bl(0);
    }
    w.text("");
    w.text("");
    w.data.bl(2);
    for width in [20.0, 30.0] {
        w.text("");
        w.data.bl(0).bl(0);
        no_cell_style(w, 3);
        w.data.bl(0).bd(width);
    }
    w.data.bl(2);
    for row in [["A1", "B1"], ["A2", "B2"]] {
        w.data.bl(2);
        for text in row {
            w.data.bl(0);
            w.text("");
            w.data.bl(0).bl(0).bl(0).bl(1);
            if text == "B2" {
                w.data.bl(2);
                w.h(5, CELL_FIELD);
            } else {
                let bytes = utf16z(text);
                w.data.bl(1).bl(0).bl(4).bl(bytes.len() as i32);
                w.data.bytes(&bytes).bl(0);
                w.text("");
                w.text(text);
            }
            w.data.bl(0).bs(0);
            no_cell_style(w, 1);
            w.data.bl(0).bl(0);
        }
        w.data.bl(0).bl(0);
        no_cell_style(w, 2);
        w.data.bl(0).bd(8.0);
    }
    w.data.bl(0);
    no_cell_style(w, 4);
    w.data.bl(0);
    w.h(5, TABLE_STYLE);
    w.data.bs(38).bd3([1.0, 0.0, 0.0]).bl(0);
    w.data.bl(1).bd3([0.0, -40.0, 0.0]).bl(0).bl(1);
}

/// The table style `Parts list`: margins 1.5, its rows' texts in
/// `Standard` 4.5, 6 and 4.5 high (data, title, header); from R2010 as
/// cell styles (the table's own with the margins, then the title's, the
/// header's and the data's), as R2010's drawings store them.
fn table_style(v: Version) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 506, TABLE_STYLE, false);
    object_common(&mut w, TABLE_STYLES);
    if v >= Version::R2010 {
        w.data.rc(0);
        w.text("Parts list");
        w.data.bl(0).bl(101);
        w.h(5, 0);
        cell_style(&mut w, 0.0, 0, Some(1.5));
        w.data.bl(4).bl(2);
        w.text("Table");
        w.data.bl(3);
        for (id, name, height) in [(1, "_TITLE", 6.0), (2, "_HEADER", 4.5), (3, "_DATA", 4.5)] {
            w.data.bl(id);
            cell_style(&mut w, height, STANDARD, None);
            w.data.bl(id).bl(if id == 3 { 2 } else { 1 });
            w.text(name);
        }
        return w.finish(false);
    }
    w.text("Parts list");
    w.data.bs(0).bs(0).bd(1.5).bd(1.5).bit(false).bit(false);
    for height in [4.5, 6.0, 4.5] {
        w.h(5, STANDARD);
        w.data.bd(height).bs(5);
        cmc(&mut w, 256);
        cmc(&mut w, 7);
        w.data.bit(false);
        for _ in 0..6 {
            w.data.bs(-2).bit(true);
            cmc(&mut w, 0);
        }
        if v >= Version::R2007 {
            w.data.bl(0).bl(0);
            w.text("");
        }
    }
    w.finish(false)
}

/// A cell style of a table style (R2010 on): no background, its texts
/// middle center `height` high in `text_style`, ByBlock; the margins
/// given, or six borders ByBlock.
fn cell_style(w: &mut ObjectWriter, height: f64, text_style: u64, margins: Option<f64>) {
    w.data.bl(5).bs(1).bl(0).bl(0);
    // No background: the color method 0xC8.
    w.data.bs(0).bl(0xC800_0000u32 as i32).rc(0);
    w.data.bl(1);
    w.data.bl(0).bl(0).bl(512).bl(0);
    w.text("");
    w.data.bd(0.0).bd(1.0).bl(5);
    cmc(w, 0);
    w.h(5, text_style);
    w.data.bd(height);
    match margins {
        Some(m) => {
            w.data.bs(1);
            for x in [m, m, m, m, 0.0, 0.0] {
                w.data.bd(x);
            }
            w.data.bl(0);
        }
        None => {
            w.data.bs(0).bl(6);
            for edge in [1, 2, 4, 8, 16, 32] {
                w.data.bl(edge).bl(0).bl(1);
                cmc(w, 0);
                w.data.bl(-2);
                w.h(5, 0);
                w.data.bl(0).bd(0.045);
            }
        }
    }
}

/// A text's UTF-16 bytes ending in a zero, as a typed value stores a
/// string.
fn utf16z(text: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.extend([0, 0]);
    bytes
}

/// A text field (`_text`) showing its one child, as the sample drawings'
/// texts and table cells hold one (mitcad#5155): its code
/// `%<\_FldIdx 0>%`, its child, the flags of an evaluated field, no value
/// of its own and the data set of its text's checksum.
fn text_field(v: Version, handle: u64, owner: u64, child: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 507, handle, false);
    object_common(&mut w, owner);
    w.text("_text");
    w.text("%<\\_FldIdx 0>%");
    w.data.bl(1);
    w.h(3, child);
    w.data.bl(0);
    w.data.bl(63).bl(0).bl(9).bl(2).bl(0);
    w.text("");
    // Its value: none stored, no text; its value's text empty.
    w.data.bl(3).bl(0).bl(0);
    w.text("");
    w.text("");
    w.text("");
    w.data.bl(0);
    w.data.bl(1);
    w.text("ACFD_FIELDTEXT_CHECKSUM");
    w.data.bl(2).bl(2).bd(629.0).bl(0);
    w.text("");
    w.text("");
    w.finish(false)
}

/// A field of an expression (`AcExpr`): its value 378 as money, shown as
/// `$378.00`, as the sample drawings' table cells' fields.
fn expression_field(v: Version, handle: u64, owner: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 507, handle, false);
    object_common(&mut w, owner);
    w.text("AcExpr");
    w.text("\\AcExpr (G3*H3) \\f \"%lu2%ps[$,]\"");
    w.data.bl(0).bl(0);
    w.data.bl(63).bl(0).bl(59).bl(2).bl(0);
    w.text("");
    w.data.bl(4).bl(2).bd(378.0).bl(0);
    w.text("%lu2%ps[$,]");
    w.text("$378.00");
    w.text("$378.00");
    w.data.bl(7).bl(0);
    w.finish(false)
}

/// A field of a variable (`AcVar`): its value the string `Hello`, its data
/// set the variable's name, as the sample drawings' fields of variables.
fn variable_field(v: Version, handle: u64, owner: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 507, handle, false);
    object_common(&mut w, owner);
    w.text("AcVar");
    w.text("\\AcVar Title");
    w.data.bl(0).bl(0);
    w.data.bl(63).bl(0).bl(43).bl(2).bl(0);
    w.text("");
    let hello = utf16z("Hello");
    w.data.bl(4).bl(4).bl(hello.len() as i32);
    w.data.bytes(&hello).bl(0);
    w.text("");
    w.text("Hello");
    w.text("Hello");
    w.data.bl(5).bl(1);
    w.text("Variable");
    let name = utf16z("Title");
    w.data.bl(2).bl(4).bl(name.len() as i32);
    w.data.bytes(&name).bl(0);
    w.text("");
    w.text("");
    w.finish(false)
}

/// The field list: the drawing's fields and its bit (clear).
fn field_list(v: Version, fields: &[u64]) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 508, FIELD_LIST, false);
    object_common(&mut w, ROOT);
    w.data.bl(fields.len() as i32).bit(false);
    for f in fields {
        w.h(4, *f);
    }
    w.finish(false)
}

fn ellipse(v: Version, handle: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x23, handle, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    w.data
        .bd3([50.0, 0.0, 0.0])
        .bd3([5.0, 0.0, 0.0])
        .bd3([0.0, 0.0, 1.0]);
    w.data.bd(0.5).bd(0.0).bd(std::f64::consts::TAU);
    w.finish(false)
}

fn spline(v: Version, handle: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x24, handle, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    w.data.bl(1);
    if v >= Version::R2013 {
        w.data.bl(0).bl(0);
    }
    w.data
        .bl(3)
        .bit(false)
        .bit(false)
        .bit(false)
        .bd(1e-10)
        .bd(1e-10)
        .bl(8)
        .bl(4)
        .bit(false);
    for k in [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0] {
        w.data.bd(k);
    }
    for p in [[60.0, 0.0], [62.0, 4.0], [66.0, 4.0], [68.0, 0.0]] {
        w.data.bd3([p[0], p[1], 0.0]);
    }
    w.finish(false)
}

fn polyline_3d(v: Version, handle: u64, vertices: &[u64], seqend: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x10, handle, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    w.data.rc(0).rc(0);
    if v >= Version::R2004 {
        w.data.bl(vertices.len() as i32);
        for h in vertices {
            w.h(4, *h);
        }
    } else {
        w.h(4, vertices[0]);
        w.h(4, vertices[vertices.len() - 1]);
    }
    w.h(3, seqend);
    w.finish(false)
}

fn vertex_3d(v: Version, handle: u64, owner: u64, at: [f64; 3]) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x0B, handle, true);
    entity_common(&mut w, At::Owner(owner), LAYER_0, 256);
    w.data.rc(32).bd3(at);
    w.finish(false)
}

/// An entity with only its common data (a 3D solid: the 2D read leaves
/// it before its own data).
fn bare(v: Version, code: u16, handle: u64, graphics: Option<Vec<u8>>) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, code, handle, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    w.data.bl(42);
    w.graphics = graphics;
    w.finish(false)
}

/// A viewport: its center and size on the paper, the model's point it
/// centers (from its view target) and the model's height it shows, the
/// direction it looks from (toward the eye) and its view target.
fn viewport(
    v: Version,
    handle: u64,
    center: [f64; 2],
    size: [f64; 2],
    view: ([f64; 2], f64),
    direction: [f64; 3],
    target: [f64; 3],
) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x22, handle, true);
    entity_common(&mut w, At::Paper, LAYER_0, 256);
    w.data
        .bd3([center[0], center[1], 0.0])
        .bd(size[0])
        .bd(size[1]);
    if v < Version::R2000 {
        w.h(5, 0);
        return w.finish(false);
    }
    w.data
        .bd3(target)
        .bd3(direction)
        .bd(0.0)
        .bd(view.1)
        .bd(50.0)
        .bd(0.0)
        .bd(0.0)
        .bd(0.0);
    w.data.rd(view.0[0]).rd(view.0[1]);
    for _ in 0..3 {
        w.data.rd(0.0).rd(10.0);
    }
    w.data.bs(100);
    if v >= Version::R2007 {
        w.data.bs(5);
    }
    w.data.bl(0).bl(0);
    w.text("");
    w.data.rc(0).bit(false).bit(false);
    w.data
        .bd3([0.0; 3])
        .bd3([1.0, 0.0, 0.0])
        .bd3([0.0, 1.0, 0.0])
        .bd(0.0)
        .bs(0);
    if v >= Version::R2004 {
        w.data.bs(0);
    }
    w.h(5, 0);
    if v == Version::R2000 {
        w.h(5, 0);
    }
    w.h(5, 0);
    w.h(5, 0);
    w.finish(false)
}

fn dictionary(v: Version, handle: u64, owner: u64, entries: &[(&str, u64)]) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x2A, handle, false);
    object_common(&mut w, owner);
    w.data.bl(entries.len() as i32);
    if v == Version::R14 {
        w.data.rc(0);
    }
    if v >= Version::R2000 {
        w.data.bs(1).rc(0);
    }
    for (name, _) in entries {
        w.text(name);
    }
    for (_, h) in entries {
        w.h(2, *h);
    }
    w.finish(false)
}

fn layout(v: Version, handle: u64, name: &str, tab: i16, block: u64, viewport: u64) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x52, handle, false);
    object_common(&mut w, LAYOUTS);
    w.text("");
    w.text("none_device");
    w.data
        .bs(0)
        .bd(7.5)
        .bd(20.0)
        .bd(7.5)
        .bd(20.0)
        .bd(297.0)
        .bd(210.0);
    w.text("ISO_A4_(297.00_x_210.00_MM)");
    w.data.bd(0.0).bd(0.0).bs(1).bs(0).bs(5);
    w.data.bd(0.0).bd(0.0).bd(0.0).bd(0.0);
    if v <= Version::R2000 {
        w.text("");
    }
    w.data.bd(1.0).bd(1.0);
    w.text("");
    w.data.bs(16).bd(1.0).bd(0.0).bd(0.0);
    if v >= Version::R2004 {
        w.data.bs(0).bs(2).bs(300);
    }
    w.text(name);
    w.data.bs(tab).bs(1).bd3([0.0; 3]);
    w.data.rd(0.0).rd(0.0).rd(297.0).rd(210.0);
    w.data
        .bd3([0.0; 3])
        .bd3([1.0, 0.0, 0.0])
        .bd3([0.0, 1.0, 0.0])
        .bd(0.0)
        .bs(0);
    w.data.bd3([0.0; 3]).bd3([297.0, 210.0, 0.0]);
    if v >= Version::R2004 {
        // The count of its viewports, a BL as files have it (the reader's
        // `layout`).
        w.data.bl(0);
        w.h(5, 0);
    }
    if v >= Version::R2007 {
        w.h(5, 0);
    }
    w.h(4, block);
    w.h(5, viewport);
    w.h(5, 0);
    w.h(5, 0);
    w.finish(false)
}

fn group(v: Version, handle: u64, members: &[u64]) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x48, handle, false);
    object_common(&mut w, GROUPS);
    w.text("The line and the circle");
    w.data.bs(0).bs(1).bl(members.len() as i32);
    for m in members {
        w.h(5, *m);
    }
    w.finish(false)
}

/// Extended data of the application `MITCADTEST`: the string `hello`
/// and the integer 7.
fn xdata(v: Version) -> Vec<u8> {
    let mut b = vec![0u8];
    if v >= Version::R2007 {
        b.extend_from_slice(&5u16.to_le_bytes());
        for c in "hello".encode_utf16() {
            b.extend_from_slice(&c.to_le_bytes());
        }
    } else {
        b.push(5);
        b.extend_from_slice(&30u16.to_le_bytes());
        b.extend_from_slice(b"hello");
    }
    b.push(70);
    b.extend_from_slice(&7u16.to_le_bytes());
    b
}

/// The drawing in the version `v`.
pub fn drawing(v: Version) -> Vec<u8> {
    drawing_with(v, "MITCADDATA")
}

/// The drawing in the version `v`, its object of class 501 of the DXF
/// name `data` ([`classes_with`]).
pub fn drawing_with(v: Version, data: &str) -> Vec<u8> {
    build(v, data, [0.0, 0.0, 1.0], [0.0; 3], false, None)
}

/// The drawing in the version `v` (R2000 on), its layout's viewport onto
/// the model space looking at it from `direction` (toward the eye): a
/// mixed drawing of 3D and 2D content whose layout shows the model in 3D
/// (mitcad#4752).
pub fn drawing_viewed_from(v: Version, direction: [f64; 3]) -> Vec<u8> {
    build(v, "MITCADDATA", direction, [0.0; 3], false, None)
}

/// The drawing in the version `v` (R2000 on), its layout's viewport seen
/// from above with the view target `target` (mitcad#6841): it shows the
/// model 120 wide and 80 high about the point 40,20 from the target.
pub fn drawing_with_view_target(v: Version, target: [f64; 3]) -> Vec<u8> {
    build(v, "MITCADDATA", [0.0, 0.0, 1.0], target, false, None)
}

/// The drawing in the version `v` with a view table (mitcad#5226): the
/// model space's view `Detail` (its middle 30,20 in display coordinates
/// from its target 10,0, 40 high and 60 wide, turned 30 degrees, from R2000
/// with a UCS saved, its origin 5,5 and its x axis along 1,1) and the paper
/// space's view `Title` (its middle 200,40, 50 high and 80 wide).
pub fn drawing_with_views(v: Version) -> Vec<u8> {
    build(v, "MITCADDATA", [0.0, 0.0, 1.0], [0.0; 3], true, None)
}

/// The drawing in the version `v` with 3D entities beside its 2D content,
/// but for the table (mitcad#6601), the solid's body ([`solid_body`]) in
/// the entity up to R2010 and in the data storage from R2013 on; `lost`:
/// not there, though the entity says so (R2013 on).
pub fn drawing_with_bodies(v: Version, lost: bool) -> Vec<u8> {
    build(
        v,
        "MITCADDATA",
        [0.0, 0.0, 1.0],
        [0.0; 3],
        false,
        Some(lost),
    )
}

/// The solid's body in the binary form: its magic, bytes of every value
/// and its end marker (what a modeller reads in them is not the file's
/// matter).
pub fn solid_body() -> Vec<u8> {
    let mut body = b"ASM BinaryFile4".to_vec();
    body.extend((0..1000u32).map(|k| (k * 11 % 256) as u8));
    body.extend_from_slice(b"\x0e\x03End\x0e\x02of\x0e\x03ASM\x0d\x04data");
    body
}

/// The 3D entities of [`drawing_with_bodies`].
fn bodies(v: Version, o: &mut BTreeMap<u64, Vec<u8>>) {
    let mut w = ObjectWriter::new(v, 0x26, SOLID, true);
    let stored = v >= Version::R2013;
    let xdic = Some(SOLID_XDIC);
    entity_common_stored(&mut w, At::Model, LAYER_WALLS, 3, xdic, stored);
    if stored {
        w.data.bit(true);
    } else {
        w.data.bit(false).bit(false).bs(2).bytes(&solid_body());
    }
    // No wireframe or silhouettes.
    w.data.bit(false).bl(0);
    if v >= Version::R2007 {
        w.data.bl(0);
        w.h(5, 0);
    }
    o.insert(SOLID, w.finish(stored));
    o.insert(SOLID_XDIC, dictionary(v, SOLID_XDIC, SOLID, &[]));
    let mut w = ObjectWriter::new(v, 0x1C, FACE, true);
    entity_common(&mut w, At::Owner(BOLT), LAYER_0, 256);
    for p in [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 2.0], [0.0, 1.0, 2.0]] {
        w.data.bd3(p);
    }
    o.insert(FACE, w.finish(false));
    let [vertex, face, end] = MESH_PARTS;
    let mut w = ObjectWriter::new(v, 0x1D, MESH, true);
    entity_common(&mut w, At::Model, LAYER_0, 256);
    w.data.bs(1).bs(1);
    if v >= Version::R2004 {
        w.data.bl(2);
        w.h(3, vertex);
        w.h(3, face);
    } else {
        w.h(4, vertex);
        w.h(4, face);
    }
    w.h(3, end);
    o.insert(MESH, w.finish(false));
    let mut w = ObjectWriter::new(v, 0x0D, vertex, true);
    entity_common(&mut w, At::Owner(MESH), LAYER_0, 256);
    w.data.rc(192).bd3([1.0, 2.0, 3.0]);
    o.insert(vertex, w.finish(false));
    let mut w = ObjectWriter::new(v, 0x0E, face, true);
    entity_common(&mut w, At::Owner(MESH), LAYER_0, 256);
    w.data.bs(1).bs(1).bs(1).bs(0);
    o.insert(face, w.finish(false));
    o.insert(end, seqend(v, end, MESH));
}

/// A view record of the view table.
fn view_record(v: Version, handle: u64, name: &str, paper: bool) -> Vec<u8> {
    let mut w = ObjectWriter::new(v, 0x3D, handle, false);
    object_common(&mut w, VIEW_CONTROL);
    entry(&mut w, name);
    let (height, width, center, target, twist) = if paper {
        (50.0, 80.0, [200.0, 40.0], [0.0; 3], 0.0)
    } else {
        (
            40.0,
            60.0,
            [30.0, 20.0],
            [10.0, 0.0, 0.0],
            30f64.to_radians(),
        )
    };
    w.data.bd(height).bd(width).rd(center[0]).rd(center[1]);
    w.data.bd3(target).bd3([0.0, 0.0, 1.0]).bd(twist);
    // Lens, front and back clipping, the mode's four bits.
    w.data.bd(50.0).bd(0.0).bd(0.0).bits(0, 4);
    if v >= Version::R2000 {
        w.data.rc(0);
    }
    if v >= Version::R2007 {
        // Default lights, their kind, brightness, contrast, ambient color.
        w.data.bit(true).rc(1).bd(0.0).bd(0.0);
        cmc(&mut w, 250);
    }
    w.data.bit(paper);
    let ucs = !paper && v >= Version::R2000;
    if v >= Version::R2000 {
        w.data.bit(ucs);
        if ucs {
            let s = std::f64::consts::FRAC_1_SQRT_2;
            w.data
                .bd3([5.0, 5.0, 0.0])
                .bd3([s, s, 0.0])
                .bd3([-s, s, 0.0])
                .bd(0.0)
                .bs(0);
        }
    }
    if v >= Version::R2007 {
        w.data.bit(false);
    }
    w.h(5, 0);
    if v >= Version::R2007 {
        w.h(4, 0);
        w.h(5, 0);
        w.h(3, 0);
    }
    if ucs {
        w.h(5, 0);
        w.h(5, 0);
    }
    if v >= Version::R2007 {
        w.h(4, 0);
    }
    w.finish(false)
}

/// The drawing's file; `with_bodies`: with the 3D entities of
/// [`drawing_with_bodies`] instead of the table, and whether the solid's
/// body is lost.
fn build(
    v: Version,
    data: &str,
    looking_from: [f64; 3],
    target: [f64; 3],
    views: bool,
    with_bodies: Option<bool>,
) -> Vec<u8> {
    let mut o: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
    if views {
        o.insert(
            VIEW_CONTROL,
            control(v, 0x3C, VIEW_CONTROL, &[VIEW_MODEL, VIEW_PAPER]),
        );
        o.insert(VIEW_MODEL, view_record(v, VIEW_MODEL, "Detail", false));
        o.insert(VIEW_PAPER, view_record(v, VIEW_PAPER, "Title", true));
    }
    let with_table = with_bodies.is_none();
    let model: Vec<u64> = (0x30..=0x45)
        .filter(|h| with_table || *h != TABLE)
        .collect();
    let mut records = vec![MODEL, PAPER, BOLT];
    if with_table {
        records.push(TABLE_BLOCK);
    }
    o.insert(BLOCK_CONTROL, control(v, 0x30, BLOCK_CONTROL, &records));
    o.insert(
        DIMSTYLE_CONTROL,
        control(v, 0x44, DIMSTYLE_CONTROL, &[ISO25]),
    );
    o.insert(ISO25, dimstyle(v));
    o.insert(
        LAYER_CONTROL,
        control(v, 0x32, LAYER_CONTROL, &[LAYER_0, LAYER_WALLS]),
    );
    o.insert(STYLE_CONTROL, control(v, 0x34, STYLE_CONTROL, &[STANDARD]));
    o.insert(
        LTYPE_CONTROL,
        control(v, 0x38, LTYPE_CONTROL, &[CONTINUOUS, DASHED]),
    );
    o.insert(
        APPID_CONTROL,
        control(v, 0x42, APPID_CONTROL, &[ACAD, MITCADTEST]),
    );
    o.insert(LAYER_0, layer(v, LAYER_0, "0", 7, false));
    o.insert(LAYER_WALLS, layer(v, LAYER_WALLS, "Walls", -1, true));
    o.insert(STANDARD, style(v));
    o.insert(CONTINUOUS, linetype(v, CONTINUOUS, "Continuous", &[]));
    o.insert(DASHED, linetype(v, DASHED, "Dashed", &[0.5, -0.25]));
    o.insert(ACAD, appid(v, ACAD, "ACAD"));
    o.insert(MITCADTEST, appid(v, MITCADTEST, "MITCADTEST"));
    // The model space's entities: those it owns directly.
    let mut owned: Vec<u64> = model
        .iter()
        .copied()
        .filter(|h| ![0x37, 0x38, 0x3E, 0x3F, 0x40].contains(h))
        .collect();
    let mut in_bolt = vec![0x21, 0x22];
    if with_bodies.is_some() {
        bodies(v, &mut o);
        // After the line, and the mesh before it.
        owned.splice(0..1, [MESH, LINE, SOLID]);
        in_bolt.push(FACE);
    }
    o.insert(
        MODEL,
        block_record(v, MODEL, "*Model_Space", &owned, MODEL_LAYOUT, 0x1B, 0x1C),
    );
    let paper = [PAPER_VIEWPORT, MODEL_VIEWPORT, PAPER_LINE];
    o.insert(
        PAPER,
        block_record(v, PAPER, "*Paper_Space", &paper, LAYOUT1, 0x1D, 0x1E),
    );
    o.insert(BOLT, block_record(v, BOLT, "Bolt", &in_bolt, 0, 0x1F, 0x20));
    if with_table {
        o.insert(
            TABLE_BLOCK,
            block_record(v, TABLE_BLOCK, "*T1", &[TABLE_LINE], 0, 0x24, 0x25),
        );
        let w = line(
            v,
            TABLE_LINE,
            At::Owner(TABLE_BLOCK),
            LAYER_0,
            [0.0, -40.0, 0.0],
            [50.0, -40.0, 0.0],
        );
        o.insert(TABLE_LINE, w.finish(false));
        o.insert(TABLE, table(v));
    }
    for (record, begin, name) in [
        (MODEL, 0x1B, "*Model_Space"),
        (PAPER, 0x1D, "*Paper_Space"),
        (BOLT, 0x1F, "Bolt"),
        (TABLE_BLOCK, 0x24, "*T1"),
    ] {
        if !records.contains(&record) {
            continue;
        }
        o.insert(begin, block_end(v, 4, begin, record, name));
        o.insert(begin + 1, block_end(v, 5, begin + 1, record, name));
    }
    o.insert(0x21, circle(v, 0x21, At::Owner(BOLT), [0.0; 3], 2.0, None));
    o.insert(0x22, attribute(v, 3, 0x22, At::Owner(BOLT), "M6"));
    let mut w = line(v, LINE, At::Model, LAYER_WALLS, [0.0; 3], [10.0, 0.0, 0.0]);
    w.eed.push((MITCADTEST, xdata(v)));
    o.insert(LINE, w.finish(false));
    o.insert(
        CIRCLE,
        circle(v, CIRCLE, At::Model, [5.0, 5.0, 0.0], 2.0, None),
    );
    o.insert(
        0x32,
        circle(
            v,
            0x32,
            At::Model,
            [0.0; 3],
            3.0,
            Some((0.0, std::f64::consts::FRAC_PI_2)),
        ),
    );
    o.insert(0x33, lwpolyline(v, 0x33));
    o.insert(0x34, text(v, 0x34));
    o.insert(0x35, mtext(v, 0x35));
    o.insert(INSERT, insert(v, INSERT, 0x37, 0x38));
    o.insert(0x37, attribute(v, 2, 0x37, At::Owner(INSERT), "M8"));
    o.insert(0x38, seqend(v, 0x38, INSERT));
    o.insert(0x39, hatch(v, 0x39));
    o.insert(0x3A, dimension(v, 0x3A));
    o.insert(0x3B, ellipse(v, 0x3B));
    o.insert(0x3C, spline(v, 0x3C));
    o.insert(
        POLYLINE_3D,
        polyline_3d(v, POLYLINE_3D, &[0x3E, 0x3F], 0x40),
    );
    o.insert(0x3E, vertex_3d(v, 0x3E, POLYLINE_3D, [70.0, 0.0, 0.0]));
    o.insert(0x3F, vertex_3d(v, 0x3F, POLYLINE_3D, [80.0, 0.0, 5.0]));
    o.insert(0x40, seqend(v, 0x40, POLYLINE_3D));
    o.insert(0x41, bare(v, 0x26, 0x41, None));
    o.insert(PROXY, bare(v, 500, PROXY, Some(proxy_graphics())));
    o.insert(ARC_DIMENSION, arc_dimension(v));
    o.insert(MLEADER, mleader(v));
    o.insert(
        PAPER_VIEWPORT,
        viewport(
            v,
            PAPER_VIEWPORT,
            [148.5, 105.0],
            [297.0, 210.0],
            ([148.5, 105.0], 210.0),
            [0.0, 0.0, 1.0],
            [0.0; 3],
        ),
    );
    o.insert(
        MODEL_VIEWPORT,
        viewport(
            v,
            MODEL_VIEWPORT,
            [100.0, 100.0],
            [120.0, 80.0],
            ([40.0, 20.0], 80.0),
            looking_from,
            target,
        ),
    );
    let w = line(
        v,
        PAPER_LINE,
        At::Paper,
        LAYER_0,
        [10.0, 10.0, 0.0],
        [287.0, 10.0, 0.0],
    );
    o.insert(PAPER_LINE, w.finish(false));
    let mut named = vec![
        ("ACAD_GROUP", GROUPS),
        ("ACAD_LAYOUT", LAYOUTS),
        ("ACAD_MLEADERSTYLE", MLEADER_STYLES),
        ("ACAD_TABLESTYLE", TABLE_STYLES),
    ];
    if v >= Version::R2007 {
        named.push(("ACAD_FIELDLIST", FIELD_LIST));
    }
    o.insert(ROOT, dictionary(v, ROOT, 0, &named));
    o.insert(
        LAYOUTS,
        dictionary(
            v,
            LAYOUTS,
            ROOT,
            &[("Layout1", LAYOUT1), ("Model", MODEL_LAYOUT)],
        ),
    );
    o.insert(MODEL_LAYOUT, layout(v, MODEL_LAYOUT, "Model", 0, MODEL, 0));
    o.insert(
        LAYOUT1,
        layout(v, LAYOUT1, "Layout1", 1, PAPER, PAPER_VIEWPORT),
    );
    o.insert(GROUPS, dictionary(v, GROUPS, ROOT, &[("G1", GROUP)]));
    o.insert(GROUP, group(v, GROUP, &[LINE, CIRCLE]));
    let mut w = ObjectWriter::new(v, 501, UNKNOWN, false);
    object_common(&mut w, ROOT);
    w.data.bl(42);
    o.insert(UNKNOWN, w.finish(false));
    o.insert(
        MLEADER_STYLES,
        dictionary(v, MLEADER_STYLES, ROOT, &[("Notes", MLEADER_STYLE)]),
    );
    o.insert(MLEADER_STYLE, mleader_style(v));
    o.insert(
        TABLE_STYLES,
        dictionary(v, TABLE_STYLES, ROOT, &[("Parts list", TABLE_STYLE)]),
    );
    o.insert(TABLE_STYLE, table_style(v));
    if v >= Version::R2007 {
        o.insert(
            TEXT_XDIC,
            dictionary(v, TEXT_XDIC, 0x34, &[("ACAD_FIELD", TEXT_FIELDS)]),
        );
        o.insert(
            TEXT_FIELDS,
            dictionary(v, TEXT_FIELDS, TEXT_XDIC, &[("TEXT", TEXT_FIELD)]),
        );
        o.insert(
            TEXT_FIELD,
            text_field(v, TEXT_FIELD, TEXT_FIELDS, TEXT_FIELD_VALUE),
        );
        o.insert(
            TEXT_FIELD_VALUE,
            variable_field(v, TEXT_FIELD_VALUE, TEXT_FIELD),
        );
        let mut fields = vec![TEXT_FIELD, TEXT_FIELD_VALUE];
        if with_table {
            fields.extend([CELL_FIELD, CELL_FIELD_VALUE]);
            o.insert(
                CELL_FIELD,
                text_field(v, CELL_FIELD, TABLE, CELL_FIELD_VALUE),
            );
            o.insert(
                CELL_FIELD_VALUE,
                expression_field(v, CELL_FIELD_VALUE, CELL_FIELD),
            );
        }
        o.insert(FIELD_LIST, field_list(v, &fields));
    }
    let header = HeaderVars {
        insunits: Some(4),
        // A base point off the origin (mitcad#5192).
        insbase: Some([5.0, 6.0, 0.0]),
        extmin: Some([0.0; 3]),
        extmax: Some([100.0, 60.0, 0.0]),
        handseed: Some(0x100),
        lwdisplay: None,
        xclipframe: None,
        splinesegs: None,
        splinetype: None,
    };
    let stored = match with_bodies {
        Some(false) => vec![(SOLID, solid_body())],
        _ => Vec::new(),
    };
    container(v, &header, &classes_with(data), &o, &stored)
}

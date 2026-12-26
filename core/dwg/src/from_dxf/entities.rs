// SPDX-License-Identifier: MIT
//! The entities from their DXF groups, each in the layout
//! [`crate::to_dxf`]'s `entities`, `annotation` and `hatch` read: lines,
//! arcs, circles, points, ellipses, splines, solids and traces,
//! construction lines and rays, light, 2D and 3D polylines with their
//! vertices, block references (arrays too) with their attributes,
//! attribute definitions, texts, multiline texts, leaders, tolerances,
//! dimensions of every kind, arc length dimensions, hatches, viewports,
//! multilines, images and wipeouts; tables ([`super::table`]); from
//! R2007 on multileaders ([`super::mleader`]); regions with their bodies
//! in the entity or in the file's data storage ([`super::region`]); and
//! an entity kept as stored, written back as it was. The 3D entities are
//! left out: the reader does not decode them; so are multileaders in
//! R2000 and R2004, which have none (the drafting crate's writer gives
//! them as leaders there), a region without a body of the version's form,
//! and the kinds of [`super::refused`].

use crate::Version;
use crate::fixture::ObjectWriter;

use super::common::{cmc, color_of, entity_common, tv, xdata};
use super::{Block, Cx, Ent, Gs, Place, Rec, hex_handle};

/// Why a dimension is left out.
const UNKNOWN_DIMENSION: &str = "a dimension of an unknown kind";

/// Whether an entity is written under its handle (else it is left out, and
/// owned by nothing). Known before anything is written: its block's list,
/// its layout's viewports and the links of the entities beside it name
/// only those written (mitcad#6551).
pub(super) fn supported(cx: &Cx, rec: &Rec, handle: u64) -> bool {
    if let Some(st) = &rec.stored {
        return if cx.stored_in(st) == cx.v {
            // Its place does not tell whether its bytes read.
            let place = Some(Place::default());
            cx.stored_bytes(rec, st, handle, place).is_ok()
        } else {
            super::proxy::writes_entity(cx, rec, handle)
        };
    }
    let kind = rec.kind.as_str();
    if cx.refuses(kind) {
        return false;
    }
    if kind == "REGION" {
        // With its body in the form of the version (mitcad#4877).
        return super::region::has_body(cx, rec.handle, own(rec));
    }
    if kind == "POLYLINE" && rec.g().id(70, 0) & (16 | 64) != 0 {
        // Meshes: the 3D import's.
        return false;
    }
    if kind == "DIMENSION" && dimension_type(rec).is_none() {
        return false;
    }
    if kind == "ACAD_TABLE" {
        return super::table::written_in(cx.v)
            && super::table::supported(rec)
            && cx.type_code(kind).is_some();
    }
    let known = matches!(
        kind,
        "LINE"
            | "ARC"
            | "CIRCLE"
            | "POINT"
            | "ELLIPSE"
            | "SPLINE"
            | "SOLID"
            | "TRACE"
            | "XLINE"
            | "RAY"
            | "LWPOLYLINE"
            | "POLYLINE"
            | "INSERT"
            | "MINSERT"
            | "TEXT"
            | "ATTDEF"
            | "MTEXT"
            | "LEADER"
            | "TOLERANCE"
            | "DIMENSION"
            | "ARC_DIMENSION"
            | "HATCH"
            | "VIEWPORT"
            | "MLINE"
            | "IMAGE"
            | "WIPEOUT"
    );
    // Multileaders from R2007 on (mitcad#4877).
    let mleader = kind == "MULTILEADER" && super::mleader::written_in(cx.v);
    (known || mleader) && cx.type_code(&code_name(rec)).is_some()
}

/// The name of an entity's type: a block reference with columns or rows,
/// or with its array's subclass, is an array.
fn code_name(rec: &Rec) -> String {
    let g = rec.g();
    if rec.kind == "INSERT"
        && (g.id(70, 1) > 1
            || g.id(71, 1) > 1
            || g.0
                .iter()
                .any(|x| x.0 == 100 && x.1.trim() == "AcDbMInsertBlock"))
    {
        return "MINSERT".to_string();
    }
    rec.kind.clone()
}

/// A block's `BLOCK` and `ENDBLK` entities.
pub(super) fn block_ends(cx: &mut Cx, b: &Block, record: u64, k: usize) {
    let v = cx.v;
    let place = Place {
        mode: 0,
        owner: record,
        prev: 0,
        next: 0,
    };
    let begin = cx.handle_of(&b.begin, (3, k, 0));
    let mut w = ObjectWriter::new(v, 4, begin, true);
    entity_common(&mut w, &b.begin, place, cx);
    xdata(&mut w, &b.begin, cx);
    tv(&mut w, &b.begin.g().text(2));
    cx.put(w);
    let end = cx.handle_of(&b.end, (3, k, 1));
    let mut w = ObjectWriter::new(v, 5, end, true);
    entity_common(&mut w, &b.end, place, cx);
    xdata(&mut w, &b.end, cx);
    cx.put(w);
}

/// Writes an entity with what follows it: its attributes or vertices,
/// linked in order and owned by it, and their end.
pub(super) fn write(cx: &mut Cx, e: &Ent, handle: u64, place: Place) {
    if let Some(st) = &e.rec.stored
        && cx.stored_in(st) == cx.v
    {
        // Says itself why bytes that do not read are left out.
        cx.stored_at(&e.rec, handle, Some(place));
        return;
    }
    if !supported(cx, &e.rec, handle) {
        let why = if e.rec.stored.is_some() {
            "an entity kept as stored goes back only into a file of the version it was stored in"
        } else if super::mleader::needs_r2007(&e.rec.kind) && !super::mleader::written_in(cx.v) {
            super::mleader::BEFORE_R2007
        } else if super::table::needs_r2004(&e.rec.kind) && !super::table::written_in(cx.v) {
            super::table::BEFORE_R2004
        } else if cx.refuses(&e.rec.kind) {
            super::REFUSED
        } else if e.rec.kind == "REGION" {
            super::region::WITHOUT_BODY
        } else if e.rec.kind == "DIMENSION" && dimension_type(&e.rec).is_none() {
            UNKNOWN_DIMENSION
        } else {
            "the writer has no layout for it"
        };
        let kind = match &e.rec.stored {
            Some(st) => format!("{} (stored in {})", e.rec.kind, cx.stored_in(st).name()),
            None => e.rec.kind.clone(),
        };
        cx.leave(&kind, why);
        return;
    }
    if e.rec.stored.is_some() {
        cx.stored_at(&e.rec, handle, Some(place));
        return;
    }
    if super::belongings::names_others(e) {
        cx.places.insert(handle, place);
    }
    let key = handle as usize;
    let followers: Vec<(u64, &Rec)> = e
        .followers
        .iter()
        .enumerate()
        .filter(|(_, f)| f.stored.is_none())
        .map(|(k, f)| (cx.handle_of(f, (4, key, k)), f))
        .collect();
    let has_followers = match e.rec.kind.as_str() {
        "POLYLINE" => true,
        "INSERT" => !followers.is_empty(),
        _ => false,
    };
    let seqend = if has_followers {
        match &e.seqend {
            Some(s) => cx.handle_of(s, (5, key, 0)),
            // A new one.
            None => cx.handle_of(&Rec::default(), (5, key, 0)),
        }
    } else {
        0
    };
    let owned: Vec<u64> = followers.iter().map(|f| f.0).collect();
    one(cx, &e.rec, handle, place, &owned, seqend);
    if !has_followers {
        return;
    }
    // A 3D polyline's vertices are 3D ones.
    let three_d = e.rec.kind == "POLYLINE" && e.rec.g().id(70, 0) & 8 != 0;
    for (n, (h, f)) in followers.iter().enumerate() {
        let place = Place {
            mode: 0,
            owner: handle,
            prev: if n == 0 { 0 } else { owned[n - 1] },
            next: owned.get(n + 1).copied().unwrap_or(0),
        };
        match f.kind.as_str() {
            "VERTEX" => vertex(cx, f, *h, place, three_d),
            "ATTRIB" => {
                let mut w = start(cx, f, 2, *h, place);
                attrib(cx, &mut w, f, false);
                cx.put(w);
            }
            _ => cx.leave(&f.kind, "it does not follow its kind of entity"),
        }
    }
    let end = e.seqend.clone().unwrap_or_else(|| Rec {
        kind: "SEQEND".to_string(),
        body: vec![(100, "AcDbEntity".to_string()), (8, layer_name(&e.rec))],
        ..Rec::default()
    });
    let place = Place {
        mode: 0,
        owner: handle,
        prev: 0,
        next: 0,
    };
    let w = start(cx, &end, 6, seqend, place);
    cx.put(w);
}

fn layer_name(rec: &Rec) -> String {
    rec.g().sub("AcDbEntity").s(8).unwrap_or("0").to_string()
}

/// An entity's writer with its common data and extended data written.
fn start(cx: &mut Cx, rec: &Rec, code: u16, handle: u64, place: Place) -> ObjectWriter {
    let mut w = ObjectWriter::new(cx.v, code, handle, true);
    entity_common(&mut w, rec, place, cx);
    xdata(&mut w, rec, cx);
    w
}

/// The entity's own subclass groups (from its first subclass after
/// `AcDbEntity`, to the end).
fn own(rec: &Rec) -> Gs<'_> {
    let body = &rec.body;
    let entity = body
        .iter()
        .position(|g| g.0 == 100 && g.1.trim().eq_ignore_ascii_case("AcDbEntity"))
        .map_or(0, |p| p + 1);
    let next = body[entity..]
        .iter()
        .position(|g| g.0 == 100)
        .map_or(body.len(), |p| entity + p);
    Gs(&body[next..])
}

fn style(cx: &Cx, table: &str, name: Option<&str>, default: &str) -> u64 {
    match name.map(|n| cx.name(table, n)) {
        Some(h) if h != 0 => h,
        _ => cx.name(table, default),
    }
}

fn one(cx: &mut Cx, rec: &Rec, handle: u64, place: Place, owned: &[u64], seqend: u64) {
    let name = code_name(rec);
    let Some(code) = cx.type_code(&name) else {
        cx.leave(&rec.kind, "no type for it");
        return;
    };
    let mut w = start(cx, rec, code, handle, place);
    let g = own(rec);
    let v = cx.v;
    match name.as_str() {
        "LINE" => {
            let a = g.p3(10);
            let b = g.p3(11);
            let d = &mut w.data;
            let flat = a[2] == 0.0 && b[2] == 0.0;
            d.bit(flat);
            d.rd(a[0]).dd(b[0], a[0]).rd(a[1]).dd(b[1], a[1]);
            if !flat {
                d.rd(a[2]).dd(b[2], a[2]);
            }
            d.bt(g.fd(39, 0.0)).be(g.extrusion());
        }
        "CIRCLE" | "ARC" => {
            let c = g.sub("AcDbCircle");
            let c = if c.0.is_empty() { g } else { c };
            w.data
                .bd3(c.p3(10))
                .bd(c.fd(40, 0.0))
                .bt(c.fd(39, 0.0))
                .be(c.extrusion());
            if name == "ARC" {
                let a = g.sub("AcDbArc");
                let a = if a.0.is_empty() { g } else { a };
                w.data.bd(a.deg(50)).bd(a.deg(51));
            }
        }
        "POINT" => {
            w.data
                .bd3(g.p3(10))
                .bt(g.fd(39, 0.0))
                .be(g.extrusion())
                .bd(g.deg(50));
        }
        "ELLIPSE" => {
            w.data
                .bd3(g.p3(10))
                .bd3(g.p3(11))
                .bd3(g.extrusion())
                .bd(g.fd(40, 1.0))
                .bd(g.fd(41, 0.0))
                .bd(g.fd(42, std::f64::consts::TAU));
        }
        "SOLID" | "TRACE" => {
            let corners: Vec<[f64; 3]> = (10..14).map(|c| g.p3(c)).collect();
            w.data.bt(g.fd(39, 0.0)).bd(corners[0][2]);
            for c in &corners {
                w.data.rd(c[0]).rd(c[1]);
            }
            w.data.be(g.extrusion());
        }
        "XLINE" | "RAY" => {
            w.data.bd3(g.p3(10)).bd3(g.p3(11));
        }
        "SPLINE" => spline(&mut w, g),
        "LWPOLYLINE" => lwpolyline(&mut w, g),
        "POLYLINE" => {
            if g.id(70, 0) & 8 != 0 {
                w.type_code = 0x10;
                w.data.rc(g.id(75, 0) as u8).rc((g.id(70, 0) & 1) as u8);
            } else {
                w.type_code = 0x0F;
                w.data
                    .bs(g.id(70, 0) as i16)
                    .bs(g.id(75, 0) as i16)
                    .bd(g.fd(40, 0.0))
                    .bd(g.fd(41, 0.0))
                    .bt(g.fd(39, 0.0))
                    .bd(g.p3(10)[2])
                    .be(g.extrusion());
            }
            if v >= Version::R2004 {
                w.data.bl(owned.len() as i32);
            }
            owned_handles(&mut w, owned, seqend);
        }
        "INSERT" | "MINSERT" => {
            let scale = [g.fd(41, 1.0), g.fd(42, 1.0), g.fd(43, 1.0)];
            w.data.bd3(g.p3(10));
            let [x, y, z] = scale;
            if scale == [1.0; 3] {
                w.data.bb(3);
            } else if x == 1.0 {
                w.data.bb(1).dd(y, 1.0).dd(z, 1.0);
            } else if y == x && z == x {
                w.data.bb(2).rd(x);
            } else {
                w.data.bb(0).rd(x).dd(y, x).dd(z, x);
            }
            w.data.bd(g.deg(50)).bd3(g.extrusion());
            let attribs = !owned.is_empty();
            w.data.bit(attribs);
            if v >= Version::R2004 && attribs {
                w.data.bl(owned.len() as i32);
            }
            if name == "MINSERT" {
                w.data
                    .bs(g.id(70, 1) as i16)
                    .bs(g.id(71, 1) as i16)
                    .bd(g.fd(44, 0.0))
                    .bd(g.fd(45, 0.0));
            }
            let block = cx.name("BLOCK_RECORD", g.s(2).unwrap_or_default());
            w.h(5, block);
            if attribs {
                owned_handles(&mut w, owned, seqend);
            }
        }
        "TEXT" => {
            text_data(&mut w, g);
            let st = style(cx, "STYLE", g.s(7), "Standard");
            w.h(5, st);
        }
        "ATTDEF" => attrib(cx, &mut w, rec, true),
        "MTEXT" => mtext(cx, &mut w, g),
        "LEADER" => {
            w.data.bit(false);
            w.data.bs(g.id(73, 3) as i16).bs(g.id(72, 0) as i16);
            let points = g.points(10, true);
            w.data.bl(points.len() as i32);
            for p in &points {
                w.data.bd3(*p);
            }
            // The plane's origin: the first point, as the specification
            // has it by default.
            let hook = g.id(74, 0) != 0;
            w.data
                .bd3(points.first().copied().unwrap_or([0.0; 3]))
                .bd3(g.extrusion())
                .bd3(g.p3_or(211, [1.0, 0.0, 0.0]))
                .bd3(g.p3(212))
                .bd3(g.p3(213))
                .bd(g.fd(40, 0.0))
                .bd(g.fd(41, 0.0))
                .bit(hook)
                .bit(g.id(71, 1) != 0);
            // From R2000 a short and two bits the specification names
            // unknown (mitcad#4877: left out, a strict reader found the
            // leader's data short): 0, the hook line's side again, 0.
            w.data.bs(0).bit(hook).bit(false);
            w.h(5, g.h(340));
            let st = style(cx, "DIMSTYLE", g.s(3), "Standard");
            w.h(5, st);
        }
        "TOLERANCE" => {
            w.data
                .bd3(g.p3(10))
                .bd3(g.p3_or(11, [1.0, 0.0, 0.0]))
                .bd3(g.extrusion());
            tv(&mut w, &g.text(1));
            let st = style(cx, "DIMSTYLE", g.s(3), "Standard");
            w.h(5, st);
        }
        "DIMENSION" => {
            if !dimension(cx, &mut w, rec) {
                cx.leave("DIMENSION", UNKNOWN_DIMENSION);
                return;
            }
        }
        "ARC_DIMENSION" => {
            let all = rec.g();
            dim_common(&mut w, all);
            let d = all.sub("AcDbDimension");
            let a = all.sub("AcDbArcDimension");
            w.data
                .bd3(d.p3(10))
                .bd3(a.p3(13))
                .bd3(a.p3(14))
                .bd3(a.p3(15))
                .bit(a.id(70, 0) != 0)
                .bd(a.fd(40, 0.0))
                .bd(a.fd(41, 0.0))
                .bit(a.id(71, 0) != 0)
                .bd3(a.p3(16))
                .bd3(a.p3(17));
            dim_handles(cx, &mut w, d);
        }
        "HATCH" => hatch(cx, &mut w, g),
        "VIEWPORT" => viewport(cx, &mut w, g),
        "MLINE" => mline(cx, &mut w, g),
        "MULTILEADER" => super::mleader::mleader(cx, &mut w, rec.g()),
        "IMAGE" | "WIPEOUT" => {
            let points = g.points(14, false);
            let clip_type = g.id(71, 1);
            let d = &mut w.data;
            d.bl(g.id(90, 0) as i32)
                .bd3(g.p3(10))
                .bd3(g.p3(11))
                .bd3(g.p3(12))
                .rd(g.fd(13, 0.0))
                .rd(g.fd(23, 0.0))
                .bs(g.id(70, 7) as i16)
                .bit(g.id(280, 0) != 0)
                .rc(g.id(281, 50) as u8)
                .rc(g.id(282, 50) as u8)
                .rc(g.id(283, 0) as u8);
            if v >= Version::R2010 {
                d.bit(g.id(290, 0) != 0);
            }
            d.bs(clip_type as i16);
            if clip_type == 1 {
                for k in 0..2 {
                    let p = points.get(k).copied().unwrap_or([0.0; 3]);
                    d.rd(p[0]).rd(p[1]);
                }
            } else {
                d.bl(points.len() as i32);
                for p in &points {
                    d.rd(p[0]).rd(p[1]);
                }
            }
            w.h(5, g.h(340));
            // Its definition's reactor (an object written when it was kept
            // as stored).
            w.h(3, g.h(360));
        }
        "ACAD_TABLE" => super::table::table(cx, &mut w, rec),
        "REGION" => {
            if !super::region::write(cx, &mut w, g) {
                cx.leave("REGION", super::region::WITHOUT_BODY);
                return;
            }
        }
        _ => {
            cx.leave(&rec.kind, "the writer has no layout for it");
            return;
        }
    }
    cx.put(w);
}

/// What an entity owns: its list (R2004 on) or its first and last
/// (before), then its end.
fn owned_handles(w: &mut ObjectWriter, owned: &[u64], seqend: u64) {
    if w.v >= Version::R2004 {
        for h in owned {
            w.h(3, *h);
        }
    } else {
        w.h(4, owned.first().copied().unwrap_or(0));
        w.h(4, owned.last().copied().unwrap_or(0));
    }
    w.h(3, seqend);
}

fn vertex(cx: &mut Cx, f: &Rec, handle: u64, place: Place, three_d: bool) {
    let g = f.g();
    let flags = g.id(70, 0);
    if three_d {
        let mut w = start(cx, f, 0x0B, handle, place);
        w.data.rc((flags | 32) as u8).bd3(g.p3(10));
        cx.put(w);
        return;
    }
    let mut w = start(cx, f, 0x0A, handle, place);
    let start_width = g.fd(40, 0.0);
    let end_width = g.fd(41, 0.0);
    w.data.rc(flags as u8).bd3(g.p3(10));
    if start_width == end_width && start_width != 0.0 {
        w.data.bd(-start_width.abs());
    } else {
        w.data.bd(start_width).bd(end_width);
    }
    w.data.bd(g.fd(42, 0.0));
    if cx.v >= Version::R2010 {
        w.data.bl(0);
    }
    w.data.bd(g.deg(50));
    cx.put(w);
}

fn spline(w: &mut ObjectWriter, all: Gs) {
    let g = all.sub("AcDbSpline");
    let g = if g.0.is_empty() { all } else { g };
    let controls = g.points(10, true);
    let fit = g.points(11, true);
    let flags = g.id(70, 8);
    let by_fit = controls.is_empty() && !fit.is_empty();
    let scenario = if by_fit { 2 } else { 1 };
    w.data.bl(scenario);
    if w.v >= Version::R2013 {
        if by_fit {
            w.data.bl(1).bl(0);
        } else {
            w.data.bl(0).bl(15);
        }
    }
    w.data.bl(g.id(71, 3) as i32);
    if by_fit {
        w.data
            .bd(g.fd(44, 0.0))
            .bd3(g.p3(12))
            .bd3(g.p3(13))
            .bl(fit.len() as i32);
        for p in fit {
            w.data.bd3(p);
        }
        return;
    }
    let knots = g.allf(40);
    let weights = g.allf(41);
    let weighted = !weights.is_empty();
    w.data
        .bit(flags & 4 != 0)
        .bit(flags & 1 != 0)
        .bit(flags & 2 != 0)
        .bd(g.fd(42, 1e-10))
        .bd(g.fd(43, 1e-10))
        .bl(knots.len() as i32)
        .bl(controls.len() as i32)
        .bit(weighted);
    for k in knots {
        w.data.bd(k);
    }
    for (k, p) in controls.iter().enumerate() {
        w.data.bd3(*p);
        if weighted {
            w.data.bd(weights.get(k).copied().unwrap_or(1.0));
        }
    }
}

fn lwpolyline(w: &mut ObjectWriter, g: Gs) {
    #[derive(Default, Clone, Copy)]
    struct Vx {
        at: [f64; 2],
        widths: Option<(f64, f64)>,
        bulge: f64,
    }
    let mut vs: Vec<Vx> = Vec::new();
    let mut const_width = None;
    for (code, value) in g.0 {
        let x = value.trim().parse::<f64>().unwrap_or(0.0);
        match code {
            10 => vs.push(Vx {
                at: [x, 0.0],
                ..Vx::default()
            }),
            20 => {
                if let Some(p) = vs.last_mut() {
                    p.at[1] = x;
                }
            }
            40 | 41 => {
                if let Some(p) = vs.last_mut() {
                    let mut pw = p.widths.unwrap_or((0.0, 0.0));
                    if *code == 40 {
                        pw.0 = x;
                    } else {
                        pw.1 = x;
                    }
                    p.widths = Some(pw);
                }
            }
            42 => {
                if let Some(p) = vs.last_mut() {
                    p.bulge = x;
                }
            }
            43 => const_width = Some(x),
            _ => {}
        }
    }
    let dxf_flags = g.id(70, 0);
    let elevation = g.fd(38, 0.0);
    let thickness = g.fd(39, 0.0);
    let normal = g.extrusion();
    let bulges = vs.iter().any(|p| p.bulge != 0.0);
    let widths = vs.iter().any(|p| p.widths.is_some_and(|w| w != (0.0, 0.0)));
    let mut flags: i16 = 0;
    if const_width.is_some() {
        flags |= 4;
    }
    if elevation != 0.0 {
        flags |= 8;
    }
    if thickness != 0.0 {
        flags |= 2;
    }
    if normal != [0.0, 0.0, 1.0] {
        flags |= 1;
    }
    if bulges {
        flags |= 16;
    }
    if widths {
        flags |= 32;
    }
    if dxf_flags & 1 != 0 {
        flags |= 512;
    }
    if dxf_flags & 128 != 0 {
        flags |= 256;
    }
    let d = &mut w.data;
    d.bs(flags);
    if let Some(cw) = const_width {
        d.bd(cw);
    }
    if elevation != 0.0 {
        d.bd(elevation);
    }
    if thickness != 0.0 {
        d.bd(thickness);
    }
    if flags & 1 != 0 {
        d.bd3(normal);
    }
    d.bl(vs.len() as i32);
    if bulges {
        d.bl(vs.len() as i32);
    }
    if widths {
        d.bl(vs.len() as i32);
    }
    let mut prev = [0.0; 2];
    for (k, p) in vs.iter().enumerate() {
        if k == 0 {
            d.rd(p.at[0]).rd(p.at[1]);
        } else {
            d.dd(p.at[0], prev[0]).dd(p.at[1], prev[1]);
        }
        prev = p.at;
    }
    if bulges {
        for p in &vs {
            d.bd(p.bulge);
        }
    }
    if widths {
        for p in &vs {
            let (s, e) = p.widths.unwrap_or((0.0, 0.0));
            d.bd(s).bd(e);
        }
    }
}

/// A single-line text's own data (R2000 on: the bits of what is left at
/// its default first).
fn text_data(w: &mut ObjectWriter, g: Gs) {
    let t = g.sub("AcDbText");
    let t = if t.0.is_empty() { g } else { t };
    let at = t.p3(10);
    let align = t.has(11).then(|| t.p3(11));
    let oblique = t.deg(51);
    let rotation = t.deg(50);
    let width = t.fd(41, 1.0);
    let generation = t.id(71, 0) as i16;
    let halign = t.id(72, 0) as i16;
    // The vertical alignment: TEXT's in its second subclass (73), an
    // attribute's in its own (74).
    let valign = g
        .after("AcDbText")
        .after("AcDbText")
        .i(73)
        .or_else(|| g.sub("AcDbAttribute").i(74))
        .or_else(|| g.sub("AcDbAttributeDefinition").i(74))
        .unwrap_or(0) as i16;
    let mut flags: u8 = 0;
    if at[2] == 0.0 {
        flags |= 0x01;
    }
    if align.is_none() {
        flags |= 0x02;
    }
    if oblique == 0.0 {
        flags |= 0x04;
    }
    if rotation == 0.0 {
        flags |= 0x08;
    }
    if width == 1.0 {
        flags |= 0x10;
    }
    if generation == 0 {
        flags |= 0x20;
    }
    if halign == 0 {
        flags |= 0x40;
    }
    if valign == 0 {
        flags |= 0x80;
    }
    let d = &mut w.data;
    d.rc(flags);
    if flags & 0x01 == 0 {
        d.rd(at[2]);
    }
    d.rd(at[0]).rd(at[1]);
    if let Some(a) = align {
        d.dd(a[0], at[0]).dd(a[1], at[1]);
    }
    d.be(t.extrusion()).bt(t.fd(39, 0.0));
    if flags & 0x04 == 0 {
        d.rd(oblique);
    }
    if flags & 0x08 == 0 {
        d.rd(rotation);
    }
    d.rd(t.fd(40, 2.5));
    if flags & 0x10 == 0 {
        d.rd(width);
    }
    tv(w, &t.text(1));
    let d = &mut w.data;
    if flags & 0x20 == 0 {
        d.bs(generation);
    }
    if flags & 0x40 == 0 {
        d.bs(halign);
    }
    if flags & 0x80 == 0 {
        d.bs(valign);
    }
}

/// An attribute or its definition: its text, then its own data.
fn attrib(cx: &mut Cx, w: &mut ObjectWriter, rec: &Rec, definition: bool) {
    let all = rec.g();
    let a = all.sub(if definition {
        "AcDbAttributeDefinition"
    } else {
        "AcDbAttribute"
    });
    let a = if a.0.is_empty() {
        // An attribute definition's groups after its text's.
        all.after("AcDbText")
    } else {
        a
    };
    text_data(w, all);
    let v = w.v;
    let marks = a.all(280);
    let version = marks
        .first()
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(0);
    let lock = marks.get(1).is_some_and(|s| s.trim() != "0");
    if v >= Version::R2010 {
        w.data.rc(version);
    }
    if v >= Version::R2018 {
        // A single-line attribute.
        w.data.rc(1);
    }
    tv(w, &a.text(2));
    w.data.bs(a.id(73, 0) as i16).rc(a.id(70, 0) as u8);
    if v >= Version::R2007 {
        w.data.bit(lock);
    }
    if definition {
        if v >= Version::R2010 {
            w.data.rc(version);
        }
        tv(w, &a.text(3));
    }
    let st = style(cx, "STYLE", all.sub("AcDbText").s(7), "Standard");
    w.h(5, st);
}

fn mtext(cx: &mut Cx, w: &mut ObjectWriter, g: Gs) {
    let v = w.v;
    // R2018's embedded object (a text's columns after `101`, mitcad#5222)
    // reuses the text's codes (10, 11, 40 to 46, 71 to 74): the text's own
    // groups are those before it, the object's those after it.
    let at = g.0.iter().position(|p| p.0 == 101);
    let embedded = at.map(|at| Gs(&g.0[at + 1..]));
    let g = Gs(at.map_or(g.0, |at| &g.0[..at]));
    // The text: its chunks (3) then its end (1).
    let mut value: String = g.all(3).concat();
    value.push_str(g.s(1).unwrap_or_default());
    let d = &mut w.data;
    d.bd3(g.p3(10))
        .bd3(g.extrusion())
        .bd3(g.p3_or(11, [1.0, 0.0, 0.0]));
    if v >= Version::R2007 {
        d.bd(g.fd(46, 0.0));
    }
    d.bd(g.fd(41, 0.0))
        .bd(g.fd(40, 2.5))
        .bs(g.id(71, 1) as i16)
        .bs(g.id(72, 1) as i16)
        .bd(g.fd(43, 0.0))
        .bd(g.fd(42, 0.0));
    tv(w, &value);
    if v >= Version::R2000 {
        w.data.bs(g.id(73, 1) as i16).bd(g.fd(44, 1.0)).bit(false);
    }
    if v >= Version::R2004 {
        let flags = g.id(90, 0) as i32;
        w.data.bl(flags);
        if flags & 0x11 != 0 {
            w.data.bd(g.fd(45, 1.5));
            let (index, rgb) = color_of(g, 63, 256);
            cmc(w, index, rgb);
            w.data.bl(g.id(441, 0) as i32);
        }
    }
    if v >= Version::R2018 {
        // R2018's bit: set when the text's columns follow as its own
        // fields (mitcad#5254), clear when no fields follow. A strict
        // reader takes the file as damaged without the bit.
        let columns = embedded.filter(|e| e.id(71, 0) != 0);
        w.data.bit(columns.is_some());
        if let Some(e) = columns {
            mtext_columns(cx, w, g, e);
        }
    }
    let st = style(cx, "STYLE", g.s(7), "Standard");
    w.h(5, st);
}

/// The most column heights an R2018 text's fields take.
const MOST_COLUMNS: i64 = 10_000;

/// An R2018 multiline text's columns as the object's own fields after its
/// background (mitcad#5254), from the DXF's embedded object (`101
/// Embedded Object`): the class version (0), the default flag (70), the
/// application's handle (`ACAD`'s, in the handle stream before the
/// style's), the attachment (the text's 71), the direction (10), the
/// insertion point (11), the box's width and height (40, 41) and its
/// extents' (42, 43), then the column type (71) and, when there are
/// columns, their count (72), width (44), gutter (45), auto height (73),
/// flow reversed (74) and, for dynamic columns of manual height, each
/// column's height (46).
fn mtext_columns(cx: &Cx, w: &mut ObjectWriter, own: Gs, e: Gs) {
    let kind = e.id(71, 0);
    let auto_height = e.id(73, 0) != 0;
    let count = e.id(72, 0).clamp(0, MOST_COLUMNS);
    w.data.bs(0).bit(e.id(70, 1) != 0);
    let app = cx.name("APPID", "ACAD");
    w.h(5, app);
    w.data
        .bl(own.id(71, 1) as i32)
        .bd3(e.p3_or(10, [1.0, 0.0, 0.0]))
        .bd3(e.p3(11))
        .bd(e.fd(40, 0.0))
        .bd(e.fd(41, 0.0))
        .bd(e.fd(42, 0.0))
        .bd(e.fd(43, 0.0))
        .bs(kind as i16)
        .bl(count as i32)
        .bd(e.fd(44, 0.0))
        .bd(e.fd(45, 0.0))
        .bit(auto_height)
        .bit(e.id(74, 0) != 0);
    if kind == 2 && !auto_height {
        let heights = e.allf(46);
        for k in 0..count as usize {
            w.data.bd(heights.get(k).copied().unwrap_or(0.0));
        }
    }
}

/// The common dimension data from `AcDbDimension`'s groups.
fn dim_common(w: &mut ObjectWriter, all: Gs) {
    let v = w.v;
    let d = all.sub("AcDbDimension");
    let flags = d.id(70, 0);
    let mid = d.p3(11);
    let insertion = all.p2(12);
    if v >= Version::R2010 {
        w.data.rc(d.id(280, 0) as u8);
    }
    let mut flags1: u8 = 0;
    if flags & 128 == 0 {
        flags1 |= 1;
    }
    if flags & 32 != 0 {
        flags1 |= 2;
    }
    w.data
        .bd3(d.extrusion())
        .rd(mid[0])
        .rd(mid[1])
        .bd(mid[2])
        .rc(flags1);
    tv(w, &d.text(1));
    w.data
        .bd(d.deg(53))
        .bd(d.deg(51))
        .bd3([1.0, 1.0, 1.0])
        .bd(0.0);
    if v >= Version::R2000 {
        w.data
            .bs(d.id(71, 5) as i16)
            .bs(d.id(72, 1) as i16)
            .bd(d.fd(41, 1.0))
            .bd(d.fd(42, 0.0));
    }
    if v >= Version::R2007 {
        w.data
            .bit(false)
            .bit(d.id(74, 0) != 0)
            .bit(d.id(75, 0) != 0);
    }
    w.data.rd(insertion[0]).rd(insertion[1]);
}

fn dim_handles(cx: &Cx, w: &mut ObjectWriter, d: Gs) {
    let st = style(cx, "DIMSTYLE", d.s(3), "Standard");
    w.h(5, st);
    let block = cx.name("BLOCK_RECORD", d.s(2).unwrap_or_default());
    w.h(5, block);
}

/// A dimension's object type by its kind (DXF 70's low bits); None for a
/// kind not known.
fn dimension_type(rec: &Rec) -> Option<u16> {
    Some(match rec.g().sub("AcDbDimension").id(70, 0) & 7 {
        0 => 0x15,
        1 => 0x16,
        2 => 0x18,
        3 => 0x1A,
        4 => 0x19,
        5 => 0x17,
        6 => 0x14,
        _ => return None,
    })
}

/// A dimension by its kind; false for a kind not known.
fn dimension(cx: &mut Cx, w: &mut ObjectWriter, rec: &Rec) -> bool {
    let Some(code) = dimension_type(rec) else {
        return false;
    };
    let all = rec.g();
    let d = all.sub("AcDbDimension");
    let flags = d.id(70, 0);
    w.type_code = code;
    dim_common(w, all);
    let o = own_dimension(rec);
    let def = d.p3(10);
    let x = &mut w.data;
    match code {
        0x14 => {
            x.bd3(def)
                .bd3(o.p3(13))
                .bd3(o.p3(14))
                .rc(u8::from(flags & 64 != 0));
        }
        0x15 | 0x16 => {
            x.bd3(o.p3(13)).bd3(o.p3(14)).bd3(def).bd(o.deg(52));
            if code == 0x15 {
                x.bd(o.deg(50));
            }
        }
        0x17 => {
            x.bd3(def).bd3(o.p3(13)).bd3(o.p3(14)).bd3(o.p3(15));
        }
        0x18 => {
            let arc = o.p3(16);
            x.rd(arc[0])
                .rd(arc[1])
                .bd3(o.p3(13))
                .bd3(o.p3(14))
                .bd3(o.p3(15))
                .bd3(def);
        }
        _ => {
            x.bd3(def).bd3(o.p3(15)).bd(o.fd(40, 0.0));
        }
    }
    dim_handles(cx, w, d);
    true
}

/// A dimension's groups after its `AcDbDimension` part.
fn own_dimension(rec: &Rec) -> Gs<'_> {
    let body = &rec.body;
    let Some(start) = body
        .iter()
        .position(|g| g.0 == 100 && g.1.trim() == "AcDbDimension")
    else {
        return Gs(&[]);
    };
    let next = body[start + 1..]
        .iter()
        .position(|g| g.0 == 100)
        .map_or(body.len(), |p| start + 1 + p);
    Gs(&body[next..])
}

/// A cursor over groups read in order: a group is taken when it is the
/// next one, else its default.
struct Cur<'a> {
    g: &'a [(i32, String)],
    at: usize,
}

impl<'a> Cur<'a> {
    fn take(&mut self, code: i32) -> Option<&'a str> {
        let next = self.g.get(self.at)?;
        if next.0 == code {
            self.at += 1;
            Some(next.1.as_str())
        } else {
            None
        }
    }

    fn f(&mut self, code: i32, default: f64) -> f64 {
        self.take(code)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(default)
    }

    fn i(&mut self, code: i32, default: i64) -> i64 {
        self.take(code)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .map_or(default, |x| x as i64)
    }

    fn p2(&mut self, code: i32) -> [f64; 2] {
        [self.f(code, 0.0), self.f(code + 10, 0.0)]
    }

    fn peek(&self) -> Option<i32> {
        self.g.get(self.at).map(|g| g.0)
    }

    /// Skips to the next group of `code` (none: to the end).
    fn seek(&mut self, code: i32) {
        while let Some(c) = self.peek() {
            if c == code {
                return;
            }
            self.at += 1;
        }
    }

    /// A hatch's spline edge's fit points with its two end tangents after
    /// them, none when it has none (mitcad#6536). Their count is a 97 as
    /// the count of the path's boundary objects is, which follows the last
    /// edge: it is the spline's when a fit point (11), a tangent (12), the
    /// next edge (72) or the path's own 97 follows it, which none does
    /// after the path's.
    fn fit_data(&mut self) -> Vec<[f64; 2]> {
        let next = self.g.get(self.at + 1).map(|g| g.0);
        if self.peek() != Some(97) || !matches!(next, Some(11 | 12 | 72 | 97)) {
            return Vec::new();
        }
        self.at += 1;
        let mut out = Vec::new();
        while self.peek() == Some(11) {
            out.push(self.p2(11));
        }
        let tangents = [self.p2(12), self.p2(13)];
        if !out.is_empty() {
            out.extend(tangents);
        }
        out
    }
}

fn hatch(cx: &mut Cx, w: &mut ObjectWriter, all: Gs) {
    let v = w.v;
    let g = all.sub("AcDbHatch");
    let g = if g.0.is_empty() { all } else { g };
    if v >= Version::R2004 {
        let colors: Vec<(f64, u32)> = {
            let mut out = Vec::new();
            let mut value = None;
            for (code, s) in g.0 {
                let x = s.trim().parse::<f64>().unwrap_or(0.0);
                match code {
                    463 => value = Some(x),
                    421 => out.push((value.take().unwrap_or(0.0), x as u32 & 0xff_ffff)),
                    _ => {}
                }
            }
            out
        };
        let d = &mut w.data;
        d.bl(g.id(450, 0) as i32)
            .bl(g.id(451, 0) as i32)
            .bd(g.fd(460, 0.0))
            .bd(g.fd(461, 0.0))
            .bl(g.id(452, 0) as i32)
            .bd(g.fd(462, 0.0))
            .bl(colors.len() as i32);
        for (value, rgb) in &colors {
            d.bd(*value).bs(0).bl((0xC200_0000 | rgb) as i32).rc(0);
        }
        tv(w, &g.text(470));
    }
    let solid = g.id(70, 0) != 0;
    w.data.bd(g.p3(10)[2]).bd3(g.extrusion());
    tv(w, &g.text(2));
    w.data.bit(solid).bit(g.id(71, 0) != 0);
    // The paths, in order from the first 92.
    let mut c = Cur { g: g.0, at: 0 };
    c.seek(91);
    let paths = c.i(91, 0).max(0) as usize;
    w.data.bl(paths as i32);
    let mut sources: Vec<Vec<u64>> = Vec::with_capacity(paths.min(1024));
    let mut derived = false;
    for _ in 0..paths {
        c.seek(92);
        let flags = c.i(92, 0);
        derived |= flags & 4 != 0;
        w.data.bl(flags as i32);
        if flags & 2 == 0 {
            let n = c.i(93, 0).max(0);
            w.data.bl(n as i32);
            for _ in 0..n {
                let kind = c.i(72, 1);
                w.data.rc(kind as u8);
                let d = &mut w.data;
                match kind {
                    1 => {
                        let a = c.p2(10);
                        let b = c.p2(11);
                        d.rd(a[0]).rd(a[1]).rd(b[0]).rd(b[1]);
                    }
                    2 => {
                        let a = c.p2(10);
                        d.rd(a[0])
                            .rd(a[1])
                            .bd(c.f(40, 0.0))
                            .bd(c.f(50, 0.0).to_radians())
                            .bd(c.f(51, 0.0).to_radians())
                            .bit(c.i(73, 1) != 0);
                    }
                    3 => {
                        let a = c.p2(10);
                        let b = c.p2(11);
                        d.rd(a[0])
                            .rd(a[1])
                            .rd(b[0])
                            .rd(b[1])
                            .bd(c.f(40, 1.0))
                            .bd(c.f(50, 0.0).to_radians())
                            .bd(c.f(51, 0.0).to_radians())
                            .bit(c.i(73, 1) != 0);
                    }
                    _ => {
                        let degree = c.i(94, 3);
                        let rational = c.i(73, 0) != 0;
                        let periodic = c.i(74, 0) != 0;
                        let knots = c.i(95, 0).max(0);
                        let controls = c.i(96, 0).max(0);
                        d.bl(degree as i32)
                            .bit(rational)
                            .bit(periodic)
                            .bl(knots as i32)
                            .bl(controls as i32);
                        for _ in 0..knots {
                            let k = c.f(40, 0.0);
                            w.data.bd(k);
                        }
                        for _ in 0..controls {
                            let p = c.p2(10);
                            w.data.rd(p[0]).rd(p[1]);
                            if rational {
                                let x = c.f(42, 1.0);
                                w.data.bd(x);
                            }
                        }
                        // Read past in the versions before R2010, which
                        // have no place for it.
                        let fit = c.fit_data();
                        if v >= Version::R2010 {
                            // The two tangents are not counted.
                            w.data.bl(fit.len().saturating_sub(2) as i32);
                            for p in fit {
                                w.data.rd(p[0]).rd(p[1]);
                            }
                        }
                    }
                }
            }
        } else {
            let bulges = c.i(72, 0) != 0;
            let closed = c.i(73, 1) != 0;
            let n = c.i(93, 0).max(0);
            w.data.bit(bulges).bit(closed).bl(n as i32);
            for _ in 0..n {
                let p = c.p2(10);
                w.data.rd(p[0]).rd(p[1]);
                if bulges {
                    let b = c.f(42, 0.0);
                    w.data.bd(b);
                }
            }
        }
        let n = c.i(97, 0).max(0);
        let mut list = Vec::new();
        for _ in 0..n {
            if let Some(h) = c.take(330) {
                list.push(hex_handle(h));
            }
        }
        w.data.bl(list.len() as i32);
        sources.push(list);
    }
    c.seek(75);
    let hatch_style = c.i(75, 0);
    let pattern_type = c.i(76, 1);
    w.data.bs(hatch_style as i16).bs(pattern_type as i16);
    if !solid {
        let angle = c.f(52, 0.0).to_radians();
        let scale = c.f(41, 1.0);
        let double = c.i(77, 0) != 0;
        let lines = c.i(78, 0).max(0);
        w.data.bd(angle).bd(scale).bit(double).bs(lines as i16);
        for _ in 0..lines {
            let a = c.f(53, 0.0).to_radians();
            let base = [c.f(43, 0.0), c.f(44, 0.0)];
            let offset = [c.f(45, 0.0), c.f(46, 0.0)];
            let dashes = c.i(79, 0).max(0);
            w.data
                .bd(a)
                .bd(base[0])
                .bd(base[1])
                .bd(offset[0])
                .bd(offset[1])
                .bs(dashes as i16);
            for _ in 0..dashes {
                let x = c.f(49, 0.0);
                w.data.bd(x);
            }
        }
    }
    if derived {
        let pixel = g.fd(47, 0.0);
        w.data.bd(pixel);
    }
    c.seek(98);
    let seeds = c.i(98, 0).max(0);
    w.data.bl(seeds as i32);
    for _ in 0..seeds {
        let p = c.p2(10);
        w.data.rd(p[0]).rd(p[1]);
    }
    for list in sources {
        for h in list {
            w.h(4, h);
        }
    }
    let _ = cx;
}

fn viewport(cx: &mut Cx, w: &mut ObjectWriter, g: Gs) {
    use Version::*;
    let v = w.v;
    let frozen: Vec<u64> = g
        .all(331)
        .into_iter()
        .map(hex_handle)
        .filter(|h| *h != 0)
        .collect();
    let mut flags = g.id(90, 0) as i32;
    if g.id(68, 1) == 0 {
        flags |= 0x20000;
    }
    let d = &mut w.data;
    d.bd3(g.p3(10)).bd(g.fd(40, 0.0)).bd(g.fd(41, 0.0));
    d.bd3(g.p3(17))
        .bd3(g.p3_or(16, [0.0, 0.0, 1.0]))
        .bd(g.deg(51))
        .bd(g.fd(45, g.fd(41, 1.0)))
        .bd(g.fd(42, 50.0))
        .bd(g.fd(43, 0.0))
        .bd(g.fd(44, 0.0))
        .bd(g.deg(50));
    for code in [12, 13, 14, 15] {
        let p = g.p2(code);
        d.rd(p[0]).rd(p[1]);
    }
    d.bs(g.id(72, 1000) as i16);
    if v >= R2007 {
        d.bs(g.id(61, 5) as i16);
    }
    d.bl(frozen.len() as i32).bl(flags);
    tv(w, &g.text(1));
    let d = &mut w.data;
    d.rc(g.id(281, 0) as u8)
        .bit(g.id(74, 0) != 0)
        .bit(g.id(71, 0) != 0)
        .bd3(g.p3(110))
        .bd3(g.p3_or(111, [1.0, 0.0, 0.0]))
        .bd3(g.p3_or(112, [0.0, 1.0, 0.0]))
        .bd(g.fd(146, 0.0))
        .bs(g.id(79, 0) as i16);
    if v >= R2004 {
        d.bs(g.id(170, 0) as i16);
    }
    if v >= R2007 {
        // The lighting: default lights, their type, brightness, contrast
        // and the ambient color; a strict reader takes the file as damaged
        // without them.
        d.bit(g.id(292, 1) != 0)
            .rc(g.id(282, 1) as u8)
            .bd(g.fd(141, 0.0))
            .bd(g.fd(142, 0.0));
        let (index, rgb) = color_of(g, 63, 250);
        cmc(w, index, rgb);
    }
    for h in frozen {
        w.h(5, h);
    }
    w.h(5, g.h(340));
    if v == R2000 {
        w.h(5, 0);
    }
    w.h(5, g.h(345));
    w.h(5, g.h(346));
    if v >= R2007 {
        // The background, visual style, shade plot and sun.
        w.h(4, g.h(332));
        w.h(5, g.h(348));
        w.h(5, g.h(333));
        w.h(3, g.h(361));
    }
    let _ = cx;
}

fn mline(cx: &mut Cx, w: &mut ObjectWriter, all: Gs) {
    let g = all.sub("AcDbMline");
    let g = if g.0.is_empty() { all } else { g };
    let lines = g.id(73, 0).clamp(0, 255);
    let mut c = Cur { g: g.0, at: 0 };
    // The vertices from the first 11.
    c.seek(11);
    /// A vertex: its point, direction and miter, and each line's
    /// parameters and fill parameters.
    struct Vertex {
        points: [[f64; 3]; 3],
        lines: Vec<(Vec<f64>, Vec<f64>)>,
    }
    let mut vertices: Vec<Vertex> = Vec::new();
    while c.peek() == Some(11) {
        let mut points = [[0.0; 3]; 3];
        for (k, slot) in points.iter_mut().enumerate() {
            let code = 11 + k as i32;
            *slot = [c.f(code, 0.0), c.f(code + 10, 0.0), c.f(code + 20, 0.0)];
        }
        let mut per_line = Vec::new();
        for _ in 0..lines {
            let n = c.i(74, 0).max(0);
            let a: Vec<f64> = (0..n).map(|_| c.f(41, 0.0)).collect();
            let n = c.i(75, 0).max(0);
            let b: Vec<f64> = (0..n).map(|_| c.f(42, 0.0)).collect();
            per_line.push((a, b));
        }
        vertices.push(Vertex {
            points,
            lines: per_line,
        });
    }
    let d = &mut w.data;
    d.bd(g.fd(40, 1.0))
        .rc(g.id(70, 0) as u8)
        .bd3(g.p3(10))
        .bd3(g.extrusion())
        .bs(g.id(71, 1) as i16)
        .rc(lines as u8)
        .bs(vertices.len() as i16);
    for vertex in &vertices {
        for p in vertex.points {
            d.bd3(p);
        }
        for (x, y) in &vertex.lines {
            d.bs(x.len() as i16);
            for t in x {
                d.bd(*t);
            }
            d.bs(y.len() as i16);
            for t in y {
                d.bd(*t);
            }
        }
    }
    let style = match g.h(340) {
        0 => cx.mline_style(g.s(2).unwrap_or("Standard")),
        h => h,
    };
    w.h(5, style);
}

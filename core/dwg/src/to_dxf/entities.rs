// SPDX-License-Identifier: MIT
//! The entities (the specification's 20.4) as DXF's groups: lines, arcs,
//! circles, points, ellipses, splines, solids and traces, construction
//! lines and rays, light and 2D polylines with their vertices (a 3D
//! polyline written flat), block references with their attributes,
//! viewports, multilines, images and wipeouts, regions in
//! [`super::region`]; texts, multiline texts, leaders, tolerances and
//! dimensions (arc length dimensions too) in [`super::annotation`],
//! hatches in [`super::hatch`], multileaders in [`super::mleader`], tables
//! in [`super::table`]. A 3D entity, a region out of the drawing's plane
//! among them, is left to the 3D import; an entity the module does not
//! decode is kept as stored ([`keep`]).

use crate::objects::SURFACE_CLASSES;
use crate::{DwgError, Version};

use super::frame::{Obj, binary, raw_group};
use super::{Cx, G, Item, Role, annotation, hatch, mleader, table};

/// A count read from the file, refused when the data left cannot hold it
/// (`bits` the least bits each item takes).
pub(crate) fn count(o: &Obj, n: i32, bits: usize) -> Result<usize, DwgError> {
    let n = usize::try_from(n).map_err(|_| DwgError::Corrupt(format!("a count of {n}")))?;
    if n.saturating_mul(bits.max(1)) > o.data.remaining() + o.handles.remaining() {
        return Err(DwgError::Corrupt(format!("a count of {n} past the data")));
    }
    Ok(n)
}

/// Decodes an entity's own data into its item.
pub(super) fn convert(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let code = o.type_code;
    let name = o.type_name.clone();
    match (code, name.as_str()) {
        (1, _) => annotation::text(o, item, cx),
        (2, _) => annotation::attrib(o, item, cx, false),
        (3, _) => annotation::attrib(o, item, cx, true),
        (4, _) => {
            item.role = Role::BlockBegin;
            Ok(())
        }
        (5, _) => {
            item.role = Role::BlockEnd;
            Ok(())
        }
        (6, _) => {
            item.role = Role::Seqend;
            Ok(())
        }
        (7, _) => insert(o, item, false),
        (8, _) => insert(o, item, true),
        (0x0A, _) => vertex_2d(o, item),
        (0x0B, _) => vertex_3d(o, item),
        (0x0F, _) => polyline_2d(o, item, cx),
        (0x10, _) => polyline_3d(o, item, cx),
        (0x11, _) | (0x12, _) => circle(o, item, cx, code == 0x11),
        (0x13, _) => line(o, item, cx),
        (0x14..=0x1A, _) => annotation::dimension(o, item, cx),
        (0x1B, _) => point(o, item, cx),
        (0x1F, _) | (0x20, _) => solid(o, item, cx),
        (0x22, _) => viewport(o, item),
        (0x23, _) => ellipse(o, item, cx),
        (0x24, _) => spline(o, item, cx),
        (0x28, _) | (0x29, _) => xline(o, item),
        (0x2C, _) => annotation::mtext(o, item, cx),
        (0x2D, _) => annotation::leader(o, item),
        (0x2E, _) => annotation::tolerance(o, item),
        (0x2F, _) => mline(o, item),
        // The 3D entities: the 3D import's.
        (0x0C..=0x0E, _) => {
            item.role = Role::Skip;
            Ok(())
        }
        (0x1C | 0x1D | 0x1E | 0x26 | 0x27, _) => three_d(item, cx),
        // A region with its body, in the drawing's plane (mitcad#4877).
        (0x25, _) => match super::region::region(o, item, cx)? {
            true => Ok(()),
            false => three_d(item, cx),
        },
        (_, "LWPOLYLINE") => lwpolyline(o, item, cx),
        (_, "HATCH") => hatch::hatch(o, item, cx),
        (_, "IMAGE") => image(o, item, false),
        (_, "WIPEOUT") => image(o, item, true),
        (_, "ARC_DIMENSION") => annotation::arc_dimension(o, item, cx),
        (_, "MULTILEADER") => mleader::mleader(o, item),
        (_, "ACAD_TABLE") => table::table(o, item),
        (_, "MESH") => three_d(item, cx),
        (_, n) if SURFACE_CLASSES.contains(&n) => three_d(item, cx),
        _ => Err(DwgError::Unsupported(format!("the entity {name}"))),
    }
}

fn three_d(item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    item.role = Role::Skip;
    let kind = match item.kind.as_str() {
        "POLYLINE" => "POLYLINE (mesh)".to_string(),
        k => k.to_string(),
    };
    *cx.three_d.entry(kind).or_default() += 1;
    Ok(())
}

/// An entity kept as stored (one the module does not decode, or one
/// whose data did not read), as DXF's `ACAD_PROXY_ENTITY`: its class, its
/// proxy graphics (drawn in its place; none for an entity without), its
/// data and handles, and its bytes ([`raw_group`]) for the DWG writer.
pub(super) fn keep(o: &mut Obj, item: &mut Item, cx: &mut Cx, why: &str) {
    *cx.kept_raw.entry(item.kind.clone()).or_default() += 1;
    let graphics = o.graphics.clone().unwrap_or_default();
    if graphics.is_empty() {
        *cx.not_drawn.entry(item.kind.clone()).or_default() += 1;
        if !why.is_empty() {
            cx.note_kept(&item.kind, why);
        }
    } else {
        cx.proxies += 1;
    }
    item.kind = "ACAD_PROXY_ENTITY".to_string();
    item.role = Role::Entity;
    let mut g = G::default();
    g.s(100, "AcDbProxyEntity");
    g.i(90, 498);
    g.i(91, i64::from(o.type_code));
    g.i(92, graphics.len() as i64);
    binary(&mut g, 310, &graphics);
    let (data, bits) = o.rest_bits();
    g.i(93, bits as i64);
    binary(&mut g, 310, &data);
    for (code, h) in o.rest_handles() {
        let group = match code {
            2 => 350,
            3 => 360,
            4 => 330,
            _ => 340,
        };
        g.h(group, h);
    }
    g.i(94, 0);
    g.i(95, 0);
    g.i(70, 0);
    raw_group(o, &mut g);
    item.body = g;
}

impl Cx {
    /// Says once per type why entities of it were kept as stored.
    pub(super) fn note_kept(&mut self, kind: &str, why: &str) {
        let first = format!("{kind} kept as stored: ");
        if !self.warnings.iter().any(|w| w.starts_with(&first)) {
            self.warnings.push(format!("{first}{why}"));
        }
    }
}

fn line(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let d = &mut o.data;
    let (a, b) = if o.v < Version::R2000 {
        (d.bd3()?, d.bd3()?)
    } else {
        let z_zero = d.bit()?;
        let x1 = d.rd()?;
        let x2 = d.dd(x1)?;
        let y1 = d.rd()?;
        let y2 = d.dd(y1)?;
        let (z1, z2) = if z_zero {
            (0.0, 0.0)
        } else {
            let z1 = d.rd()?;
            (z1, d.dd(z1)?)
        };
        ([x1, y1, z1], [x2, y2, z2])
    };
    let thickness = d.bt()?;
    let extrusion = d.be()?;
    cx.lifted(&[a[2], b[2]]);
    let g = &mut item.body;
    g.s(100, "AcDbLine");
    if thickness != 0.0 {
        g.r(39, thickness);
    }
    g.p3(10, a);
    g.p3(11, b);
    g.extrusion(extrusion);
    Ok(())
}

fn circle(o: &mut Obj, item: &mut Item, cx: &mut Cx, arc: bool) -> Result<(), DwgError> {
    let d = &mut o.data;
    let center = d.bd3()?;
    let radius = d.bd()?;
    let thickness = d.bt()?;
    let extrusion = d.be()?;
    let angles = if arc { Some((d.bd()?, d.bd()?)) } else { None };
    cx.lifted(&[center[2]]);
    let g = &mut item.body;
    g.s(100, "AcDbCircle");
    if thickness != 0.0 {
        g.r(39, thickness);
    }
    g.p3(10, center);
    g.r(40, radius);
    g.extrusion(extrusion);
    if let Some((start, end)) = angles {
        g.s(100, "AcDbArc");
        g.deg(50, start);
        g.deg(51, end);
    }
    Ok(())
}

fn point(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let d = &mut o.data;
    let at = d.bd3()?;
    let thickness = d.bt()?;
    let extrusion = d.be()?;
    let angle = d.bd()?;
    cx.lifted(&[at[2]]);
    let g = &mut item.body;
    g.s(100, "AcDbPoint");
    g.p3(10, at);
    if thickness != 0.0 {
        g.r(39, thickness);
    }
    g.extrusion(extrusion);
    if angle != 0.0 {
        g.deg(50, angle);
    }
    Ok(())
}

fn ellipse(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let d = &mut o.data;
    let center = d.bd3()?;
    let major = d.bd3()?;
    let extrusion = d.bd3()?;
    let ratio = d.bd()?;
    let start = d.bd()?;
    let end = d.bd()?;
    cx.lifted(&[center[2]]);
    let g = &mut item.body;
    g.s(100, "AcDbEllipse");
    g.p3(10, center);
    g.p3(11, major);
    g.extrusion(extrusion);
    g.r(40, ratio);
    g.r(41, start);
    g.r(42, end);
    Ok(())
}

fn solid(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let d = &mut o.data;
    let thickness = d.bt()?;
    let elevation = d.bd()?;
    let mut corners = [[0.0; 2]; 4];
    for c in &mut corners {
        *c = d.rd2()?;
    }
    let extrusion = d.be()?;
    cx.lifted(&[elevation]);
    let g = &mut item.body;
    g.s(100, "AcDbTrace");
    for (k, c) in corners.iter().enumerate() {
        g.p3(10 + k as i32, [c[0], c[1], elevation]);
    }
    if thickness != 0.0 {
        g.r(39, thickness);
    }
    g.extrusion(extrusion);
    Ok(())
}

fn xline(o: &mut Obj, item: &mut Item) -> Result<(), DwgError> {
    let d = &mut o.data;
    let at = d.bd3()?;
    let direction = d.bd3()?;
    let g = &mut item.body;
    g.s(
        100,
        if o.type_code == 0x28 {
            "AcDbRay"
        } else {
            "AcDbXline"
        },
    );
    g.p3(10, at);
    g.p3(11, direction);
    Ok(())
}

fn spline(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let v = o.v;
    let mut scenario = o.data.bl()?;
    if v >= Version::R2013 {
        let flags = o.data.bl()?;
        let knot_parameter = o.data.bl()?;
        if flags & 1 != 0 {
            scenario = 2;
        }
        if knot_parameter == 15 {
            scenario = 1;
        }
    }
    let degree = o.data.bl()?;
    let mut flags = 8i64;
    let mut g = G::default();
    let mut zs = Vec::new();
    match scenario {
        2 => {
            let fit_tolerance = o.data.bd()?;
            let start_tangent = o.data.bd3()?;
            let end_tangent = o.data.bd3()?;
            let n = o.data.bl()?;
            let n = count(o, n, 6)?;
            let mut fit = Vec::with_capacity(n.min(1024));
            for _ in 0..n {
                fit.push(o.data.bd3()?);
            }
            g.i(70, flags);
            g.i(71, i64::from(degree));
            g.i(72, 0);
            g.i(73, 0);
            g.i(74, n as i64);
            g.r(44, fit_tolerance);
            if start_tangent != [0.0; 3] {
                g.p3(12, start_tangent);
            }
            if end_tangent != [0.0; 3] {
                g.p3(13, end_tangent);
            }
            for p in fit {
                zs.push(p[2]);
                g.p3(11, p);
            }
        }
        1 => {
            let d = &mut o.data;
            let rational = d.bit()?;
            let closed = d.bit()?;
            let periodic = d.bit()?;
            let knot_tolerance = d.bd()?;
            let control_tolerance = d.bd()?;
            let knots = d.bl()?;
            let controls = d.bl()?;
            let weighted = o.data.bit()?;
            let knots = count(o, knots, 2)?;
            let controls = count(o, controls, 6)?;
            if closed {
                flags |= 1;
            }
            if periodic {
                flags |= 2;
            }
            if rational {
                flags |= 4;
            }
            g.i(70, flags);
            g.i(71, i64::from(degree));
            g.i(72, knots as i64);
            g.i(73, controls as i64);
            g.i(74, 0);
            g.r(42, knot_tolerance);
            g.r(43, control_tolerance);
            for _ in 0..knots {
                let k = o.data.bd()?;
                g.r(40, k);
            }
            let mut weights = Vec::new();
            for _ in 0..controls {
                let p = o.data.bd3()?;
                zs.push(p[2]);
                g.p3(10, p);
                if weighted {
                    weights.push(o.data.bd()?);
                }
            }
            for w in weights {
                g.r(41, w);
            }
        }
        _ => {
            return Err(DwgError::Corrupt(format!(
                "a spline of the scenario {scenario}"
            )));
        }
    }
    cx.lifted(&zs);
    item.body.s(100, "AcDbSpline");
    item.body.extend(g);
    Ok(())
}

fn lwpolyline(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let v = o.v;
    let d = &mut o.data;
    let flags = d.bs()?;
    let width = if flags & 4 != 0 { d.bd()? } else { 0.0 };
    let elevation = if flags & 8 != 0 { d.bd()? } else { 0.0 };
    let thickness = if flags & 2 != 0 { d.bd()? } else { 0.0 };
    let normal = if flags & 1 != 0 {
        d.bd3()?
    } else {
        [0.0, 0.0, 1.0]
    };
    let points = d.bl()?;
    let bulges = if flags & 16 != 0 { d.bl()? } else { 0 };
    let ids = if v >= Version::R2010 && flags & 1024 != 0 {
        d.bl()?
    } else {
        0
    };
    let widths = if flags & 32 != 0 { d.bl()? } else { 0 };
    let points = count(o, points, 4)?;
    let bulges = count(o, bulges, 2)?;
    let ids = count(o, ids, 2)?;
    let widths = count(o, widths, 4)?;
    let d = &mut o.data;
    let mut at: Vec<[f64; 2]> = Vec::with_capacity(points.min(1024));
    for k in 0..points {
        let p = if v < Version::R2000 || k == 0 {
            d.rd2()?
        } else {
            let prev = at[k - 1];
            [d.dd(prev[0])?, d.dd(prev[1])?]
        };
        at.push(p);
    }
    let mut bulge = Vec::with_capacity(bulges.min(1024));
    for _ in 0..bulges {
        bulge.push(d.bd()?);
    }
    for _ in 0..ids {
        d.bl()?;
    }
    let mut width_of = Vec::with_capacity(widths.min(1024));
    for _ in 0..widths {
        width_of.push((d.bd()?, d.bd()?));
    }
    cx.lifted(&[elevation]);
    let g = &mut item.body;
    g.s(100, "AcDbPolyline");
    g.i(90, points as i64);
    let mut dxf_flags = 0;
    if flags & 512 != 0 {
        dxf_flags |= 1;
    }
    if flags & 256 != 0 {
        dxf_flags |= 128;
    }
    g.i(70, dxf_flags);
    if flags & 4 != 0 {
        g.r(43, width);
    }
    if elevation != 0.0 {
        g.r(38, elevation);
    }
    if thickness != 0.0 {
        g.r(39, thickness);
    }
    for (k, p) in at.iter().enumerate() {
        g.p2(10, *p);
        if let Some((s, e)) = width_of.get(k) {
            g.r(40, *s);
            g.r(41, *e);
        }
        if let Some(b) = bulge.get(k).filter(|b| **b != 0.0) {
            g.r(42, *b);
        }
    }
    g.extrusion(normal);
    Ok(())
}

/// A polyline's vertices: its list (R2004 on), or its first and last
/// (before); then its end.
fn owned_entities(o: &mut Obj, item: &mut Item, n: i32) -> Result<(), DwgError> {
    if o.v >= Version::R2004 {
        let n = count(o, n, 8)?;
        let mut list = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            list.push(o.h()?);
        }
        item.owned = Some(list);
    } else {
        let first = o.h()?;
        let last = o.h()?;
        item.first_last = Some((first, last));
    }
    Ok(())
}

fn polyline_2d(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let d = &mut o.data;
    let flags = d.bs()?;
    let curve = d.bs()?;
    let start_width = d.bd()?;
    let end_width = d.bd()?;
    let thickness = d.bt()?;
    let elevation = d.bd()?;
    let extrusion = d.be()?;
    let n = if o.v >= Version::R2004 { d.bl()? } else { 0 };
    owned_entities(o, item, n)?;
    cx.lifted(&[elevation]);
    let g = &mut item.body;
    g.i(66, 1);
    g.s(100, "AcDb2dPolyline");
    g.p3(10, [0.0, 0.0, elevation]);
    if thickness != 0.0 {
        g.r(39, thickness);
    }
    g.i(70, i64::from(flags));
    if start_width != 0.0 {
        g.r(40, start_width);
    }
    if end_width != 0.0 {
        g.r(41, end_width);
    }
    if curve != 0 {
        g.i(75, i64::from(curve));
    }
    g.extrusion(extrusion);
    Ok(())
}

/// A 3D polyline, written flat as a 2D one (and counted).
fn polyline_3d(o: &mut Obj, item: &mut Item, cx: &mut Cx) -> Result<(), DwgError> {
    let d = &mut o.data;
    let curve = d.rc()?;
    let closed = d.rc()?;
    let n = if o.v >= Version::R2004 { d.bl()? } else { 0 };
    owned_entities(o, item, n)?;
    cx.flattened += 1;
    let g = &mut item.body;
    g.i(66, 1);
    g.s(100, "AcDb2dPolyline");
    g.p3(10, [0.0; 3]);
    g.i(70, i64::from(closed & 1));
    if curve != 0 {
        g.i(75, i64::from(curve));
    }
    Ok(())
}

fn vertex_2d(o: &mut Obj, item: &mut Item) -> Result<(), DwgError> {
    let d = &mut o.data;
    let flags = d.rc()?;
    let at = d.bd3()?;
    let start = d.bd()?;
    let (start, end) = if start < 0.0 {
        (-start, -start)
    } else {
        (start, d.bd()?)
    };
    let bulge = d.bd()?;
    if o.v >= Version::R2010 {
        d.bl()?;
    }
    let tangent = d.bd()?;
    let g = &mut item.body;
    g.s(100, "AcDbVertex");
    g.s(100, "AcDb2dVertex");
    g.p3(10, at);
    if start != 0.0 {
        g.r(40, start);
    }
    if end != 0.0 {
        g.r(41, end);
    }
    if bulge != 0.0 {
        g.r(42, bulge);
    }
    g.i(70, i64::from(flags));
    if tangent != 0.0 {
        g.deg(50, tangent);
    }
    Ok(())
}

/// A 3D polyline's vertex, written as a 2D one.
fn vertex_3d(o: &mut Obj, item: &mut Item) -> Result<(), DwgError> {
    let d = &mut o.data;
    let flags = d.rc()?;
    let at = d.bd3()?;
    let g = &mut item.body;
    g.s(100, "AcDbVertex");
    g.s(100, "AcDb2dVertex");
    g.p3(10, [at[0], at[1], 0.0]);
    g.i(70, i64::from(flags & !32));
    Ok(())
}

fn insert(o: &mut Obj, item: &mut Item, array: bool) -> Result<(), DwgError> {
    let v = o.v;
    let d = &mut o.data;
    let at = d.bd3()?;
    let scale = if v < Version::R2000 {
        d.bd3()?
    } else {
        match d.bb()? {
            3 => [1.0; 3],
            1 => [1.0, d.dd(1.0)?, d.dd(1.0)?],
            2 => {
                let x = d.rd()?;
                [x; 3]
            }
            _ => {
                let x = d.rd()?;
                [x, d.dd(x)?, d.dd(x)?]
            }
        }
    };
    let rotation = d.bd()?;
    let extrusion = d.bd3()?;
    let attribs = d.bit()?;
    let owned = if v >= Version::R2004 && attribs {
        d.bl()?
    } else {
        0
    };
    let grid = if array {
        Some((d.bs()?, d.bs()?, d.bd()?, d.bd()?))
    } else {
        None
    };
    let block = o.h()?;
    if attribs {
        owned_entities(o, item, owned)?;
    }
    item.kind = "INSERT".to_string();
    let g = &mut item.body;
    g.s(
        100,
        if array {
            "AcDbMInsertBlock"
        } else {
            "AcDbBlockReference"
        },
    );
    if attribs {
        g.i(66, 1);
    }
    g.n(2, block);
    g.p3(10, at);
    if scale != [1.0; 3] {
        g.r(41, scale[0]);
        g.r(42, scale[1]);
        g.r(43, scale[2]);
    }
    if rotation != 0.0 {
        g.deg(50, rotation);
    }
    if let Some((columns, rows, column_spacing, row_spacing)) = grid {
        g.i(70, i64::from(columns));
        g.i(71, i64::from(rows));
        g.r(44, column_spacing);
        g.r(45, row_spacing);
    }
    g.extrusion(extrusion);
    Ok(())
}

fn viewport(o: &mut Obj, item: &mut Item) -> Result<(), DwgError> {
    use Version::*;
    let v = o.v;
    let d = &mut o.data;
    let center = d.bd3()?;
    let width = d.bd()?;
    let height = d.bd()?;
    let g = &mut item.body;
    g.s(100, "AcDbViewport");
    g.p3(10, center);
    g.r(40, width);
    g.r(41, height);
    if v < R2000 {
        // Only its size: seen from above, showing as much as it is.
        g.i(68, 1);
        g.i(69, 0);
        g.p2(12, [center[0], center[1]]);
        g.p3(16, [0.0, 0.0, 1.0]);
        g.p3(17, [0.0; 3]);
        g.r(45, height);
        return Ok(());
    }
    let target = d.bd3()?;
    let direction = d.bd3()?;
    let twist = d.bd()?;
    let view_height = d.bd()?;
    let lens = d.bd()?;
    let front = d.bd()?;
    let back = d.bd()?;
    let snap_angle = d.bd()?;
    let view_center = d.rd2()?;
    let snap_base = d.rd2()?;
    let snap_spacing = d.rd2()?;
    let grid_spacing = d.rd2()?;
    let circle_zoom = d.bs()?;
    let grid_major = if v >= R2007 { Some(d.bs()?) } else { None };
    let frozen = d.bl()?;
    let flags = d.bl()?;
    let sheet = o.text()?;
    let d = &mut o.data;
    let render_mode = d.rc()?;
    let ucs_origin_icon = d.bit()?;
    let ucs_per_viewport = d.bit()?;
    let ucs_origin = d.bd3()?;
    let ucs_x = d.bd3()?;
    let ucs_y = d.bd3()?;
    let ucs_elevation = d.bd()?;
    let ortho = d.bs()?;
    let shade_plot = if v >= R2004 { Some(d.bs()?) } else { None };
    let off = flags & 0x20000 != 0;
    let frozen = count(o, frozen, 8)?;
    let mut frozen_layers = Vec::with_capacity(frozen.min(1024));
    for _ in 0..frozen {
        frozen_layers.push(o.h()?);
    }
    let clip = o.h()?;
    if v == R2000 {
        o.h()?;
    }
    let named_ucs = o.h_or_none();
    let base_ucs = o.h_or_none();
    let g = &mut item.body;
    g.i(68, if off { 0 } else { 1 });
    // The viewport's number, given when the layouts are written out.
    g.i(69, 0);
    g.p2(12, view_center);
    g.p2(13, snap_base);
    g.p2(14, snap_spacing);
    g.p2(15, grid_spacing);
    g.p3(16, direction);
    g.p3(17, target);
    g.r(42, lens);
    g.r(43, front);
    g.r(44, back);
    g.r(45, view_height);
    g.deg(50, snap_angle);
    g.deg(51, twist);
    g.i(72, i64::from(circle_zoom));
    for h in frozen_layers {
        g.h(331, h);
    }
    g.i(90, i64::from(flags));
    if clip != 0 {
        g.h(340, clip);
    }
    g.s(1, sheet);
    g.i(281, i64::from(render_mode));
    g.i(71, i64::from(ucs_per_viewport));
    g.i(74, i64::from(ucs_origin_icon));
    g.p3(110, ucs_origin);
    g.p3(111, ucs_x);
    g.p3(112, ucs_y);
    g.i(79, i64::from(ortho));
    g.r(146, ucs_elevation);
    if named_ucs != 0 {
        g.h(345, named_ucs);
    }
    if base_ucs != 0 {
        g.h(346, base_ucs);
    }
    if let Some(s) = shade_plot {
        g.i(170, i64::from(s));
    }
    if let Some(m) = grid_major {
        g.i(61, i64::from(m));
    }
    Ok(())
}

fn mline(o: &mut Obj, item: &mut Item) -> Result<(), DwgError> {
    let d = &mut o.data;
    let scale = d.bd()?;
    let justification = d.rc()?;
    let base = d.bd3()?;
    let extrusion = d.bd3()?;
    let flags = d.bs()?;
    let lines = d.rc()?;
    let vertices = d.bs()?;
    let vertices = count(o, i32::from(vertices), 18)?;
    let mut g = G::default();
    for _ in 0..vertices {
        let d = &mut o.data;
        g.p3(11, d.bd3()?);
        g.p3(12, d.bd3()?);
        g.p3(13, d.bd3()?);
        for _ in 0..lines {
            let n = o.data.bs()?;
            let n = count(o, i32::from(n), 2)?;
            g.i(74, n as i64);
            for _ in 0..n {
                let x = o.data.bd()?;
                g.r(41, x);
            }
            let n = o.data.bs()?;
            let n = count(o, i32::from(n), 2)?;
            g.i(75, n as i64);
            for _ in 0..n {
                let x = o.data.bd()?;
                g.r(42, x);
            }
        }
    }
    let style = o.h()?;
    let b = &mut item.body;
    b.s(100, "AcDbMline");
    b.n(2, style);
    b.h(340, style);
    b.r(40, scale);
    b.i(70, i64::from(justification));
    b.i(71, i64::from(flags));
    b.i(72, vertices as i64);
    b.i(73, i64::from(lines));
    b.p3(10, base);
    b.extrusion(extrusion);
    b.extend(g);
    Ok(())
}

fn image(o: &mut Obj, item: &mut Item, wipeout: bool) -> Result<(), DwgError> {
    let v = o.v;
    let d = &mut o.data;
    let version = d.bl()?;
    let at = d.bd3()?;
    let u = d.bd3()?;
    let w = d.bd3()?;
    let size = d.rd2()?;
    let display = d.bs()?;
    let clipping = d.bit()?;
    let brightness = d.rc()?;
    let contrast = d.rc()?;
    let fade = d.rc()?;
    let clip_mode = if v >= Version::R2010 { d.bit()? } else { false };
    let clip_type = d.bs()?;
    let mut clip = Vec::new();
    if clip_type == 1 {
        clip.push(d.rd2()?);
        clip.push(d.rd2()?);
    } else {
        let n = d.bl()?;
        let n = count(o, n, 2)?;
        for _ in 0..n {
            clip.push(o.data.rd2()?);
        }
    }
    let definition = o.h()?;
    let reactor = o.h_or_none();
    let g = &mut item.body;
    g.s(
        100,
        if wipeout {
            "AcDbWipeout"
        } else {
            "AcDbRasterImage"
        },
    );
    g.i(90, i64::from(version));
    g.p3(10, at);
    g.p3(11, u);
    g.p3(12, w);
    g.p2(13, size);
    g.h(340, definition);
    g.i(70, i64::from(display));
    g.i(280, i64::from(clipping));
    g.i(281, i64::from(brightness));
    g.i(282, i64::from(contrast));
    g.i(283, i64::from(fade));
    if reactor != 0 {
        g.h(360, reactor);
    }
    g.i(71, i64::from(clip_type));
    g.i(91, clip.len() as i64);
    for p in clip {
        g.p2(14, p);
    }
    if clip_mode {
        g.i(290, 1);
    }
    Ok(())
}

// SPDX-License-Identifier: MIT
//! A dimension's groups (mitcad#4748): the `AcDbDimension` part every
//! dimension has (its `*D` block, points, kind, text, style and
//! measurement), then its kind's own subclass. The dimension entity of
//! mitcad#4745 writes through [`dimension_groups`], and its dimension
//! style overrides as the `ACAD` application's `DSTYLE` extended data
//! through [`dstyle_xdata`].

use super::{g, ga, gi, gp, gr};
use crate::entity::{DimKind, Dimension};
use crate::kinds::ArcDimension;
use crate::raw::{RawGroup, XData};
use crate::tables::DxfValue;

/// DXF 70's lowest bits of a kind.
fn kind_code(kind: DimKind) -> i64 {
    match kind {
        DimKind::Linear => 0,
        DimKind::Aligned => 1,
        DimKind::Angular => 2,
        DimKind::Diameter => 3,
        DimKind::Radius => 4,
        DimKind::Angular3Point => 5,
        DimKind::Ordinate => 6,
    }
}

/// The `AcDbDimension` groups: the block `block` (its `*D` block's name,
/// bit 32 of 70 set: the dimension's own), the definition and text
/// points, the kind and flags, the text, its rotation, the style's name
/// `style`, the measurement and the groups kept from a file.
fn common(dim: &Dimension, kind: i64, block: Option<&str>, style: &str) -> Vec<RawGroup> {
    let mut out = vec![g(100, "AcDbDimension")];
    // The dimension's version (280, a file of R2010 or later) is the
    // subclass's first group: a reader takes it nowhere else and discards
    // the drawing (DWG TrueView: "Unexpected DXF group code: 280").
    let (version, extra): (Vec<RawGroup>, Vec<RawGroup>) =
        dim.extra.iter().cloned().partition(|r| r.0 == 280);
    out.extend(version);
    if let Some(block) = block {
        out.push(g(2, block));
    }
    gp(&mut out, 10, dim.definition);
    gp(&mut out, 11, dim.text_at);
    let flags = kind
        | if block.is_some() { 32 } else { 0 }
        | if dim.ordinate_x { 64 } else { 0 }
        | if dim.text_moved { 128 } else { 0 };
    out.push(gi(70, flags));
    if !dim.text.is_empty() {
        out.push(g(1, dim.text.clone()));
    }
    if dim.text_rotation != 0.0 {
        out.push(ga(53, dim.text_rotation));
    }
    out.push(g(3, style));
    if let Some(m) = dim.measurement {
        out.push(gr(42, m));
    }
    // What the file had that MitCad keeps but does not use (the text's
    // attachment and line spacing, the horizontal direction, …).
    out.extend(extra);
    out
}

/// A dimension's groups as the version written has them: the
/// dimension's version (280, first in `AcDbDimension`) only from R2010
/// (AC1024) on; an older reader discards the drawing at it (DWG TrueView:
/// "Unexpected DXF group code: 280" in an R2000 file).
pub(super) fn in_version(groups: Vec<RawGroup>, version: &str) -> Vec<RawGroup> {
    if version >= "AC1024" {
        return groups;
    }
    let mut out = Vec::with_capacity(groups.len());
    let mut first = false;
    for group in groups {
        if first && group.0 == 280 {
            first = false;
            continue;
        }
        first = group.0 == 100 && group.1 == "AcDbDimension";
        out.push(group);
    }
    out
}

fn point(out: &mut Vec<RawGroup>, code: i32, p: Option<[f64; 2]>) {
    if let Some(p) = p {
        gp(out, code, p);
    }
}

/// A `DIMENSION`'s groups after its common properties: its
/// `AcDbDimension` part and its kind's subclass. `block` is the name of
/// the block of its drawn lines (`*D…`), `style` its dimension style's.
pub fn dimension_groups(dim: &Dimension, block: Option<&str>, style: &str) -> Vec<RawGroup> {
    let mut out = common(dim, kind_code(dim.kind), block, style);
    match dim.kind {
        DimKind::Linear | DimKind::Aligned => {
            out.push(g(100, "AcDbAlignedDimension"));
            point(&mut out, 13, dim.p13);
            point(&mut out, 14, dim.p14);
            if dim.kind == DimKind::Linear {
                out.push(ga(50, dim.rotation));
                if dim.oblique != 0.0 {
                    out.push(ga(52, dim.oblique));
                }
                out.push(g(100, "AcDbRotatedDimension"));
            } else if dim.oblique != 0.0 {
                out.push(ga(52, dim.oblique));
            }
        }
        DimKind::Angular => {
            out.push(g(100, "AcDb2LineAngularDimension"));
            point(&mut out, 13, dim.p13);
            point(&mut out, 14, dim.p14);
            point(&mut out, 15, dim.p15);
            point(&mut out, 16, dim.p16);
        }
        DimKind::Angular3Point => {
            out.push(g(100, "AcDb3PointAngularDimension"));
            point(&mut out, 13, dim.p13);
            point(&mut out, 14, dim.p14);
            point(&mut out, 15, dim.p15);
        }
        DimKind::Diameter | DimKind::Radius => {
            out.push(g(
                100,
                if dim.kind == DimKind::Diameter {
                    "AcDbDiametricDimension"
                } else {
                    "AcDbRadialDimension"
                },
            ));
            point(&mut out, 15, dim.p15);
            out.push(gr(40, dim.leader_length));
        }
        DimKind::Ordinate => {
            out.push(g(100, "AcDbOrdinateDimension"));
            point(&mut out, 13, dim.p13);
            point(&mut out, 14, dim.p14);
        }
    }
    out
}

/// An `ARC_DIMENSION`'s groups after its common properties: its
/// `AcDbDimension` part (70 of the kind it keeps as the file had it, so
/// that it reads back the same), then its arc's center and ends, the
/// angles it measures (radians, as DXF keeps them) and its leader.
pub(super) fn arc_dimension_groups(
    a: &ArcDimension,
    block: Option<&str>,
    style: &str,
) -> Vec<RawGroup> {
    let dim = &a.dimension;
    let mut out = common(dim, kind_code(dim.kind), block, style);
    out.push(g(100, "AcDbArcDimension"));
    point(&mut out, 13, dim.p13);
    point(&mut out, 14, dim.p14);
    point(&mut out, 15, dim.p15);
    out.push(gi(70, i64::from(a.partial)));
    out.push(gr(40, a.start_angle));
    out.push(gr(41, a.end_angle));
    out.push(gi(71, i64::from(a.has_leader)));
    point(&mut out, 16, dim.p16);
    point(&mut out, 17, a.p17);
    out
}

/// A dimension's style overrides as DXF writes them: the `ACAD`
/// application's extended data `DSTYLE`, each override a 1070 with the
/// group's code, then its value (1040 a real, 1070 an integer, 1005 a
/// handle, 1000 a text).
pub fn dstyle_xdata(overrides: &[(u16, DxfValue)]) -> XData {
    let mut groups = vec![g(1000, "DSTYLE"), g(1002, "{")];
    for (code, value) in overrides {
        groups.push(gi(1070, i64::from(*code)));
        groups.push(match value {
            DxfValue::Real(v) => gr(1040, *v),
            DxfValue::Int(v) => gi(1070, *v),
            DxfValue::Text(t) if (340..350).contains(code) => g(1005, t.clone()),
            DxfValue::Text(t) => g(1000, t.clone()),
        });
    }
    groups.push(g(1002, "}"));
    XData {
        app: "ACAD".to_string(),
        groups,
    }
}

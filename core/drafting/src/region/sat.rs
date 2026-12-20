// SPDX-License-Identifier: MIT
//! A region's body as a DXF file keeps it (mitcad#5218): the modeller's
//! record of a sheet body whose planar faces are the region's areas.
//!
//! - **Read:** up to R2010 the entity holds the body's text form after
//!   `AcDbModelerGeometry` and its version (70): a line of the text per
//!   group 1, a longer line going on in groups 3, every printable
//!   character `c` stored as `0x9F - c` (a space as it is), and DXF's
//!   caret `^ ` for a `^`. From R2013 on the body is the binary form in the
//!   file's `ACDSDATA` section, a data record (`ACDSRECORD`) per entity
//!   with the entity's handle (320) and the bytes (310). Both are parsed by
//!   the ASM reader the `.dwg` solids use (`mitcad_asm`), converted to its
//!   neutral B-rep, and each face's loops (on a plane parallel to the
//!   drawing's) taken as the region's: lines, circular and elliptical arcs
//!   and B-splines, each loop turned so that the area lies on its left. A
//!   body that does not convert so (another surface, a curve not read)
//!   gives no loops: the region keeps its body as stored and is drawn as
//!   nothing.
//! - **Write:** a region made or changed in MitCad has no stored body; it
//!   is written from its loops in the text form of version 400, the
//!   layout drawings of R2000 keep and every later reader takes, for the
//!   files that keep the body in the entity (R2000 to R2010), laid out as
//!   the bodies of R2000 drawings a strict writer saved (mitcad#5369): the
//!   header's count of the records that follow (this version has no end
//!   marker, so a strict reader takes no record at all from a count of
//!   0), the body with an identity placement (`transform`), then one
//!   lump with a shell and a double-sided face on the plane z = 0 per
//!   outer loop, the holes inside it as the face's further loops, each
//!   edge with its own vertex, point and curve (`straight-curve`,
//!   `ellipse-curve`, `intcurve-curve` of an exact B-spline whose data ends
//!   as a version-400 intcurve's does: the safe interval and the three
//!   discontinuity counts after the parameter curves). A file of
//!   R2013 or later keeps bodies in its data storage section, which MitCad
//!   does not write yet: such a region is left out of it and counted in
//!   the version's notes ([`crate::dxf::LeftOut`]).

use mitcad_asm::asm::{AsmFile, text};
use mitcad_asm::brep::{self, Body, Curve, Surface};
use mitcad_asm::convert::{Options, convert_file};
use mitcad_geom2d::geometry::{Nurbs, P2, norm, polygon_contains, sub};

use super::{RegionLoop, edge_ends, loop_area, reverse_edge, reverse_loop, ring};
use crate::entity::HatchEdge;
use crate::kinds::Region;
use crate::raw::RawGroup;
use crate::transform::{Similarity, map_edge};

/// The version of the body's text form MitCad writes.
pub const WRITTEN_VERSION: u32 = 400;

/// The first `$ACADVER` whose files keep bodies in their data storage
/// section, not in the entity (R2013).
pub const DATA_STORAGE_VERSION: &str = "AC1027";

/// The longest group value a line of the text is written in.
const GROUP_LIMIT: usize = 255;

/// The words an exact spline curve's record ends with: its fit
/// tolerance, no surfaces and no parameter curves, the curve's safe
/// interval (unbounded) and its discontinuities (none of each of the three
/// orders), the subtype's end and the curve's unbounded interval.
const SPLINE_END: [&str; 14] = [
    "0",
    "null_surface",
    "null_surface",
    "nullbs",
    "nullbs",
    "I",
    "I",
    "0",
    "0",
    "0",
    "}",
    "I",
    "I",
    "#",
];

/// The words of the body's placement record: the identity (its rotation
/// and scale, its translation, its scale factor and three flags), which
/// the bodies of R2000 drawings always carry.
const PLACEMENT: [&str; 11] = [
    "transform",
    "$-1",
    "1 0 0",
    "0 1 0",
    "0 0 1",
    "0 0 0",
    "1",
    "no_rotate",
    "no_reflect",
    "no_shear",
    "#",
];

/// Text as the entity stores it: printable `c` as `0x9F - c`.
pub fn mask(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '!'..='~' => char::from(0x9f - c as u8),
            other => other,
        })
        .collect()
}

/// Stored text as it reads: printable `c` as `0x9F - c`, a delete or a
/// tab as a space.
pub fn unmask(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '!'..='~' => char::from(0x9f - c as u8),
            '\u{7f}' | '\t' => ' ',
            other => other,
        })
        .collect()
}

/// DXF's caret: `^ ` stands for `^`.
fn unescape(value: &str) -> String {
    value.replace("^ ", "^")
}

/// A `^` written as DXF's `^ `.
fn escape(value: &str) -> String {
    value.replace('^', "^ ")
}

/// The body's text as the entity keeps it in groups 1 and 3; None without
/// any (a newer file's body, kept elsewhere).
pub fn body_text(body: &[RawGroup]) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    for g in body {
        match g.0 {
            1 => lines.push(unmask(&unescape(&g.1))),
            3 => {
                if let Some(last) = lines.last_mut() {
                    last.push_str(&unmask(&unescape(&g.1)));
                }
            }
            _ => {}
        }
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// The loops of a body the entity keeps in its groups; none when it holds
/// no text or the text does not read.
pub fn loops_of_body(body: &[RawGroup]) -> Vec<RegionLoop> {
    body_text(body).map_or_else(Vec::new, |t| loops_of_text(&t))
}

/// The loops of the body's text form.
pub fn loops_of_text(text: &str) -> Vec<RegionLoop> {
    text::parse(text.as_bytes()).map_or_else(|_| Vec::new(), |file| loops_of_file(&file))
}

/// The loops of the body's binary form (a newer file's data storage).
pub fn loops_of_binary(data: &[u8]) -> Vec<RegionLoop> {
    AsmFile::parse(data).map_or_else(|_| Vec::new(), |file| loops_of_file(&file))
}

/// The bytes of hexadecimal text (a 310 group); None for other text.
pub(crate) fn hex_bytes(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

fn loops_of_file(file: &AsmFile) -> Vec<RegionLoop> {
    let options = Options {
        scale: 1.0,
        ..Options::default()
    };
    let mut out = Vec::new();
    for b in convert_file(file, &options) {
        if !b.top_level {
            continue;
        }
        match loops_of_brep(&b.body) {
            Some(loops) => out.extend(loops),
            None => return Vec::new(),
        }
    }
    out
}

/// The 2D map of a body's placement, when it keeps the plane and is a
/// similarity in it.
fn similarity_of(t: &brep::Transform) -> Option<Similarity> {
    let m = t.m;
    let flat = [m[0][2], m[1][2], m[2][0], m[2][1]]
        .iter()
        .all(|v| v.abs() <= 1e-9)
        && m[2][2].abs() > 1e-12;
    let (a, b, c, d) = (m[0][0], m[1][0], m[0][1], m[1][1]);
    let size = (a * a + b * b).sqrt().max(f64::MIN_POSITIVE);
    let turn = (a - d).abs() <= 1e-9 * size && (b + c).abs() <= 1e-9 * size;
    let mirror = (a + d).abs() <= 1e-9 * size && (b - c).abs() <= 1e-9 * size;
    (flat && (turn || mirror)).then_some(Similarity {
        a,
        b,
        c,
        d,
        e: t.t[0],
        f: t.t[1],
    })
}

/// A planar body's loops in the drawing's plane, each with its area on
/// its left; None when a face is not on a plane parallel to the
/// drawing's or an edge's curve is not read.
fn loops_of_brep(b: &Body) -> Option<Vec<RegionLoop>> {
    let placement = match &b.transform {
        None => None,
        Some(t) => Some(similarity_of(t)?),
    };
    let mut out = Vec::new();
    for f in &b.faces {
        let Surface::Plane { normal, .. } = b.surfaces.get(f.surface)? else {
            return None;
        };
        if normal[0].abs() > 1e-9 || normal[1].abs() > 1e-9 || normal[2] == 0.0 {
            return None;
        }
        // The face's own normal: its loops run counter-clockwise about it.
        let up = (normal[2] > 0.0) != f.reversed;
        for coedges in &f.loops {
            let mut edges = Vec::with_capacity(coedges.len());
            for co in coedges {
                let e = b.edges.get(co.edge)?;
                edges.push(edge_2d(b.curves.get(e.curve)?, e.t, co.forward)?);
            }
            let mut l = RegionLoop { edges };
            if !up {
                reverse_loop(&mut l);
            }
            if let Some(m) = &placement {
                for e in &mut l.edges {
                    map_edge(e, m);
                }
                if m.mirrors() {
                    reverse_loop(&mut l);
                }
            }
            out.push(l);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// An edge of the neutral B-rep as a loop's edge in the plane: from its
/// curve at `t[0]` to it at `t[1]`, the other way when not `forward`.
fn edge_2d(curve: &Curve, t: [f64; 2], forward: bool) -> Option<HatchEdge> {
    let xy = |p: brep::P3| -> P2 { [p[0], p[1]] };
    let mut edge = match curve {
        Curve::Line { .. } => HatchEdge::Line {
            start: xy(curve.eval(t[0])),
            end: xy(curve.eval(t[1])),
        },
        Curve::Ellipse {
            center,
            normal,
            major_dir,
            major,
            minor,
        } => {
            if normal[0].abs() > 1e-9 || normal[1].abs() > 1e-9 || normal[2] == 0.0 || *major <= 0.0
            {
                return None;
            }
            // Its parameter turns from the major axis towards
            // normal x major: counter-clockwise seen from above when the
            // normal is up, else clockwise (the drawing's parameter is
            // then the negated one).
            let up = normal[2] > 0.0;
            let phi = major_dir[1].atan2(major_dir[0]);
            let (s0, s1) = if up { (t[0], t[1]) } else { (-t[0], -t[1]) };
            if (major - minor).abs() <= 1e-9 * major {
                HatchEdge::Arc {
                    center: xy(*center),
                    radius: *major,
                    start_angle: phi + s0,
                    end_angle: phi + s1,
                    ccw: up,
                }
            } else {
                let length = major_dir[0].hypot(major_dir[1]).max(f64::MIN_POSITIVE);
                HatchEdge::Ellipse {
                    center: xy(*center),
                    major_axis: [major_dir[0] / length * major, major_dir[1] / length * major],
                    ratio: minor / major,
                    start: s0,
                    end: s1,
                    ccw: up,
                }
            }
        }
        Curve::BSpline(b) => spline_edge(b, t)?,
        _ => return None,
    };
    if !forward {
        reverse_edge(&mut edge);
    }
    Some(edge)
}

/// A B-spline's piece from `t[0]` to `t[1]` as a spline edge in the plane.
fn spline_edge(b: &brep::BSplineCurve, t: [f64; 2]) -> Option<HatchEdge> {
    let mut knots = Vec::new();
    for (k, m) in b.knots.iter().zip(&b.mults) {
        knots.extend(std::iter::repeat_n(*k, *m));
    }
    let n = Nurbs {
        degree: b.degree,
        control: b.poles.iter().map(|p| [p[0], p[1]]).collect(),
        weights: b.weights.clone().unwrap_or_default(),
        knots,
    };
    if n.degree == 0 || n.knots.len() != n.control.len() + n.degree + 1 {
        return None;
    }
    let (lo, hi) = n.domain();
    let span = (hi - lo).abs().max(f64::MIN_POSITIVE);
    let piece = if (t[0] - lo).abs() <= 1e-9 * span && (t[1] - hi).abs() <= 1e-9 * span {
        n
    } else {
        n.piece(t[0], t[1])?
    };
    Some(HatchEdge::Spline {
        degree: u32::try_from(piece.degree).ok()?,
        knots: piece.knots,
        control: piece.control,
        weights: piece.weights,
    })
}

// --- Writing ------------------------------------------------------------------------

/// A number as the text form writes it (always with a point or an
/// exponent).
fn num(v: f64) -> String {
    let s = format!("{v:?}");
    if s.contains(['.', 'e', 'E']) {
        s
    } else {
        format!("{s}.0")
    }
}

/// The faces of loops: each outer loop (counter-clockwise) with the holes
/// (clockwise) inside it, a hole in the smallest outer loop holding it.
fn faces_of(loops: &[RegionLoop]) -> Option<Vec<Vec<usize>>> {
    let areas: Vec<f64> = loops.iter().map(loop_area).collect();
    let rings: Vec<Vec<P2>> = loops.iter().map(ring).collect();
    let outers: Vec<usize> = (0..loops.len()).filter(|i| areas[*i] > 0.0).collect();
    let mut faces: Vec<Vec<usize>> = outers.iter().map(|i| vec![*i]).collect();
    for hole in (0..loops.len()).filter(|i| areas[*i] < 0.0) {
        let at = *rings[hole].first()?;
        let holder = outers
            .iter()
            .enumerate()
            .filter(|(_, o)| polygon_contains(&rings[**o], at))
            .min_by(|a, b| areas[*a.1].total_cmp(&areas[*b.1]))
            .map(|(k, _)| k)?;
        faces[holder].push(hole);
    }
    (!faces.is_empty()).then_some(faces)
}

/// The curve record of an edge, running from its start to its end.
fn curve_record(e: &HatchEdge) -> Option<String> {
    Some(match e {
        HatchEdge::Line { start, end } => {
            let d = sub(*end, *start);
            let length = norm(d);
            if length <= 0.0 {
                return None;
            }
            format!(
                "straight-curve $-1 {} {} 0 {} {} 0 I I #",
                num(start[0]),
                num(start[1]),
                num(d[0] / length),
                num(d[1] / length)
            )
        }
        HatchEdge::Arc {
            center,
            radius,
            start_angle,
            ccw,
            ..
        } => format!(
            "ellipse-curve $-1 {} {} 0 0 0 {} {} {} 0 1 I I #",
            num(center[0]),
            num(center[1]),
            if *ccw { 1 } else { -1 },
            num(radius * start_angle.cos()),
            num(radius * start_angle.sin())
        ),
        HatchEdge::Ellipse {
            center,
            major_axis,
            ratio,
            ccw,
            ..
        } => format!(
            "ellipse-curve $-1 {} {} 0 0 0 {} {} {} 0 {} I I #",
            num(center[0]),
            num(center[1]),
            if *ccw { 1 } else { -1 },
            num(major_axis[0]),
            num(major_axis[1]),
            num(*ratio)
        ),
        HatchEdge::Spline {
            degree,
            knots,
            control,
            weights,
        } => {
            let degree = *degree as usize;
            if degree == 0 || knots.len() != control.len() + degree + 1 {
                return None;
            }
            let rational = !weights.is_empty();
            if rational && weights.len() != control.len() {
                return None;
            }
            // The form's knots leave out the clamped vector's first and
            // last: its end multiplicities are the degree.
            let inner = &knots[1..knots.len() - 1];
            let mut distinct: Vec<(f64, usize)> = Vec::new();
            for k in inner {
                match distinct.last_mut() {
                    Some((v, m)) if *v == *k => *m += 1,
                    _ => distinct.push((*k, 1)),
                }
            }
            let mut s = format!(
                "intcurve-curve $-1 forward {{ exactcur {} {degree} open {}",
                if rational { "nurbs" } else { "nubs" },
                distinct.len()
            );
            for (k, m) in &distinct {
                s.push_str(&format!(" {} {m}", num(*k)));
            }
            for (i, p) in control.iter().enumerate() {
                s.push_str(&format!(" {} {} 0", num(p[0]), num(p[1])));
                if rational {
                    s.push_str(&format!(" {}", num(weights[i])));
                }
            }
            for word in SPLINE_END {
                s.push(' ');
                s.push_str(word);
            }
            s
        }
    })
}

/// A face's first record number (its lump's) and, per loop, the loop (by
/// place in the region), its record number and its first edge's.
type FacePlan = (usize, Vec<(usize, usize, usize)>);

/// The body's text form (version [`WRITTEN_VERSION`]) of a region's
/// loops; None when they make no face.
pub fn sat_text(loops: &[RegionLoop]) -> Option<String> {
    let faces = faces_of(loops)?;
    // Record numbers: the body 0, its placement 1; per face its lump,
    // shell, face and plane; per loop its loop; per edge its coedge, edge,
    // curve, vertex and point.
    let mut next = 2usize;
    let mut plan: Vec<FacePlan> = Vec::new();
    for f in &faces {
        let base = next;
        next += 4;
        let mut planned = Vec::new();
        for &l in f {
            let record = next;
            next += 1;
            let first_edge = next;
            next += 5 * loops[l].edges.len();
            planned.push((l, record, first_edge));
        }
        plan.push((base, planned));
    }
    let (product, version, date) = ("MitCad", "MitCad 4.0", "Thu Jan 01 00:00:00 1970");
    // The header's second number is the count of records that follow:
    // this version has no end marker, so a reader takes that many (none
    // when it is 0).
    let mut out = format!(
        "{WRITTEN_VERSION} {next} 1 0\n{} {product} {} {version} {} {date}\n1 9.9999999999999995e-07 1e-10\n",
        product.len(),
        version.len(),
        date.len()
    );
    out.push_str(&format!("body $-1 ${} $-1 $1 #\n", plan.first()?.0));
    out.push_str(&PLACEMENT.join(" "));
    out.push('\n');
    for (k, (base, planned)) in plan.iter().enumerate() {
        let (lump, shell, face, surface) = (*base, base + 1, base + 2, base + 3);
        let next_lump = plan.get(k + 1).map_or(-1, |p| p.0 as i64);
        let first_loop = planned.first()?.1;
        out.push_str(&format!("lump $-1 ${next_lump} ${shell} $0 #\n"));
        out.push_str(&format!("shell $-1 $-1 $-1 ${face} $-1 ${lump} #\n"));
        out.push_str(&format!(
            "face $-1 $-1 ${first_loop} ${shell} $-1 ${surface} forward double out #\n"
        ));
        out.push_str("plane-surface $-1 0 0 0 0 0 1 1 0 0 forward_v I I I I #\n");
        for (j, &(l, record, first_edge)) in planned.iter().enumerate() {
            let next_loop = planned.get(j + 1).map_or(-1, |p| p.1 as i64);
            out.push_str(&format!("loop $-1 ${next_loop} ${first_edge} ${face} #\n"));
            let edges = &loops[l].edges;
            let m = edges.len();
            for (i, e) in edges.iter().enumerate() {
                let at = first_edge + 5 * i;
                let (coedge, edge, curve, vertex, point) = (at, at + 1, at + 2, at + 3, at + 4);
                let next_coedge = first_edge + 5 * ((i + 1) % m);
                let previous = first_edge + 5 * ((i + m - 1) % m);
                let end_vertex = next_coedge + 3;
                let (start, _) = edge_ends(e)?;
                out.push_str(&format!(
                    "coedge $-1 ${next_coedge} ${previous} $-1 ${edge} forward ${record} $-1 #\n"
                ));
                out.push_str(&format!(
                    "edge $-1 ${vertex} ${end_vertex} ${coedge} ${curve} forward #\n"
                ));
                out.push_str(&curve_record(e)?);
                out.push('\n');
                out.push_str(&format!("vertex $-1 ${edge} ${point} #\n"));
                out.push_str(&format!(
                    "point $-1 {} {} 0 #\n",
                    num(start[0]),
                    num(start[1])
                ));
            }
        }
    }
    Some(out)
}

/// A line of the stored text cut into group values of at most
/// [`GROUP_LIMIT`] characters, never next to a space or inside a caret.
fn pieces(line: &str) -> Vec<String> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    while bytes.len() - from > GROUP_LIMIT {
        let mut cut = from + GROUP_LIMIT;
        while cut > from + 1
            && (bytes[cut - 1] == b' ' || bytes[cut] == b' ' || bytes[cut - 1] == b'^')
        {
            cut -= 1;
        }
        if cut <= from + 1 {
            cut = from + GROUP_LIMIT;
        }
        out.push(line[from..cut].to_string());
        from = cut;
    }
    out.push(line[from..].to_string());
    out
}

/// A region's loops as the groups of its entity in a file that keeps the
/// body there: `AcDbModelerGeometry`, the version 1 (70) and the stored
/// text (1, going on in 3).
pub fn body_groups(loops: &[RegionLoop]) -> Vec<RawGroup> {
    let mut out = vec![
        RawGroup::new(100, "AcDbModelerGeometry"),
        RawGroup::new(70, "1"),
    ];
    if let Some(text) = sat_text(loops) {
        for line in text.lines() {
            for (i, piece) in pieces(&escape(&mask(line))).into_iter().enumerate() {
                out.push(RawGroup::new(if i == 0 { 1 } else { 3 }, piece));
            }
        }
    }
    out
}

/// Whether a region is left out of a file of a version (an `$ACADVER`):
/// one made or changed in MitCad (no stored body) in a file that keeps
/// bodies in its data storage section, or one with neither a body nor
/// loops.
pub fn left_out_of(r: &Region, version: &str) -> bool {
    r.body.is_empty() && (r.loops.is_empty() || version >= DATA_STORAGE_VERSION)
}

/// A region's groups after its common properties in a file of a version:
/// the body as the file had it, else (made or changed in MitCad, or read
/// from a newer file's data storage) its loops' body where the version
/// keeps bodies in the entity.
pub fn groups_in(r: &Region, version: &str) -> Vec<RawGroup> {
    let has_text = r.body.iter().any(|g| g.0 == 1);
    if has_text || r.loops.is_empty() || version >= DATA_STORAGE_VERSION {
        r.body.clone()
    } else {
        body_groups(&r.loops)
    }
}

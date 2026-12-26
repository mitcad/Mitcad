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
//!   as a version-400 exact curve's does: the safe interval and the three
//!   discontinuity counts after the parameter curves, then an empty
//!   interval, `F 1 F 0`, without which a strict reader restores no body
//!   with a spline; mitcad#6446). A spline's record
//!   goes over many short lines as strict writers have it (mitcad#6387):
//!   five knots a line, a control point a line, then a line per closing
//!   field. No line is longer than a group value, so none is cut into
//!   groups 3 (one was cut inside a number, in the body a strict reader
//!   did not restore). A file of R2013 or later keeps bodies in its data
//!   storage section (mitcad#5369): the entity says that it has one
//!   (290 1) with an identifier of its body and no body groups of its own
//!   (`stored_groups`, mitcad#6288), the record there names it by its
//!   handle and holds the loops' body in the binary form of version 21800
//!   (`sab_bytes`: the older magic, the
//!   header record, the same records with their history and pattern
//!   fields, each edge with its parameters along its curve, and the end
//!   marker), written by `crate::dxf::write` in the file's `ACDSDATA`
//!   section. Its layout is that of the bodies strict writers stored in
//!   drawings of R2013 and R2018 (mitcad#6171, mitcad#6288): the header's flags
//!   (`STORED_FLAGS`), a body without a placement, an exact spline as
//!   `exact_int_cur` with its version (`write_curve`).
//! - **Kept:** a region read from a newer file keeps the binary form it
//!   had ([`Region::stored`], mitcad#5251) and is written back with it into
//!   R2013 and later; one read from an older file keeps its text for R2000
//!   to R2010, unless MitCad wrote that text with a spline that lacks its
//!   last interval (`faulty_by_mitcad`, mitcad#6446): that body is written
//!   anew from its loops. Its body in the other form is written from its
//!   loops; a region with neither a body of the version's form nor loops (one MitCad
//!   could not read, or one without a shape, [`Unwritten`]) is left out and
//!   counted in the export's notes ([`crate::dxf::LeftOut`], mitcad#6171).

use mitcad_asm::asm::file::OLDER_MAGIC;
use mitcad_asm::asm::writer::Writer;
use mitcad_asm::asm::{AsmFile, text};
use mitcad_asm::brep::{self, Body, Curve, Surface};
use mitcad_asm::convert::{Options, convert_file};
use mitcad_geom2d::geometry::{Nurbs, P2, norm, polygon_contains, sub};

use super::{RegionLoop, edge_ends, loop_area, reverse_edge, reverse_loop, ring};
use crate::entity::HatchEdge;
use crate::handle::Handle;
use crate::kinds::Region;
use crate::raw::RawGroup;
use crate::transform::{Similarity, map_edge};

/// The version of the body's text form MitCad writes.
pub const WRITTEN_VERSION: u32 = 400;

/// The first `$ACADVER` whose files keep bodies in their data storage
/// section, not in the entity (R2013).
pub const DATA_STORAGE_VERSION: &str = "AC1027";

/// How many knots, each with its multiplicity, a line of a spline curve's
/// record holds in the text form, as strict writers have them.
const KNOTS_A_LINE: usize = 5;

/// The lines an exact spline curve's record ends with: its fit
/// tolerance, no surfaces and no parameter curves, the curve's safe
/// interval (unbounded) and its discontinuities (none of each of the three
/// orders), then the exact curve's own interval, empty (from 1 to 0, as the
/// binary form has it, mitcad#6446), the subtype's end and the curve's
/// unbounded interval.
const SPLINE_END: [&str; 10] = [
    "0",
    "null_surface",
    "null_surface",
    "nullbs",
    "nullbs",
    "I I",
    "0",
    "0",
    "0",
    "F 1 F 0 } I I #",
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

/// A spline's degree, whether it is rational, and its distinct knots with
/// their multiplicities ([`spline_knots`]).
type SplineKnots = (usize, bool, Vec<(f64, usize)>);

/// A spline edge's degree, whether it is rational, and its knots as the
/// body keeps them: distinct values with their multiplicities, leaving
/// out the clamped vector's first and last (the body's end multiplicities
/// are the degree). None for another edge or a spline whose counts do not
/// agree.
fn spline_knots(e: &HatchEdge) -> Option<SplineKnots> {
    let HatchEdge::Spline {
        degree,
        knots,
        control,
        weights,
    } = e
    else {
        return None;
    };
    let degree = *degree as usize;
    if degree == 0 || knots.len() != control.len() + degree + 1 {
        return None;
    }
    let rational = !weights.is_empty();
    if rational && weights.len() != control.len() {
        return None;
    }
    let inner = &knots[1..knots.len() - 1];
    let mut distinct: Vec<(f64, usize)> = Vec::new();
    for k in inner {
        match distinct.last_mut() {
            Some((v, m)) if *v == *k => *m += 1,
            _ => distinct.push((*k, 1)),
        }
    }
    Some((degree, rational, distinct))
}

/// The curve record of an edge, running from its start to its end: a line,
/// a spline's over many (mitcad#6387).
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
            control, weights, ..
        } => {
            let (degree, rational, distinct) = spline_knots(e)?;
            let mut lines = vec![format!(
                "intcurve-curve $-1 forward {{ exactcur {} {degree} open {}",
                if rational { "nurbs" } else { "nubs" },
                distinct.len()
            )];
            for some in distinct.chunks(KNOTS_A_LINE) {
                let knots: Vec<String> = some
                    .iter()
                    .map(|(k, m)| format!("{} {m}", num(*k)))
                    .collect();
                lines.push(knots.join(" "));
            }
            for (i, p) in control.iter().enumerate() {
                let mut line = format!("{} {} 0", num(p[0]), num(p[1]));
                if rational {
                    line.push_str(&format!(" {}", num(weights[i])));
                }
                lines.push(line);
            }
            lines.extend(SPLINE_END.map(String::from));
            lines.join("\n")
        }
    })
}

/// A face's first record number (its lump's) and, per loop, the loop (by
/// place in the region), its record number and its first edge's.
type FacePlan = (usize, Vec<(usize, usize, usize)>);

/// The records of a region's body, numbered: two records first (the text
/// form's body and placement, the binary form's header record and body);
/// per face its lump, shell, face and plane; per loop its loop; per edge
/// its coedge, edge, curve, vertex and point. The faces' plans and the
/// count of records; None when the loops make no face.
fn plan_of(loops: &[RegionLoop]) -> Option<(Vec<FacePlan>, usize)> {
    let faces = faces_of(loops)?;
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
    Some((plan, next))
}

/// The body's text form (version [`WRITTEN_VERSION`]) of a region's
/// loops; None when they make no face.
pub fn sat_text(loops: &[RegionLoop]) -> Option<String> {
    // Record numbers: the body 0, its placement 1, then as `plan_of` says.
    let (plan, next) = plan_of(loops)?;
    let (product, version, date) = (PRODUCT, "MitCad 4.0", "Thu Jan 01 00:00:00 1970");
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

/// A region's loops as the groups of its entity in a file that keeps the
/// body there: `AcDbModelerGeometry`, the version 1 (70) and the stored
/// text, a group 1 per line. A line holds ten numbers at most (a spline's
/// five knots with their multiplicities), so none passes a group value's
/// 255 characters and needs cutting into groups 3 (mitcad#6387).
pub fn body_groups(loops: &[RegionLoop]) -> Vec<RawGroup> {
    let mut out = vec![
        RawGroup::new(100, "AcDbModelerGeometry"),
        RawGroup::new(70, "1"),
    ];
    if let Some(text) = sat_text(loops) {
        out.extend(
            text.lines()
                .map(|line| RawGroup::new(1, escape(&mask(line)))),
        );
    }
    out
}

/// Whether an entity's text is a body MitCad wrote with a spline that
/// lacks the interval its data ends with, as every spline did until
/// mitcad#6446 (a long one's line was cut inside a number too, until
/// mitcad#6387): a strict reader does not take it, so a save writes the
/// body anew. Another writer's text stays as it is.
fn faulty_by_mitcad(body: &[RawGroup]) -> bool {
    let ours = format!("{} {PRODUCT} ", PRODUCT.len());
    let Some(text) = body_text(body) else {
        return false;
    };
    if !text.lines().nth(1).is_some_and(|l| l.starts_with(&ours)) {
        return false;
    }
    // The only subtype data (`{ ... }`) in MitCad's text is a spline's.
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .iter()
        .enumerate()
        .any(|(i, w)| *w == "}" && !words[..i].ends_with(&["F", "1", "F", "0"]))
}

/// Whether a version (an `$ACADVER`) keeps bodies in its data storage
/// section (R2013 and later).
pub fn keeps_bodies_apart(version: &str) -> bool {
    version >= DATA_STORAGE_VERSION
}

/// A region as written in a file of a version: its groups after its
/// common properties, and the body's binary form for the data storage
/// section when the version keeps it there.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub groups: Vec<RawGroup>,
    pub stored: Option<Vec<u8>>,
}

/// A region in a file of a version (an `$ACADVER`, mitcad#5251,
/// mitcad#5369):
/// - up to R2010 the body in the entity: the text the file had (but one
///   MitCad wrote wrong, `faulty_by_mitcad`), else one written from its loops;
/// - from R2013 on the body in the data storage section: the binary form
///   the file had ([`Region::stored`], with the entity's groups as read
///   when they say that it has a body there, [`says_stored`]), else one
///   written from its loops ([`sab_bytes`]).
///
/// `handle` is the region's, which its body's identifier is made with.
///
/// A body MitCad does not read is written as the file had it in the
/// versions that keep it in the same place. None when it has nothing to
/// write there ([`unwritten`]): it is left out, as an entity with its body
/// in the wrong place, or with none, is not one of the version
/// (mitcad#6171).
pub fn written(r: &Region, handle: Handle, version: &str) -> Option<Written> {
    let has_text = r.body.iter().any(|g| matches!(g.0, 1 | 3));
    let kept = |stored| Written {
        groups: r.body.clone(),
        stored,
    };
    if !keeps_bodies_apart(version) {
        let writes = sat_text(&r.loops).is_some();
        if has_text && !(writes && faulty_by_mitcad(&r.body)) {
            return Some(kept(None));
        }
        if writes {
            return Some(Written {
                groups: body_groups(&r.loops),
                stored: None,
            });
        }
    } else {
        if !r.stored.is_empty() {
            let groups = if !has_text && says_stored(&r.body) {
                r.body.clone()
            } else {
                stored_groups(handle, &r.stored)
            };
            return Some(Written {
                groups,
                stored: Some(r.stored.clone()),
            });
        }
        if let Some(data) = sab_bytes(&r.loops) {
            return Some(Written {
                groups: stored_groups(handle, &data),
                stored: Some(data),
            });
        }
    }
    None
}

/// Why a region is left out of a file of a version ([`unwritten`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unwritten {
    /// It has no shape: no body in any form and no loops that make one.
    NoShape,
    /// Its body, which MitCad could not read, is in the form the version
    /// keeps in the other place (the entity's text in a file of R2013 or
    /// later, the data storage section's binary form in an older one).
    OtherForm,
}

/// Why a region is left out of a file of a version; None when it is
/// written ([`written`]).
pub fn unwritten(r: &Region, version: &str) -> Option<Unwritten> {
    if written(r, Handle::default(), version).is_some() {
        return None;
    }
    let has_text = r.body.iter().any(|g| matches!(g.0, 1 | 3));
    Some(if has_text || !r.stored.is_empty() {
        Unwritten::OtherForm
    } else {
        Unwritten::NoShape
    })
}

// --- The binary form, in a newer file's data storage section ---------------

/// The version of the body's binary form MitCad writes in the data storage
/// section of a file of R2013 or later: the modeller's of R2013, which
/// every later reader takes.
pub const STORED_VERSION: i32 = 21800;

/// The header's flags of a body of [`STORED_VERSION`], as a strict writer
/// stores them in a drawing of R2013 (mitcad#6171; those of R2018 hold 4
/// with their own version, 22300). The lowest bit, a body with its
/// history, is not set.
const STORED_FLAGS: i32 = 12;

/// The version an exact spline's data starts with: the one that brought
/// the layout [`write_curve`] writes, older than [`STORED_VERSION`], as
/// the bodies in drawings of R2018 have it (those saved later have 22502
/// with the same layout).
const SPLINE_VERSION: i32 = 21500;

/// The product in the header of a body MitCad writes, in both forms.
const PRODUCT: &str = "MitCad";
/// The binary form's other header strings: its modeller's version and the
/// date (the header record repeats the release).
const STORED_MODELLER: &str = "ASM 218.0.0.0 NT";
const STORED_RELEASE: &str = "218.0.0.0";
const STORED_DATE: &str = "Thu Jan 01 00:00:00 1970";

/// An entity's groups after its common properties when its body is in the
/// data storage section, as a strict writer's files of R2013 and R2018
/// keep a region (mitcad#6288): the subclass, that it has a body there
/// (290, 1) and the body's identifier (2, [`identifier`]); no version (70),
/// which only the text form has.
pub fn stored_groups(handle: Handle, data: &[u8]) -> Vec<RawGroup> {
    vec![
        RawGroup::new(100, "AcDbModelerGeometry"),
        RawGroup::new(290, "1"),
        RawGroup::new(2, identifier(handle, data)),
    ]
}

/// Whether an entity's groups say that it has a body in the data storage
/// section (290 not 0). MitCad wrote 0 with a null identifier until
/// mitcad#6288: such a region gets its groups anew.
fn says_stored(body: &[RawGroup]) -> bool {
    body.iter()
        .any(|g| g.0 == 290 && g.1.trim().parse::<i64>().is_ok_and(|v| v != 0))
}

/// The identifier of a region's body (2): 16 bytes in braces, in the form
/// strict writers give a random one (the version 4 in the eighth byte, the
/// variant in the ninth). Made from the region's handle and its body, so
/// that a drawing saved twice gives the same file, two equal regions have
/// their own and a changed body gets another.
fn identifier(handle: Handle, data: &[u8]) -> String {
    let mut named = handle.0.to_le_bytes().to_vec();
    named.extend_from_slice(data);
    let digest = mitcad_model_base::Sha256::of(&named);
    let mut id = [0u8; 16];
    id.copy_from_slice(&digest.0[..16]);
    id[7] = (id[7] & 0x0f) | 0x40;
    id[8] = (id[8] & 0x3f) | 0x80;
    let mut out = String::from("{");
    for (i, b) in id.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        out.push_str(&format!("{b:02x}"));
    }
    out.push('}');
    out
}

/// A whole turn's part from 0 to `d` taken forwards: in (0, 2 pi], a
/// whole turn for none.
fn sweep(d: f64) -> f64 {
    let s = d.rem_euclid(std::f64::consts::TAU);
    if s <= 1e-12 { std::f64::consts::TAU } else { s }
}

/// An edge's parameters on the curve the binary form writes for it
/// ([`write_curve`]), from its start to its end: a line from its start
/// along its unit direction, an arc from its start (its curve's major axis)
/// turning counter-clockwise or, about the downward normal, clockwise, an
/// elliptical arc's parameters (negated about the downward normal), a
/// spline's knot domain.
fn edge_range(e: &HatchEdge) -> Option<[f64; 2]> {
    Some(match e {
        HatchEdge::Line { start, end } => [0.0, norm(sub(*end, *start))],
        HatchEdge::Arc {
            start_angle,
            end_angle,
            ccw,
            ..
        } => {
            let turn = if *ccw {
                end_angle - start_angle
            } else {
                start_angle - end_angle
            };
            [0.0, sweep(turn)]
        }
        HatchEdge::Ellipse {
            start, end, ccw, ..
        } => {
            if *ccw {
                [*start, start + sweep(end - start)]
            } else {
                [-start, -start + sweep(start - end)]
            }
        }
        HatchEdge::Spline { degree, knots, .. } => {
            let degree = *degree as usize;
            if knots.len() < 2 * degree + 2 {
                return None;
            }
            [knots[degree], knots[knots.len() - 1 - degree]]
        }
    })
}

/// An unbounded interval: both ends written as unbounded.
fn unbounded(w: &mut Writer) {
    w.bool(false).bool(false);
}

/// An edge's curve record in the binary form, running from the edge's
/// start to its end: a straight curve, an ellipse curve (an arc's ratio 1)
/// or an exact spline (mitcad#6171: `exact_int_cur`, the name the binary
/// form has for the text form's `exactcur`, its version
/// ([`SPLINE_VERSION`]) and its full form, 0: the B-spline, its fit
/// tolerance 0, no surfaces and no parameter curves, an unbounded safe
/// interval, four counts of 0 (no discontinuities), an empty interval (1
/// to 0) and two closing values of 0). None for a degenerate edge.
fn write_curve(w: &mut Writer, e: &HatchEdge) -> Option<()> {
    match e {
        HatchEdge::Line { start, end } => {
            let d = sub(*end, *start);
            let length = norm(d);
            if length <= 0.0 {
                return None;
            }
            w.record("straight-curve")
                .head()
                .pos([start[0], start[1], 0.0])
                .vec([d[0] / length, d[1] / length, 0.0]);
        }
        HatchEdge::Arc {
            center,
            radius,
            start_angle,
            ccw,
            ..
        } => {
            w.record("ellipse-curve")
                .head()
                .pos([center[0], center[1], 0.0])
                .vec([0.0, 0.0, if *ccw { 1.0 } else { -1.0 }])
                .vec([radius * start_angle.cos(), radius * start_angle.sin(), 0.0])
                .dbl(1.0);
        }
        HatchEdge::Ellipse {
            center,
            major_axis,
            ratio,
            ccw,
            ..
        } => {
            w.record("ellipse-curve")
                .head()
                .pos([center[0], center[1], 0.0])
                .vec([0.0, 0.0, if *ccw { 1.0 } else { -1.0 }])
                .vec([major_axis[0], major_axis[1], 0.0])
                .dbl(*ratio);
        }
        HatchEdge::Spline {
            control, weights, ..
        } => {
            let (degree, rational, distinct) = spline_knots(e)?;
            w.record("intcurve-curve")
                .head()
                .bool(false)
                .sub_start()
                .ident("exact_int_cur")
                .int(SPLINE_VERSION)
                .en(0)
                .ident(if rational { "nurbs" } else { "nubs" })
                .int(i32::try_from(degree).ok()?)
                .en(0)
                .int(i32::try_from(distinct.len()).ok()?);
            for (k, m) in &distinct {
                w.dbl(*k).int(i32::try_from(*m).ok()?);
            }
            for (i, p) in control.iter().enumerate() {
                w.dbl(p[0]).dbl(p[1]).dbl(0.0);
                if rational {
                    w.dbl(weights[i]);
                }
            }
            w.dbl(0.0)
                .ident("null_surface")
                .ident("null_surface")
                .ident("nullbs")
                .ident("nullbs");
            unbounded(w);
            w.int(0).int(0).int(0).int(0);
            w.bool(true).dbl(1.0).bool(true).dbl(0.0);
            w.en(0).en(0).sub_end();
        }
    }
    unbounded(w);
    w.end();
    Some(())
}

/// The body's binary form (version [`STORED_VERSION`]) of a region's
/// loops, as a file of R2013 or later keeps it in its data storage
/// section; None when they make no face.
///
/// The header (the older magic, `OLDER_MAGIC`, the version, no record count, two
/// entities saved: the header record and the body, the flags
/// ([`STORED_FLAGS`]); the product,
/// the modeller's version and the date; the units, 1, and the
/// tolerances), the header record with the release, then the records as
/// the text form numbers them ([`sat_text`]), each with its attribute,
/// history and pattern fields: the body (no placement), one lump with a
/// shell and a double-sided face on the plane z = 0 per outer loop with
/// its holes, each edge with its parameters along its curve (`edge_range`),
/// its own vertex (at the edge's start, end 0), point and curve, and the
/// end marker.
pub fn sab_bytes(loops: &[RegionLoop]) -> Option<Vec<u8>> {
    let (plan, _) = plan_of(loops)?;
    let mut w = Writer {
        data: OLDER_MAGIC.to_vec(),
    };
    for v in [STORED_VERSION, 0, 2, STORED_FLAGS] {
        w.data.extend_from_slice(&v.to_le_bytes());
    }
    w.str(PRODUCT)
        .str(STORED_MODELLER)
        .str(STORED_DATE)
        .dbl(1.0)
        .dbl(1e-6)
        .dbl(1e-10);
    w.record("asmheader")
        .ptr(-1)
        .int(-1)
        .str(STORED_RELEASE)
        .end();
    let ptr = |n: usize| i32::try_from(n).ok();
    w.record("body")
        .head()
        .ptr(ptr(plan.first()?.0)?)
        .ptr(-1)
        .ptr(-1)
        .end();
    for (k, (base, planned)) in plan.iter().enumerate() {
        let (lump, shell, face, surface) = (*base, base + 1, base + 2, base + 3);
        let next_lump = match plan.get(k + 1) {
            Some(p) => ptr(p.0)?,
            None => -1,
        };
        w.record("lump")
            .head()
            .ptr(next_lump)
            .ptr(ptr(shell)?)
            .ptr(1)
            .end();
        w.record("shell")
            .head()
            .ptr(-1)
            .ptr(-1)
            .ptr(ptr(face)?)
            .ptr(-1)
            .ptr(ptr(lump)?)
            .end();
        // Forward, double-sided, out: a sheet's face.
        w.record("face")
            .head()
            .ptr(-1)
            .ptr(ptr(planned.first()?.1)?)
            .ptr(ptr(shell)?)
            .ptr(-1)
            .ptr(ptr(surface)?)
            .bool(false)
            .bool(true)
            .bool(false)
            .end();
        w.record("plane-surface")
            .head()
            .pos([0.0, 0.0, 0.0])
            .vec([0.0, 0.0, 1.0])
            .vec([1.0, 0.0, 0.0])
            .bool(false);
        unbounded(&mut w);
        unbounded(&mut w);
        w.end();
        for (j, &(l, record, first_edge)) in planned.iter().enumerate() {
            let next_loop = match planned.get(j + 1) {
                Some(p) => ptr(p.1)?,
                None => -1,
            };
            w.record("loop")
                .head()
                .ptr(next_loop)
                .ptr(ptr(first_edge)?)
                .ptr(ptr(face)?)
                .end();
            let edges = &loops[l].edges;
            let m = edges.len();
            for (i, e) in edges.iter().enumerate() {
                let at = first_edge + 5 * i;
                let (coedge, edge, curve, vertex, point) = (at, at + 1, at + 2, at + 3, at + 4);
                let next_coedge = first_edge + 5 * ((i + 1) % m);
                let previous = first_edge + 5 * ((i + m - 1) % m);
                let end_vertex = next_coedge + 3;
                let (start, _) = edge_ends(e)?;
                let [t0, t1] = edge_range(e)?;
                w.record("coedge")
                    .head()
                    .ptr(ptr(next_coedge)?)
                    .ptr(ptr(previous)?)
                    .ptr(-1)
                    .ptr(ptr(edge)?)
                    .bool(false)
                    .ptr(ptr(record)?)
                    .int(0)
                    .ptr(-1)
                    .end();
                w.record("edge")
                    .head()
                    .ptr(ptr(vertex)?)
                    .dbl(t0)
                    .ptr(ptr(end_vertex)?)
                    .dbl(t1)
                    .ptr(ptr(coedge)?)
                    .ptr(ptr(curve)?)
                    .bool(false)
                    .str("unknown")
                    .end();
                write_curve(&mut w, e)?;
                w.record("vertex")
                    .head()
                    .ptr(ptr(edge)?)
                    .int(0)
                    .ptr(ptr(point)?)
                    .end();
                w.record("point")
                    .head()
                    .pos([start[0], start[1], 0.0])
                    .end();
            }
        }
    }
    Some(w.finish())
}

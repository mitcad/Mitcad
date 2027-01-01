// SPDX-License-Identifier: MIT
//! Formed bends (mitcad#2962): a body whose flat faces are joined by
//! cylindrical faces, as a sheet bent when it was made has them (an
//! imported sheet-metal part, or a solid with concentric rounds on the
//! two sides of a corner), converts without Bend Edges.
//!
//! From the picked face, every cylindrical face tangent to a panel along a
//! straight edge of its axis' direction that leads on, tangent along
//! another such edge, to one flat face is a bend, and that face the next
//! panel (on the sheet's front, the material behind it). The bend keeps
//! the body's geometry:
//!
//! - its wall is the distance between its front cylinder and the cylinder
//!   about the same axis on its other side, and must be the rules'
//!   thickness;
//! - its inside radius is the body's (the front's radius where the front
//!   is the bend's inside, less the thickness where it is the outside);
//!   an own bend radius must be that radius, and the rules must bend with
//!   it;
//! - the face after it is built where the bend puts it (a flange's
//!   construction from the tangent line, setback 0), so it must lie in
//!   the plane of the body's face;
//! - it turns by more than 0 and at most 180 degrees: a bend whose face
//!   after it runs straight back along the face before it is a return
//!   fold, the open hem of a flange ([`super::super::bends::hem_steps`]:
//!   one bend of 180 degrees whose inside radius is half the gap between
//!   the two walls), developed as that hem is (mitcad#3830);
//! - its strip runs along each tangent line as far as the flat face there
//!   does (mitcad#3830): where the two faces' edges along it have other
//!   lengths or are offset along the axis (a bend whose ends are cut
//!   obliquely across it, as at the corners of a tray whose walls run
//!   past its base), the strip's ends join the ends of the two edges, as a
//!   fold across edges oblique to its line has them (mitcad#1424). Such an
//!   end is straight in the development, a helix on the bend's surfaces;
//! - where the body's bend ends otherwise (mitcad#4514: in two oblique
//!   pieces meeting on its middle, as a blank's two edges meeting on a bend
//!   line fold, or cut across at a mitred corner), its strip is its front
//!   cylinder's faces as the kernel develops them, exactly ([`body_strip`]);
//! - where the body's bend runs on past the end of a flat face beside it, on
//!   one side or on both (mitcad#8124), its strip does too: the cylinder's
//!   edge along the tangent line is free there, and the panel ends where the
//!   face does. The seam is only where the two meet;
//! - coaxial pieces of a front cylinder between the same two flat faces
//!   (a hole or cut-out across the whole bend splits it) are one bend, a
//!   stretch of its tangent lines for each piece (mitcad#4514), its strip
//!   the pieces as they develop. Where the cut-out runs on across the whole
//!   panel after the bend (a window cut across a run of bends and panels,
//!   which meet again beyond it), the pieces lead to faces in one plane:
//!   they are pieces of one panel (mitcad#4602), its outline a region for
//!   each, and the bends beyond it are split the same way.
//!
//! The bends are developed at the rules' neutral surface (their K-factor
//! or allowance), with the holes and cut-outs of the faces' outlines. The
//! sheet must then be the body: its volume and centre of mass, as a plate
//! is checked, or, for a body whose faces are stored trimmed by
//! approximated curves (edges with a tolerance, which its faces'
//! integrals do not close exactly), within the slack those edges leave
//! (mitcad#3830, the `.ipt` import's measure of a change, mitcad#235).
//!
//! Two things a sheet does not have are made square to it (mitcad#3886),
//! each with a warning, where they are all that keeps the sheet from being
//! the body:
//!
//! - a hole or pocket inside a bend (an inner loop of a bend's cylindrical
//!   face, front or back: a hole drilled into the bend, through it or
//!   blind) is cut through the bend's thickness square to the material, as
//!   an ordinary cut across a bend with square walls is
//!   ([`crate::sheet::rederive`]): what either cylinder lost, in the bend's
//!   developed coordinates, so the Flat Pattern has it developed at the
//!   neutral radius. The bend's cylinders with their holes must cover the
//!   strip, and the sheet may differ from the body by the cuts' material;
//! - faces beside the flat faces leaning off square to them by at most
//!   [`LEAN_DEGREES`] (ends cut a few degrees off square across a bent
//!   part) are cut square along the picked side's edges: straight in the
//!   flat at their true angle, helices on the bends, as the faces' outlines
//!   and the strips between their tangent lines have them. The sheet may
//!   differ from the body by the wedges between those faces and the square
//!   cut.
//!
//! Otherwise the refusal says why where it can find it: a bend's
//! cylindrical face that is not the strip between its flat faces' edges
//! (a cut-out reaching the bend's edges, ends not cut square across the
//! sheet), or a face beside a flat face that is not square to it (an edge
//! cut at a slant of more than [`LEAN_DEGREES`], a hole drilled at an
//! angle, a countersink). A sheet's side faces are normal to it, so such a
//! body stays refused (mitcad#4668, see [`LEAN_DEGREES`]).

use super::*;
use crate::features::sheet::SheetRulesDef;
use crate::sheet::folded::bends::coverage;
use crate::sheet::folded::polygon;
use crate::sheet::rederive::{BendHoles, holes_in_bends};

/// Lengths (mm) within this agree: the body's faces are read exactly.
const NEAR: f64 = 1e-5;
/// Directions within this (the sine of the angle between them) agree.
const PARALLEL: f64 = 1e-8;
/// The reliefs beside the ends of bends a rip shortens (mitcad#4088):
/// generated curves `g<990000+20k>` on, bend `k`'s.
const RELIEFS: u32 = 990_000;

/// A straight edge of the body and its two ends.
type StraightEdge = (EdgeName, V3, V3);

/// A formed bend: the front's cylindrical face between the flat faces
/// `from` and `to`, tangent to both.
pub(super) struct Formed {
    face: FaceName,
    axis_point: V3,
    axis: V3,
    /// The front cylinder's radius.
    radius: f64,
    from: usize,
    to: usize,
    /// The straight edges where it meets the face before it and the face
    /// after it.
    from_edge: (EdgeName, V3, V3),
    to_edge: (EdgeName, V3, V3),
    /// The other pieces of its front cylinder between the same two flat
    /// faces, where a hole or cut-out across the bend splits it
    /// (mitcad#4514): each piece's face and its two tangent edges.
    more: Vec<(FaceName, StraightEdge, StraightEdge)>,
}

impl Formed {
    /// Whether `face` is a piece of this bend's front cylinder.
    fn holds(&self, face: &FaceName) -> bool {
        self.face == *face || self.more.iter().any(|(f, _, _)| f == face)
    }

    /// Whether the cylinder (`origin`, unit `axis`, `radius`) is this
    /// bend's front cylinder.
    fn same_cylinder(&self, origin: V3, axis: V3, radius: f64) -> bool {
        norm(cross(self.axis, axis)) <= PARALLEL
            && off_axis(origin, self.axis_point, self.axis) <= NEAR
            && (self.radius - radius).abs() <= NEAR
    }
}

/// The panels' faces (the picked one first) and the formed bends between
/// them, in the order they are reached.
pub(super) struct Reached {
    faces: Vec<Face>,
    bends: Vec<Formed>,
}

/// The distance of `p` from the axis through `origin` along `axis`.
fn off_axis(p: V3, origin: V3, axis: V3) -> f64 {
    let d = sub(p, origin);
    norm(sub(d, scale(axis, dot(d, axis))))
}

/// Whether the cylinder (`origin`, unit `axis`, `radius`) touches the flat
/// `face` along the straight edge `start`..`end`.
fn tangent(face: &Face, (origin, axis, radius): (V3, V3, f64), start: V3, end: V3) -> bool {
    let Ok(along) = unit(sub(end, start)) else {
        return false;
    };
    norm(cross(along, axis)) <= PARALLEL
        && dot(axis, face.normal).abs() <= PARALLEL
        && (dot(sub(origin, face.origin), face.normal).abs() - radius).abs() <= NEAR
        && (off_axis(start, origin, axis) - radius).abs() <= NEAR
        && (off_axis(end, origin, axis) - radius).abs() <= NEAR
}

/// The formed bends reached from the picked face `fixed`, or none when no
/// cylindrical face beside it leads on to a flat face.
pub(super) fn reach<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    fixed: Face,
) -> Result<Option<Reached>, String> {
    // The body's straight edges.
    let mut lines: Vec<(EdgeName, V3, V3)> = Vec::new();
    for info in ctx.kernel.edges(shape).map_err(kernel_error)? {
        let Some(name) = info.name else { continue };
        let Ok(TopoName::Edge(edge)) = name.parse::<TopoName>() else {
            continue;
        };
        if let Ok(CurveGeometry::Line { start, end }) = ctx.kernel.edge_geometry(shape, &edge) {
            lines.push((edge, start, end));
        }
    }
    let beside = |face: &FaceName, edge: &EdgeName| -> Option<FaceName> {
        let [a, b] = edge.faces();
        if a == face {
            Some(b.clone())
        } else if b == face {
            Some(a.clone())
        } else {
            None
        }
    };
    let mut faces = vec![fixed];
    let mut bends: Vec<Formed> = Vec::new();
    let mut next = 0;
    while next < faces.len() {
        let i = next;
        next += 1;
        let mut found: Vec<(Formed, Face)> = Vec::new();
        for (edge, start, end) in &lines {
            let Some(round) = faces[i].names().find_map(|name| beside(name, edge)) else {
                continue;
            };
            if bends
                .iter()
                .chain(found.iter().map(|(b, _)| b))
                .any(|b| b.holds(&round))
                || faces.iter().any(|f| f.is(&round))
            {
                continue;
            }
            let Ok(SurfaceGeometry::Cylinder {
                origin,
                axis,
                radius,
            }) = ctx.kernel.face_geometry(shape, &round)
            else {
                continue;
            };
            let axis = unit(axis)?;
            let cylinder = (origin, axis, radius);
            if !tangent(&faces[i], cylinder, *start, *end) {
                continue;
            }
            // Its far side: one flat face tangent to it along another
            // straight edge.
            let mut far: Vec<((EdgeName, V3, V3), Face)> = Vec::new();
            for (other, s, e) in &lines {
                let Some(name) = beside(&round, other) else {
                    continue;
                };
                if faces[i].is(&name) || far.iter().any(|(_, f)| f.name == name) {
                    continue;
                }
                let Ok(SurfaceGeometry::Plane { .. }) = ctx.kernel.face_geometry(shape, &name)
                else {
                    continue;
                };
                let flat = face(ctx, shape, &name)?;
                if tangent(&flat, cylinder, *s, *e) {
                    far.push(((other.clone(), *s, *e), flat));
                }
            }
            if far.len() > 1 {
                return Err(placed_at(
                    vec![NoticePlace::face(round.to_string())],
                    "a formed bend (a cylindrical face between flat faces) meets more than one \
                     flat face on its far side: it is no bend between two flanges",
                    format!(
                        "formed bend {round} meets more than one flat face on its far side: it is \
                         no bend between two flanges"
                    ),
                ));
            }
            let Some((to_edge, flat)) = far.pop() else {
                continue;
            };
            // Another piece of a bend found from this panel to the same
            // face (mitcad#4514): a hole or cut-out across the bend splits
            // its cylinder; one bend, no loop. Or to another face in the
            // same plane (mitcad#4602): a cut-out across the whole panel
            // after the bend splits that panel too, into pieces the bend's
            // pieces lead to, one panel (a window cut across a run of
            // bends and panels, which meet again beyond it).
            if let Some((known, panel)) = found.iter_mut().find(|(b, f)| {
                b.same_cylinder(origin, axis, radius) && (f.is(&flat.name) || coplanar(f, &flat))
            }) {
                if !panel.is(&flat.name) {
                    panel.pieces.push(flat.name.clone());
                    panel.curves.extend(flat.curves);
                }
                known
                    .more
                    .push((round, (edge.clone(), *start, *end), to_edge));
                continue;
            }
            let reached_before = faces.iter().any(|f| f.is(&flat.name))
                || found.iter().any(|(_, f)| f.is(&flat.name));
            if reached_before {
                return Err(placed_at(
                    vec![
                        NoticePlace::face(round.to_string()),
                        NoticePlace::face(flat.name.to_string()),
                    ],
                    "the formed bends of the body close a loop: a flat sheet cannot fold into it",
                    format!(
                        "formed bend {round} closes a loop of bends at face {}: a flat sheet \
                         cannot fold into it",
                        flat.name
                    ),
                ));
            }
            found.push((
                Formed {
                    face: round,
                    axis_point: origin,
                    axis,
                    radius,
                    from: i,
                    to: 0,
                    from_edge: (edge.clone(), *start, *end),
                    to_edge,
                    more: Vec::new(),
                },
                flat,
            ));
        }
        for (mut bend, flat) in found {
            bend.to = faces.len();
            faces.push(flat);
            bends.push(bend);
        }
    }
    if bends.is_empty() {
        return Ok(None);
    }
    Ok(Some(Reached { faces, bends }))
}

/// Whether the flat faces `a` and `b` lie in one plane, facing the same
/// way (mitcad#4602): pieces of one panel.
fn coplanar(a: &Face, b: &Face) -> bool {
    norm(cross(a.normal, b.normal)) <= PARALLEL
        && dot(a.normal, b.normal) > 0.0
        && dot(sub(b.origin, a.origin), a.normal).abs() <= NEAR
}

/// Whether the cylinder `surface` lies about the axis through `point`
/// along the unit `axis`, with the radius `radius`.
fn coaxial(surface: &SurfaceGeometry, point: V3, axis: V3, radius: f64) -> bool {
    let SurfaceGeometry::Cylinder {
        origin,
        axis: other,
        radius: r,
    } = surface
    else {
        return false;
    };
    let Ok(other) = unit(*other) else {
        return false;
    };
    norm(cross(other, axis)) <= PARALLEL
        && off_axis(*origin, point, axis) <= NEAR
        && (r - radius).abs() <= NEAR
}

/// The wall of a formed bend: the distance from its front cylinder to the
/// nearest cylinder about the same axis on the material's side, or none.
fn wall<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    bend: &Formed,
    outside: bool,
) -> Result<Option<f64>, String> {
    let mut best: Option<f64> = None;
    for (_, surface) in ctx.kernel.face_geometries(shape).map_err(kernel_error)? {
        let SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        } = surface
        else {
            continue;
        };
        let Ok(axis) = unit(axis) else { continue };
        if norm(cross(axis, bend.axis)) > PARALLEL
            || off_axis(origin, bend.axis_point, bend.axis) > NEAR
        {
            continue;
        }
        // The material lies inside an outside front, outside an inside one.
        let depth = if outside {
            bend.radius - radius
        } else {
            radius - bend.radius
        };
        if depth > NEAR && best.is_none_or(|b| depth < b) {
            best = Some(depth);
        }
    }
    Ok(best)
}

/// A bend placed from its faces, before the bends are made.
struct Placed {
    from: PanelId,
    to: PanelId,
    from_piece: CurvePieceRef,
    /// The piece of the panel after it along its tangent line.
    to_piece: CurvePieceRef,
    /// The panels' pieces along the tangent lines of the bend's other
    /// pieces (mitcad#4514): before it, after it.
    more: Vec<(CurvePieceRef, CurvePieceRef)>,
    port: PortFrame,
    metrics: BendMetrics,
    cylinder: CylinderEmbedding,
    /// The radius of the cylinder on the front's other side.
    back: f64,
}

/// What a formed bend's strip was developed from (mitcad#3830): its two
/// cylinders' radii, its sweep (radians) and the mean of its two tangent
/// lines' lengths (or, for a strip developed from the body's faces, its
/// area over its developed width, mitcad#4514), so that each cylinder's
/// area is `radius sweep length` when the bend is the strip between its
/// flat faces' edges.
struct Developed {
    /// The bend this formed bend became.
    id: BendId,
    /// Its front cylinder's faces (one, or the pieces of a bend split by a
    /// hole or cut-out across it).
    faces: Vec<String>,
    axis_point: V3,
    axis: V3,
    radii: [f64; 2],
    sweep: f64,
    length: f64,
    /// Whether a rip ends it short of its cylinders (mitcad#4088): the
    /// body's bend runs on past it, so its faces cover more than its strip.
    limited: bool,
}

/// The piece of the panel's boundary along the line `a`..`b`.
fn piece_along(
    state: &SheetState,
    panel: PanelId,
    (a, b): (V3, V3),
    bend: &Formed,
) -> Result<CurvePieceRef, String> {
    let boundary = edge_on(state, panel, a, b).map_err(|e| {
        placed_at(
            vec![NoticePlace::face(bend.face.to_string())],
            "a formed bend: a flat face beside it does not end in one whole straight edge along \
             it",
            format!("formed bend {}: {e}", bend.face),
        )
    })?;
    Ok(CurvePieceRef {
        curve: boundary.curve,
        piece: boundary.piece.unwrap_or(0),
    })
}

/// The stretches of a placed bend's tangent lines (mitcad#4514): its sides
/// on the panel before it and on the panel after it, one per piece of its
/// cylinder, each list in the order of their axial coordinates.
fn stretches(
    state: &SheetState,
    p: &Placed,
) -> Result<(Vec<ShapePortSide>, Vec<ShapePortSide>), String> {
    let (before, after) = (chart(state, p.from)?, chart(state, p.to)?);
    let mut s = vec![side(before, &p.from_piece, p.port.to_operation)?];
    let mut m = vec![side(after, &p.to_piece, Isometry2::IDENTITY)?];
    for (a, b) in &p.more {
        s.push(side(before, a, p.port.to_operation)?);
        m.push(side(after, b, Isometry2::IDENTITY)?);
    }
    s.sort_by(|x, y| coverage(x)[0].total_cmp(&coverage(y)[0]));
    m.sort_by(|x, y| coverage(x)[0].total_cmp(&coverage(y)[0]));
    Ok((s, m))
}

/// The axial interval the stretches `sides` span, lower end first.
fn hull(sides: &[ShapePortSide]) -> [f64; 2] {
    sides
        .iter()
        .map(coverage)
        .fold([f64::INFINITY, f64::NEG_INFINITY], |h, c| {
            [h[0].min(c[0]), h[1].max(c[1])]
        })
}

/// The curves of the strips developed from the body's faces
/// (mitcad#4514): bend `n`'s from `STRIP_ENDS + 100 n`, at most 100.
const STRIP_ENDS: u32 = 4_000_000;

/// How far apart (mm) the ends of a bend face's edges may lie and still
/// meet, an edge's ends from a tangent line and still lie on it, and an
/// end from the straight line between its tangent lines' ends and still be
/// that line (mitcad#4514): the `.ipt` import's geometric tolerance
/// (mitcad#224), within which approximated curves meet.
const JOIN: f64 = 0.01;

/// The two sides of one stretch of a formed bend: the axial intervals along
/// its stationary and along its moving tangent line.
type StretchSides = ([f64; 2], [f64; 2]);

/// The stretches of its tangent line that the panel `patch` meets a bend
/// along (mitcad#8124): the axial intervals of its straight boundary edges
/// on the line, in the bend's coordinates (`to_axial`, the line at 0).
fn joints(patch: &SheetPatch, to_axial: Isometry2) -> Vec<[f64; 2]> {
    patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
        .filter_map(|e| {
            let (a, b) = line(e).ok()?;
            let (a, b) = (to_axial.point(a), to_axial.point(b));
            (a[0].abs() <= JOIN && b[0].abs() <= JOIN).then(|| [a[1].min(b[1]), a[1].max(b[1])])
        })
        .collect()
}

/// The strip of formed bend `n` as the body has it (mitcad#4514): the
/// faces of `shape` on its front cylinder (`cylinder` the bend's chart,
/// `radius` the front's, `width` the strip's developed width) as the
/// kernel develops them into the chart, exactly (no curve sampled or
/// approximated). For each stretch of its tangent lines (`ends`: a
/// [`StretchSides`] per piece of a bend split by a hole or cut-out across
/// it), the region between the two
/// tangent lines and the faces' edges from the lower ends of the two to
/// each other and from the upper ends to each other: the ends of the body's
/// bend, however they run (in oblique pieces, or cut on a plane across the
/// bend, as two flanges' bends at a mitred corner are). A bend that runs on
/// past the end of a flat face (mitcad#8124) has the edge of its cylinder
/// along the tangent line there free: it belongs to the strip's end, not to
/// its side. Such a piece is a line exactly on the tangent line, however the
/// body stores it ([`runs_on`]). It is told from the side by where the panels meet the
/// line (`joints`: [`joints`] on the stationary and on the moving line); one
/// that a panel meets outside `ends` is no free edge, and the walk stops
/// there. Its sides are the
/// strip's curves `43 + 100 n` (stationary) and `41 + 100 n` (moving), the
/// k-th stretch their piece k, its ends the curves `40 + 100 n` and `42 +
/// 100 n` and from `STRIP_ENDS + 100 n` on. The edges' ends are moved onto
/// each other and onto the tangent lines' ends where they lie within
/// [`JOIN`] (a line's ends, a spline's end poles); holes inside the bend
/// stay out, for [`holes_in_bends`].
///
/// None where the kernel cannot develop the faces, where they do not run
/// between the tangent lines' ends, and for an unsplit bend whose two ends
/// are each straight between its tangent lines' ends (within [`JOIN`]):
/// the strip [`convert`] has always made is that one.
fn body_strip<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    (cylinder, radius, width): (&CylinderEmbedding, f64, f64),
    n: usize,
    (ends, joints): (&[StretchSides], &[Vec<[f64; 2]>; 2]),
) -> Option<Vec<MaterialRegion>> {
    use crate::sheet::{BoundedCurve2Ext, MaterialRegionExt};
    use crate::sketch::geometry::dist;
    let faces = ctx
        .kernel
        .sheet_cylinder_footprint(shape, cylinder, radius, NEAR)
        .ok()?;
    let low = ends
        .iter()
        .map(|(s, m)| s[0].min(m[0]))
        .fold(f64::INFINITY, f64::min)
        - JOIN;
    let high = ends
        .iter()
        .map(|(s, m)| s[1].max(m[1]))
        .fold(f64::NEG_INFINITY, f64::max)
        + JOIN;
    // The edges of the faces between the tangent lines and along them:
    // each with its two ends.
    let mut edges: Vec<(SegmentGeometry, [f64; 2], [f64; 2])> = Vec::new();
    for face in faces {
        let mut mine = Vec::new();
        let (mut within, mut along) = (true, false);
        for e in face {
            let (a, b) = BoundedCurve2::from_geometry(e.geometry.clone())
                .and_then(|c| c.ends())
                .ok()?;
            for q in [a, b] {
                within &= q[0] >= -JOIN && q[0] <= width + JOIN;
                along |= q[1] >= low && q[1] <= high;
            }
            mine.push((e.geometry, a, b));
        }
        if within && along {
            edges.extend(mine);
        }
    }
    let on = |q: [f64; 2], u: f64| (q[0] - u).abs() <= JOIN;
    // The edges along the tangent lines: which line (0 the stationary one,
    // 1 the moving one).
    let along: Vec<Option<usize>> = edges
        .iter()
        .map(|(_, a, b)| [0.0, width].iter().position(|&u| on(*a, u) && on(*b, u)))
        .collect();
    // Those a panel meets are the strip's sides. The others are free, where
    // the bend runs on past the panel's end (mitcad#8124): parts of its ends.
    let shared = |line: usize, a: f64, b: f64| {
        let (low, high) = (a.min(b), a.max(b));
        joints[line]
            .iter()
            .any(|j| high.min(j[1]) - low.max(j[0]) > JOIN)
            || ends.iter().any(|(s, m)| {
                let side = if line == 0 { s } else { m };
                low >= side[0] - JOIN && high <= side[1] + JOIN
            })
    };
    let mut used: Vec<bool> = edges
        .iter()
        .zip(&along)
        .map(|((_, a, b), line)| line.is_some_and(|line| shared(line, a[1], b[1])))
        .collect();
    // The edges from `from` to `to` end to end, each with whether it runs
    // from its end to its start.
    let mut walk = |from: [f64; 2], to: [f64; 2]| -> Option<Vec<(usize, bool)>> {
        let mut at = from;
        let mut chain = Vec::new();
        while chain.is_empty() || dist(at, to) > JOIN {
            if chain.len() >= 100 {
                return None;
            }
            let (k, reversed) = (0..edges.len())
                .filter(|&k| !used[k])
                .flat_map(|k| [(k, false), (k, true)])
                .map(|(k, r)| {
                    let first = if r { edges[k].2 } else { edges[k].1 };
                    (dist(first, at), k, r)
                })
                .filter(|(d, _, _)| *d <= JOIN)
                .min_by(|x, y| x.0.total_cmp(&y.0))
                .map(|(_, k, r)| (k, r))?;
            used[k] = true;
            at = if reversed { edges[k].1 } else { edges[k].2 };
            chain.push((k, reversed));
        }
        Some(chain)
    };
    let id = |slot: u32| SheetCurveId::Generated {
        feature: ctx.uid,
        slot,
    };
    let base = 100 * n as u32;
    let mut next = STRIP_ENDS + base;
    let mut straight = true;
    let mut regions = Vec::new();
    for (k, (s, m)) in ends.iter().enumerate() {
        let (from_low, to_low) = ([0.0, s[0]], [width, m[0]]);
        let (from_high, to_high) = ([0.0, s[1]], [width, m[1]]);
        let lower = walk(from_low, to_low)?;
        let upper = walk(from_high, to_high)?;
        // A chain whose edges all keep to the straight line between its
        // ends (an end the import stored in pieces, or approximated).
        let keeps_straight = |chain: &[(usize, bool)], from: [f64; 2], to: [f64; 2]| {
            let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
            let length = dx.hypot(dy);
            length > 0.0
                && chain.iter().all(|(k, _)| {
                    let Ok(curve) = BoundedCurve2::from_geometry(edges[*k].0.clone()) else {
                        return false;
                    };
                    let (t0, t1) = (curve.range.first, curve.range.last);
                    (0..=8).all(|i| {
                        curve
                            .point(t0 + (t1 - t0) * f64::from(i) / 8.0)
                            .is_ok_and(|q| {
                                ((q[0] - from[0]) * dy - (q[1] - from[1]) * dx).abs() / length
                                    <= JOIN
                            })
                    })
                })
        };
        straight &=
            keeps_straight(&lower, from_low, to_low) && keeps_straight(&upper, from_high, to_high);
        // The chain's edges with their ends moved onto the joints between
        // them, from `from` to `to`.
        let mut segments: Vec<SheetSegment> = Vec::new();
        let mut chained = |chain: &[(usize, bool)],
                           from: [f64; 2],
                           to: [f64; 2],
                           first: Option<u32>,
                           segments: &mut Vec<SheetSegment>|
         -> Option<()> {
            let mut points = vec![from];
            for pair in chain.windows(2) {
                let (j, rj) = pair[0];
                let (l, rl) = pair[1];
                let end = if rj { edges[j].1 } else { edges[j].2 };
                let start = if rl { edges[l].2 } else { edges[l].1 };
                points.push([(end[0] + start[0]) / 2.0, (end[1] + start[1]) / 2.0]);
            }
            points.push(to);
            // A free piece of a tangent line lies on that line: both its ends
            // exactly, so that the bend's record finds it there
            // (`bend_strip`).
            let free: Vec<Option<f64>> = chain
                .iter()
                .map(|(k, _)| {
                    along[*k]
                        .map(|line| [0.0, width][line])
                        .filter(|u| runs_on(&edges[*k].0, *u))
                })
                .collect();
            for (i, u) in free.iter().enumerate() {
                if let Some(u) = u {
                    points[i][0] = *u;
                    points[i + 1][0] = *u;
                }
            }
            // The end's own curve is the first across the bend, after a free
            // piece of the tangent line.
            let across = chain
                .iter()
                .position(|(k, _)| along[*k].is_none())
                .unwrap_or(0);
            for (i, (k, reversed)) in chain.iter().enumerate() {
                let (a, b) = (points[i], points[i + 1]);
                let (start, end) = if *reversed { (b, a) } else { (a, b) };
                let slot = match first {
                    Some(slot) if i == across => slot,
                    _ => {
                        next += 1;
                        if next >= STRIP_ENDS + base + 100 {
                            return None;
                        }
                        next
                    }
                };
                let geometry = if free[i].is_some() {
                    SegmentGeometry::Line { start, end }
                } else {
                    snapped(&edges[*k].0, start, end)?
                };
                segments.push(SheetSegment {
                    id: id(slot),
                    geometry,
                });
            }
            Some(())
        };
        let (first_low, first_high) = if k == 0 {
            (Some(40 + base), Some(42 + base))
        } else {
            (None, None)
        };
        chained(&lower, from_low, to_low, first_low, &mut segments)?;
        segments.push(SheetSegment {
            id: id(41 + base),
            geometry: SegmentGeometry::Line {
                start: to_low,
                end: to_high,
            },
        });
        // The upper chain from its moving end back to its stationary one.
        let mut back = Vec::new();
        chained(&upper, from_high, to_high, first_high, &mut back)?;
        back.reverse();
        segments.extend(back);
        segments.push(SheetSegment {
            id: id(43 + base),
            geometry: SegmentGeometry::Line {
                start: from_high,
                end: from_low,
            },
        });
        let mut region = MaterialRegion::from_legacy(&SheetRegion {
            loops: vec![SheetLoop { segments }],
        })
        .ok()?;
        for edge in region.loops.iter_mut().flat_map(|l| &mut l.edges) {
            if edge.piece.curve == id(41 + base) || edge.piece.curve == id(43 + base) {
                edge.piece.piece = k as u32;
            }
        }
        orient(&mut region).ok()?;
        regions.push(region);
    }
    if straight && ends.len() == 1 {
        return None;
    }
    Some(regions)
}

/// `geometry` with its own start moved exactly onto `start` and its end
/// onto `end` (mitcad#4514): a line's ends, a spline's end poles (where
/// they are its ends); another curve only where its ends already lie
/// there.
fn snapped(geometry: &SegmentGeometry, start: [f64; 2], end: [f64; 2]) -> Option<SegmentGeometry> {
    use crate::sheet::BoundedCurve2Ext;
    use crate::sketch::geometry::dist;
    let (a, b) = BoundedCurve2::from_geometry(geometry.clone())
        .and_then(|c| c.ends())
        .ok()?;
    match geometry {
        SegmentGeometry::Line { .. } => Some(SegmentGeometry::Line { start, end }),
        SegmentGeometry::BSpline {
            poles,
            periodic: false,
            ..
        } if poles.len() >= 2
            && dist(poles[0], a) <= 1e-9
            && dist(poles[poles.len() - 1], b) <= 1e-9 =>
        {
            let mut moved = geometry.clone();
            if let SegmentGeometry::BSpline { poles, .. } = &mut moved {
                let last = poles.len() - 1;
                poles[0] = start;
                poles[last] = end;
            }
            Some(moved)
        }
        _ => (dist(a, start) <= crate::sheet::TOLERANCE / 2.0
            && dist(b, end) <= crate::sheet::TOLERANCE / 2.0)
            .then(|| geometry.clone()),
    }
}

/// Whether an edge of a bend's face whose ends lie on the tangent line at `u`
/// runs along it (within [`JOIN`]), in whatever form the body stores it: a
/// line, or a spline whose poles, and so all of it, keep to the line (a
/// round's edge may have such a parameter curve, mitcad#8124).
fn runs_on(geometry: &SegmentGeometry, u: f64) -> bool {
    match geometry {
        SegmentGeometry::Line { .. } => true,
        SegmentGeometry::BSpline { poles, .. } => poles.iter().all(|p| (p[0] - u).abs() <= JOIN),
        _ => false,
    }
}

/// The sheet of the faces reached across formed bends: the panels placed
/// from the picked face's chart in `state` (its curves `slot` on), the
/// bends between them, checked against the body.
pub(super) fn convert<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    (d, shape): (&SheetConvertDef<f64>, &K::Shape),
    mut state: SheetState,
    rules: &SheetRulesDef<f64>,
    reached: Reached,
    mut slot: u32,
) -> Result<FeatureOutput<K::Shape>, String> {
    let uid = ctx.uid;
    let t = rules.thickness;
    let gap = d.corner_gap.unwrap_or(t);
    if !gap.is_finite() || gap < 0.0 {
        return Err("the corner gap must not be negative".into());
    }
    let miter = d.miter.unwrap_or_default();
    let mode = d.countersinks.unwrap_or_default();
    let Reached { mut faces, bends } = reached;
    // Hardware and formed features set aside, countersunk holes developed
    // at one diameter (mitcad#4088): the panels' holes as the sheet takes
    // them, the picked face's chart again where its own changed.
    let axes: Vec<(FaceName, V3, V3)> = bends
        .iter()
        .flat_map(|b| {
            std::iter::once(&b.face)
                .chain(b.more.iter().map(|(f, _, _)| f))
                .map(|f| (f.clone(), b.axis_point, b.axis))
        })
        .collect();
    let aside = super::aside::analyse(ctx, shape, &faces, &axes, t, mode)?;
    for (face, curves) in faces.iter_mut().zip(&aside.curves) {
        if let Some(curves) = curves {
            face.curves = curves.clone();
        }
    }
    if aside.curves.first().is_some_and(Option::is_some) {
        let (frame, _) = plane(&state.charts[0])?;
        state.charts[0].regions = vec![outline(&faces[0], &frame, uid, &mut slot)?];
    }
    let mut placed: Vec<Placed> = Vec::new();
    for bend in &bends {
        let places = vec![NoticePlace::face(bend.face.to_string())];
        let from = &faces[bend.from];
        let to = &faces[bend.to];
        // The axis behind the front: the front is the bend's outside.
        let outside = dot(sub(bend.axis_point, from.origin), from.normal) < 0.0;
        let Some(depth) = wall(ctx, shape, bend, outside)? else {
            return Err(placed_at(
                places,
                "a formed bend has no cylindrical face about the same axis on its other side: \
                 the body is not a sheet of even thickness there",
                format!(
                    "formed bend {} has no cylindrical face about the same axis on its other \
                     side: the body is not a sheet of even thickness there",
                    bend.face
                ),
            ));
        };
        if (depth - t).abs() > NEAR {
            return Err(placed_at(
                places,
                format!(
                    "a formed bend's wall is {depth:.4} mm thick between its two cylindrical \
                     faces, but the rules' thickness is {t} mm: choose rules of the body's \
                     thickness"
                ),
                format!(
                    "formed bend {}: its wall is {depth:.4} mm thick between its two cylindrical \
                     faces, but the rules' thickness is {t} mm: choose rules of the body's \
                     thickness",
                    bend.face
                ),
            ));
        }
        let radius = if outside {
            bend.radius - t
        } else {
            bend.radius
        };
        if let Some(own) = d.radius
            && (own - radius).abs() > NEAR
        {
            return Err(placed_at(
                places,
                format!(
                    "a formed bend has an inside radius of {radius:.4} mm, which the sheet keeps: \
                     turn Own Bend Radius off or give it that radius"
                ),
                format!(
                    "formed bend {} has an inside radius of {radius:.4} mm, which the sheet \
                     keeps: turn the own bend radius off or give it that radius",
                    bend.face
                ),
            ));
        }
        let from_id = PanelId {
            feature: uid,
            slot: bend.from as u32,
        };
        let to_id = PanelId {
            feature: uid,
            slot: bend.to as u32,
        };
        let from_piece = piece_along(&state, from_id, (bend.from_edge.1, bend.from_edge.2), bend)?;
        let boundary = BoundaryRef {
            panel: from_id,
            curve: from_piece.curve.clone(),
            piece: Some(from_piece.piece),
            range: None,
            at: None,
        };
        let port = port_frame(&state, &boundary)?;
        // Which way the face after the bend runs from it.
        let away = into_face(to, bend.to_edge.1, bend.to_edge.2, uid)?.ok_or_else(|| {
            placed_at(
                places.clone(),
                "a formed bend: the flat face after it does not run from it",
                format!(
                    "formed bend {}: face {} does not run from it",
                    bend.face, to.name
                ),
            )
        })?;
        let mut angle = dot(away, port.n).atan2(dot(away, port.m));
        // A return fold (mitcad#3830): the face after the bend runs straight
        // back along the one before it, the open hem of a flange: one bend
        // of 180 degrees to the side of its axis, whose inside radius is
        // half the gap between the two walls (`hem_steps`). Which way
        // `atan2` names the half turn says nothing: the axis's side does.
        if std::f64::consts::PI - angle.abs() <= 1e-6 {
            angle = if outside {
                std::f64::consts::PI
            } else {
                -std::f64::consts::PI
            };
        }
        if angle.abs() <= 1e-6 || (angle > 0.0) != outside {
            return Err(placed_at(
                places,
                "a formed bend does not turn between its flat faces by an angle of more than 0 \
                 and at most 180 degrees about its axis",
                format!(
                    "formed bend {} does not turn between its flat faces by an angle of more \
                     than 0 and at most 180 degrees about its axis",
                    bend.face
                ),
            ));
        }
        let metrics = BendMetrics::new(angle, Some(radius), rules)?;
        if (metrics.radius - radius).abs() > NEAR {
            return Err(placed_at(
                places,
                format!(
                    "the rules bend with an inside radius of {:.4} mm, but the formed bend has \
                     {radius:.4} mm: choose rules that bend with the body's radius",
                    metrics.radius
                ),
                format!(
                    "the rules bend with an inside radius of {:.4} mm, but formed bend {} has \
                     {radius:.4} mm: choose rules that bend with the body's radius",
                    metrics.radius, bend.face
                ),
            ));
        }
        let constructed = construction(&port, 0.0, 0.0, &metrics);
        if off_axis(constructed.cylinder.centre, bend.axis_point, bend.axis) > NEAR {
            return Err(placed_at(
                places,
                "a formed bend is not where its flat faces put it: they do not touch it along \
                 its tangent lines",
                format!(
                    "formed bend {} is not where its flat faces put it: they do not touch it \
                     along its tangent lines",
                    bend.face
                ),
            ));
        }
        let SheetEmbedding::Plane { front_frame, .. } = &constructed.moving else {
            return Err("a bend's moving panel is not planar".into());
        };
        // One region for each piece of a panel a cut-out splits
        // (mitcad#4602).
        let regions = outlines(to, front_frame, uid, &mut slot)?;
        state.charts.push(SheetPatch {
            domain: SheetDomainRef::Panel(to_id),
            regions,
            embedding: constructed.moving.clone(),
        });
        // Read before the rips cut the panels (mitcad#4088).
        let to_piece = piece_along(&state, to_id, (bend.to_edge.1, bend.to_edge.2), bend)?;
        let mut more = Vec::new();
        for (_, (_, a, b), (_, c, e)) in &bend.more {
            more.push((
                piece_along(&state, from_id, (*a, *b), bend)?,
                piece_along(&state, to_id, (*c, *e), bend)?,
            ));
        }
        placed.push(Placed {
            from: from_id,
            to: to_id,
            from_piece,
            to_piece,
            more,
            port,
            metrics,
            cylinder: constructed.cylinder,
            back: if outside {
                bend.radius - depth
            } else {
                bend.radius + depth
            },
        });
    }
    // Walls that meet without a bend between them, ripped apart there
    // (mitcad#4088): each panel cut to what it keeps to, each place where
    // two were cut apart recorded as a corner gap (mitcad#2098).
    let at: Vec<super::contacts::BendAt> = bends
        .iter()
        .map(|b| super::contacts::BendAt {
            face: b.face.clone(),
            axis_point: b.axis_point,
            axis: b.axis,
            from: b.from,
            to: b.to,
        })
        .collect();
    let contacts = super::contacts::find(ctx, shape, (&faces, &at), (t, gap, miter), &d.rips)?;
    let mut clips = CLIPS;
    for contact in &contacts {
        let places = contact.places();
        for (panel, walls, _) in &contact.walls {
            let id = PanelId {
                feature: uid,
                slot: *panel as u32,
            };
            for keep in walls {
                clip(ctx, &mut state, id, (keep, t), clips, &places)?;
                clips += 4;
            }
        }
        if let Some(panels) = contact.panels {
            state.gaps.push(crate::sheet::SheetGap {
                panels: panels.map(|i| PanelId {
                    feature: uid,
                    slot: i as u32,
                }),
                line: contact.ends,
                width: gap,
            });
        }
    }
    // As far as the rips let each bend run (mitcad#4088): each of its
    // tangent lines as far as the bend's whole section there keeps to what
    // the panels cut there keep to, its ends straight between them in the
    // development (a helix on its cylinders, as mitcad#3830's ends) where
    // every section between keeps to it too, else square where all its
    // material does ([`bend_limit`]). Each panel's tangent line past that
    // end is cut back the Corner Gap (a relief), so that it ends with the
    // bend. All the panels are cut before any bend is made, so that each
    // bend's sides are read as the other bends' reliefs left them.
    let mut limited_bends: Vec<bool> = Vec::new();
    for (n, (bend, p)) in bends.iter().zip(&placed).enumerate() {
        let places = vec![NoticePlace::face(bend.face.to_string())];
        let (before, after) = stretches(&state, p)?;
        let (s, m) = (hull(&before), hull(&after));
        let keeps: Vec<Keep> = contacts
            .iter()
            .flat_map(|c| c.keeps_of(n, bend.from, bend.to))
            .collect();
        let sweep = p.metrics.angle.abs();
        let never = || {
            placed_at(
                places.clone(),
                "where walls of the sheet meet without a bend, the rip would take all of a formed \
                 bend; make the Corner Gap smaller",
                format!(
                    "formed bend {}: a rip where walls meet without a bend would take all of it; \
                     make the corner gap smaller",
                    bend.face
                ),
            )
        };
        // The axial interval each limit leaves.
        let bounded = |limit: Limit, at: &mut [f64; 2]| -> Result<(), String> {
            match limit {
                Limit::Lower(v) => at[0] = at[0].max(v),
                Limit::Upper(v) => at[1] = at[1].min(v),
                Limit::Free => {}
                Limit::Never => return Err(never()),
            }
            Ok(())
        };
        let open = [f64::NEG_INFINITY, f64::INFINITY];
        let (mut first, mut last, mut square) = (open, open, open);
        for keep in &keeps {
            bounded(section_limit(&p.cylinder, t, keep, 0.0), &mut first)?;
            bounded(section_limit(&p.cylinder, t, keep, sweep), &mut last)?;
            bounded(bend_limit(&p.cylinder, t, keep), &mut square)?;
        }
        let within = |c: [f64; 2], l: [f64; 2]| [c[0].max(l[0]), c[1].min(l[1])];
        let (mut s2, mut m2) = (within(s, first), within(m, last));
        // Every section between the two tangent lines within the straight
        // ends.
        let straight = (1..STATIONS).all(|k| {
            let f = k as f64 / STATIONS as f64;
            let mut at = open;
            for keep in &keeps {
                if bounded(section_limit(&p.cylinder, t, keep, sweep * f), &mut at).is_err() {
                    return false;
                }
            }
            let lower = s2[0] + (m2[0] - s2[0]) * f;
            let upper = s2[1] + (m2[1] - s2[1]) * f;
            lower >= at[0] - crate::sheet::TOLERANCE && upper <= at[1] + crate::sheet::TOLERANCE
        });
        if !straight {
            (s2, m2) = (within(s, square), within(m, square));
        }
        let tolerance = crate::sheet::TOLERANCE;
        let limited =
            (0..2).any(|i| (s2[i] - s[i]).abs() > tolerance || (m2[i] - m[i]).abs() > tolerance);
        limited_bends.push(limited);
        if !limited {
            continue;
        }
        if !bend.more.is_empty() {
            return Err(placed_at(
                places,
                "where walls of the sheet meet without a bend, a rip would shorten a formed bend \
                 that a hole or cut-out across it splits; the conversion cannot end such a bend \
                 at a rip",
                format!(
                    "formed bend {}: a rip where walls meet without a bend would shorten it, and \
                     a hole or cut-out across it splits it",
                    bend.face
                ),
            ));
        }
        if s2[1] - s2[0] <= NEAR || m2[1] - m2[0] <= NEAR {
            return Err(placed_at(
                places,
                "where walls of the sheet meet without a bend, the rip leaves no room for a \
                 formed bend; make the Corner Gap smaller",
                format!(
                    "formed bend {}: a rip where walls meet without a bend leaves no room for it; \
                     make the corner gap smaller",
                    bend.face
                ),
            ));
        }
        let reliefs = RELIEFS + 20 * n as u32;
        let past = |c: [f64; 2], c2: [f64; 2]| {
            let mut out = Vec::new();
            if c2[0] > c[0] + crate::sheet::TOLERANCE {
                out.push([c[0] - gap, c2[0]]);
            }
            if c2[1] < c[1] - crate::sheet::TOLERANCE {
                out.push([c2[1], c[1] + gap]);
            }
            out
        };
        // The stationary panel lies before its tangent line (x < 0 in the
        // port's coordinates), the moving one after it (x > 0).
        for (k, [a, b]) in past(s, s2).into_iter().enumerate() {
            let tool = rectangle(uid, reliefs + 4 * k as u32, [-gap, a], [1.0, b])?;
            trim(
                ctx,
                &mut state,
                &[SheetDomainRef::Panel(p.from)],
                SheetTrimOperation::Difference,
                &[tool],
                &[p.port.to_operation],
            )?;
        }
        for (k, [a, b]) in past(m, m2).into_iter().enumerate() {
            let tool = rectangle(uid, reliefs + 8 + 4 * k as u32, [-1.0, a], [gap, b])?;
            trim(
                ctx,
                &mut state,
                &[SheetDomainRef::Panel(p.to)],
                SheetTrimOperation::Difference,
                &[tool],
                &[Isometry2::IDENTITY],
            )?;
        }
    }
    // The bends between the panels, each along its faces' tangent lines as
    // far as each face runs there (mitcad#3830).
    let mut developed: Vec<Developed> = Vec::new();
    for (n, ((bend, p), limited)) in bends.iter().zip(placed).zip(limited_bends).enumerate() {
        let places = vec![NoticePlace::face(bend.face.to_string())];
        let width = p.port.width;
        // Each side's stretches (one, or one per piece of a bend split by a
        // hole or cut-out across it, mitcad#4514) and their interval along
        // the axis, from the stationary tangent line's start (the moving
        // panel's chart runs along the axis from the same point).
        let (stationary, moving) = stretches(&state, &p)?;
        let (s, m) = (hull(&stationary), hull(&moving));
        // Shortened by a rip, its own or the reliefs and cut walls of the
        // bends beside it (mitcad#4088): shorter than the tangent lines the
        // body has, so the body's bend runs on past its strip.
        let shorter = |c: [f64; 2], (_, a, b): &(EdgeName, V3, V3)| {
            c[1] - c[0] < norm(sub(*b, *a)) - crate::sheet::TOLERANCE
        };
        let limited = limited
            || (bend.more.is_empty() && (shorter(s, &bend.from_edge) || shorter(m, &bend.to_edge)));
        if s[1] - s[0] <= NEAR || m[1] - m[0] <= NEAR {
            return Err(placed_at(
                places,
                "a flat face beside a formed bend touches it along no length",
                format!(
                    "a flat face beside formed bend {} touches it along no length",
                    bend.face
                ),
            ));
        }
        // Within the tolerance the seams are paired by, as the rectangle's
        // sides must meet the faces' edges.
        let whole = |c: [f64; 2]| {
            c[0].abs() <= crate::sheet::TOLERANCE && (c[1] - width).abs() <= crate::sheet::TOLERANCE
        };
        // The strip between the two edges: the rectangle the bend has
        // always had where both run its whole length; otherwise its ends
        // join the ends of the two edges, straight in the development (a
        // helix on the bend's surfaces), as a fold's strip ending on edges
        // oblique to its line (mitcad#1424). Its left side (curve
        // `43 + 100 n`) is the stationary tangent line, its right (`41 +
        // 100 n`) the moving one, as the rectangle's.
        //
        // Where the body's bend ends otherwise (mitcad#4514: an end in two
        // oblique pieces, or cut on a plane across the bend, as where two
        // flanges' bends meet at a mitred corner), or a hole or cut-out
        // across it splits it, the strip is the body's own: its front
        // cylinder's faces as the kernel develops them, exactly.
        let a = p.metrics.allowance;
        let ends: Vec<StretchSides> = stationary
            .iter()
            .zip(&moving)
            .map(|(x, y)| (coverage(x), coverage(y)))
            .collect();
        let body_strip = if limited {
            None
        } else {
            let joints = [
                joints(chart(&state, p.from)?, p.port.to_operation),
                joints(chart(&state, p.to)?, Isometry2::IDENTITY),
            ];
            body_strip(
                ctx,
                shape,
                (&p.cylinder, bend.radius, a),
                n,
                (&ends, &joints),
            )
        };
        let length = match &body_strip {
            Some(regions) => {
                let mut area = 0.0;
                for region in regions {
                    area += region_area(region)?;
                }
                area / a
            }
            None => (s[1] - s[0] + m[1] - m[0]) / 2.0,
        };
        let strip = if let Some(regions) = body_strip {
            Some(regions)
        } else if !bend.more.is_empty() {
            return Err(placed_at(
                places,
                "a formed bend split by a hole or cut-out across it cannot be developed from its \
                 faces: the pieces of its cylinder do not end where its flat faces' edges do",
                format!(
                    "formed bend {}, split by a hole or cut-out across it: the pieces of its \
                     cylinder do not end where its flat faces' edges do",
                    bend.face
                ),
            ));
        } else if whole(s) && whole(m) {
            None
        } else {
            Some(vec![polygon(
                ctx.uid,
                40 + 100 * n as u32,
                &[[0.0, s[0]], [a, m[0]], [a, m[1]], [0.0, s[1]]],
            )?])
        };
        developed.push(Developed {
            id: BendId {
                feature: ctx.uid,
                slot: n as u32,
            },
            faces: std::iter::once(&bend.face)
                .chain(bend.more.iter().map(|(f, _, _)| f))
                .map(|f| f.to_string())
                .collect(),
            axis_point: bend.axis_point,
            axis: bend.axis,
            radii: [bend.radius, p.back],
            sweep: p.metrics.angle.abs(),
            length,
            limited,
        });
        add_bend_strip(
            ctx, &mut state, &p.metrics, p.cylinder, stationary, moving, width, strip, n as u32,
        )?;
    }
    // Where the sheet may differ from the body (mitcad#4088): the items set
    // aside, the countersinks developed at one diameter, and about each rip
    // (its edges' box grown by the largest bend's reach, the thickness and
    // the gap, which hold the cut walls, the bends' square ends and their
    // reliefs).
    let mut zones = aside.zones.clone();
    let reach = bends.iter().map(|b| b.radius).fold(0.0, f64::max) + 2.0 * t + gap;
    zones.extend(
        contacts
            .iter()
            .filter_map(|c| super::aside::Zone::around(&c.points, reach)),
    );
    let body = ctx.kernel.mass_properties(shape).map_err(kernel_error)?;
    let plain = state.clone();
    let (output, rebuilt) = published(ctx, state, rules)?;
    if zones.is_empty() && same_solid(&body, &rebuilt) {
        return Ok(output);
    }
    // Where the body is no such sheet, when that can be found. A bend's
    // cylinder that does not cover its strip may have holes or pockets
    // inside it (mitcad#3886): they are cut through the sheet, normal to
    // it, when they are all its faces there lack.
    let mut holes: Option<BendHoles> = None;
    if let Some(why) = not_the_strip(ctx, shape, &developed, &[]) {
        match holes_in_bends(ctx, &plain, rules.thickness, shape) {
            Ok(Some(found)) if not_the_strip(ctx, shape, &developed, &found.areas).is_none() => {
                holes = Some(found);
            }
            _ => {
                // An end cut across a bend at a slant (mitcad#4602: a
                // bend's end on a plane leaning 12.5 degrees from square to
                // both flanges) also keeps its cylinders from being the
                // strip, as does a hole cut straight through a bend along
                // one panel's normal and on into the next panel (its walls
                // there 30 degrees off square); the face cut off square is
                // the cause to name.
                leaning(ctx, shape, &faces, &bends, rules.thickness, &aside.faces)?;
                return Err(why);
            }
        }
    }
    let (output, rebuilt) = match &holes {
        Some(found) => {
            let (output, rebuilt) = published(ctx, found.state.clone(), rules)?;
            // Holes through the bend, normal to it: the sheet exactly.
            if zones.is_empty() && same_solid(&body, &rebuilt) {
                return Ok(output);
            }
            (output, rebuilt)
        }
        None => (output, rebuilt),
    };
    // Faces beside the flat faces a few degrees off square (mitcad#3886).
    let lean = leaning(ctx, shape, &faces, &bends, rules.thickness, &aside.faces)?;
    let Some(crate::features::BodyChange::Set(_, sheet)) = output.changes.first() else {
        return Err("the converted sheet has no shape".into());
    };
    let extra = holes.as_ref().map_or(0.0, |h| h.volume) + lean.wedge;
    let fits = if zones.is_empty() {
        within_edge_tolerance(ctx, shape, sheet, &body, &rebuilt, extra)
    } else {
        // The sheet is the body but in the zones (mitcad#4088), within the
        // slack of the body's edges and the material of the cuts above.
        let slack = ctx
            .kernel
            .changed_volume(&[shape], &[sheet])
            .map_or(0.0, |(_, slack)| slack.max(0.0));
        let allowed = slack + 1e-6 * body.volume.abs().max(1.0) + extra.max(0.0);
        super::aside::explained(ctx, shape, sheet, &zones, allowed)
    };
    if fits {
        aside.warn(ctx, mode);
        if !contacts.is_empty() {
            let n = contacts.len();
            let message = if n == 1 {
                "walls of the sheet that meet without a bend between them are ripped apart by the \
                 Corner Gap at one place, each wall cut there and the bends beside it ending where \
                 the rip lets them"
                    .to_string()
            } else {
                format!(
                    "walls of the sheet that meet without a bend between them are ripped apart by \
                     the Corner Gap at {n} places, each wall cut there and the bends beside it \
                     ending where the rip lets them"
                )
            };
            ctx.warn_at(
                message,
                contacts
                    .iter()
                    .filter_map(|c| super::aside::Zone::around(&c.points, 0.0))
                    .map(|z| NoticePlace::point(z.middle()))
                    .collect(),
            );
        }
        // In words only: the faces the warnings are about are the body's
        // before the conversion, which the sheet replaces.
        if holes.is_some() {
            ctx.warn(
                "a hole or pocket inside a bend does not go through the sheet square to it: the \
                 sheet cuts it through the bend's thickness, square to the material, and the Flat \
                 Pattern develops it at the bend's neutral layer",
            );
        }
        if lean.faces > 0 {
            let degrees = lean.degrees;
            ctx.warn(format!(
                "faces at the edges of the sheet lean up to {degrees:.2} degrees off square to it: \
                 the sheet is cut square to its faces there, along the edges of the picked face's \
                 side"
            ));
        }
        return Ok(output);
    }
    if let Some(why) = lean.refusal {
        return Err(why);
    }
    let (sheet, body) = (rebuilt.volume, body.volume);
    if !zones.is_empty() {
        return Err(placed_at(
            vec![NoticePlace::face(d.face.to_string())],
            "the body is not a sheet of even thickness across its formed bends, besides the walls \
             ripped where they meet, the items set aside and the countersunk holes: faces or \
             walls elsewhere that are not normal to the sheet keep it from converting",
            format!(
                "the body is not a sheet of even thickness behind face {} across its formed \
                 bends outside the rips, items and countersinks the conversion takes (the sheet \
                 {sheet:.3} mm³, the body {body:.3} mm³)",
                d.face
            ),
        ));
    }
    Err(placed_at(
        vec![NoticePlace::face(d.face.to_string())],
        format!(
            "the body is not a sheet of even thickness across its formed bends: the sheet of its \
             flat faces and bends has a volume of {sheet:.3} mm³, the body {body:.3} mm³ (or \
             their centers of mass differ); faces or walls that are not normal to the sheet keep \
             it from converting"
        ),
        format!(
            "the body is not a sheet of even thickness behind face {} across its formed bends: \
             the sheet of its flat faces and bends has a volume of {sheet:.3} mm³, the body \
             {body:.3} mm³ (or their centers of mass differ)",
            d.face
        ),
    ))
}

/// The sections a straight end of a bend shortened by a rip is checked at
/// (mitcad#4088), besides its two tangent lines.
const STATIONS: usize = 16;

/// The axial limit (from the centre of `c`, along its axis) of a bend's
/// section at the angle `theta` from its stationary tangent line, radii `r`
/// to `r + t`, that keeps to `keep` (mitcad#4088): `theta` 0 its
/// stationary tangent line, its sweep its moving one.
fn section_limit(c: &CylinderEmbedding, thickness: f64, keep: &Keep, theta: f64) -> Limit {
    let n = keep.normal;
    let least = dot(n, c.radial_start) * theta.cos() + dot(n, c.angular_direction) * theta.sin();
    let reach = if least < 0.0 {
        (c.inside_radius + thickness) * least
    } else {
        c.inside_radius * least
    };
    let need = keep.offset - dot(n, c.centre) - reach;
    let along = dot(n, c.axis);
    if along > 1e-9 {
        Limit::Lower(need / along)
    } else if along < -1e-9 {
        Limit::Upper(need / along)
    } else if need <= crate::sheet::TOLERANCE {
        Limit::Free
    } else {
        Limit::Never
    }
}

/// The sheet of `state` published, and its mass properties.
fn published<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: SheetState,
    rules: &SheetRulesDef<f64>,
) -> Result<(FeatureOutput<K::Shape>, crate::kernel::MassProperties), String> {
    let output = publish(ctx, state, rules, None)?;
    let Some(crate::features::BodyChange::Set(_, sheet)) = output.changes.first() else {
        return Err("the converted sheet has no shape".into());
    };
    let rebuilt = ctx.kernel.mass_properties(sheet).map_err(kernel_error)?;
    Ok((output, rebuilt))
}

/// Whether the rebuilt `sheet` is the body `shape` within the tolerance of
/// the body's edges, where their volumes or centres of mass do not agree
/// exactly (mitcad#3830). A body whose faces are stored trimmed by
/// approximated curves does not close exactly: an imported bend's end cut
/// obliquely across it is stored as a cubic patch whose rails approximate
/// the bend's arcs, up to 0.05 mm inside its cylinders, and its edges
/// carry that tolerance. The faces' integrals then miss the strips along
/// those edges, by an amount that grows with their distance from the point
/// they are integrated about (a cover's four such ends measured 5.9 mm³,
/// 0.014 %, less than its mesh and the sheet). The two are compared as the
/// `.ipt` import compares an item's change with the file's
/// ([`Kernel::changed_volume`], mitcad#235): the faces that differ
/// integrated about one point, within the slack their edges' tolerances
/// leave; and the centres within that slack's share of the moments (at
/// most twice the slack times the body's size over its volume). A body
/// whose edges are exact has no slack and is compared as before; a kernel
/// that cannot tell refuses. `extra` (mm³) is what the sheet may differ by
/// besides (mitcad#3886): the material of the cuts through the bends that
/// stand for holes or pockets inside them, and the wedges between faces
/// leaning a few degrees off square and the square cut that replaces them.
fn within_edge_tolerance<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    sheet: &K::Shape,
    body: &crate::kernel::MassProperties,
    rebuilt: &crate::kernel::MassProperties,
    extra: f64,
) -> bool {
    let Ok((difference, slack)) = ctx.kernel.changed_volume(&[shape], &[sheet]) else {
        return false;
    };
    let volume = body.volume.abs().max(1.0);
    let allowed = slack.max(0.0) + 1e-6 * volume + extra.max(0.0);
    if !difference.is_finite() || difference.abs() > allowed {
        return false;
    }
    let Ok(Some(boxed)) = ctx.kernel.bounding_box(shape) else {
        return false;
    };
    let reach = norm(sub(boxed.max, boxed.min));
    let shift = 2.0 * allowed * reach / volume + 1e-6 * volume.cbrt().max(1.0);
    (0..3).all(|i| (rebuilt.center[i] - body.center[i]).abs() <= shift)
}

/// A formed bend whose cylindrical faces are not the strip between its flat
/// faces' edges (mitcad#3830): a hole or a cut-out in the bend, or ends not
/// cut square across the sheet. Its front face, and the faces of the
/// cylinder on its other side together, must each cover `radius sweep
/// length`, the strip's area at that radius, less what the `holes` inside
/// the bend take from each (mitcad#3886: per bend, from its front and its
/// back cylinder). None where every bend does, or where the kernel cannot
/// measure the faces.
fn not_the_strip<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    developed: &[Developed],
    holes: &[(BendId, [f64; 2])],
) -> Option<String> {
    let areas = ctx.kernel.faces(shape).ok()?;
    let surfaces = ctx.kernel.face_geometries(shape).ok()?;
    for d in developed.iter().filter(|d| !d.limited) {
        let taken = holes
            .iter()
            .find(|(id, _)| *id == d.id)
            .map_or([0.0; 2], |(_, taken)| *taken);
        for (k, radius) in d.radii.into_iter().enumerate() {
            let strip = radius * d.sweep * d.length - taken[k];
            let mut area = 0.0;
            let mut first: Option<String> = None;
            for (names, surface) in &surfaces {
                let mine = if k == 0 {
                    d.faces.iter().any(|f| names.contains(f))
                } else {
                    coaxial(surface, d.axis_point, d.axis, radius)
                };
                if !mine {
                    continue;
                }
                if let Some(info) = areas.iter().find(|f| f.names == *names) {
                    area += info.area;
                }
                if first.is_none() {
                    first = names.first().cloned();
                }
            }
            let Some(name) = first else { continue };
            if (area - strip).abs() > 1e-4 * strip.max(1.0) {
                return Some(placed_at(
                    vec![NoticePlace::face(name.clone())],
                    format!(
                        "a formed bend is not the strip between the edges of its flat faces: a \
                         cylindrical face of it covers {area:.3} mm², the strip {strip:.3} mm²; \
                         a hole or a cut-out in the bend, or ends not cut square across the \
                         sheet, keep it from developing exactly"
                    ),
                    format!(
                        "formed bend {}: cylindrical face {name} covers {area:.3} mm², the strip \
                         between the edges of its flat faces {strip:.3} mm²: a hole or a cut-out \
                         in the bend, or ends not cut square across the sheet",
                        d.faces[0]
                    ),
                ));
            }
        }
    }
    None
}

/// Faces beside the sheet's flat faces may lean off square by at most this
/// much (degrees, mitcad#3886): ends cut a few degrees off square across a
/// bent part (a cut sketched on a wall and made through the whole part) are
/// cut square to the sheet; a face leaning further (a bevelled or
/// chamfered edge) keeps the body from converting.
///
/// The limit stays (mitcad#4668, an end of a bent leg sawn on one plane
/// 12.5 degrees off square across both flanges and the bend): a sheet's
/// side faces are its charts' regions swept through the thickness, normal
/// to the material (a [`crate::sheet::SheetPlanarPatch`] has one region and
/// no angle for its edges), and a cut whose walls are not normal is only an
/// overlay on the solid ([`crate::sheet::SheetOverlayKind::Straight`]),
/// which the Flat Pattern refuses
/// ([`crate::sheet::SheetState::overlay_said`]). Cutting such an end square
/// instead would leave the sheet a wedge of up to the thickness times the
/// lean's tangent short of the body (0.22 of the thickness at 12.5 degrees),
/// so the body is refused, naming the face, rather than converted to a
/// sheet that is not it.
pub(super) const LEAN_DEGREES: f64 = 5.0;

/// The faces beside the sheet's flat faces that lean off square to them by
/// at most [`LEAN_DEGREES`] (mitcad#3886).
#[derive(Default)]
struct Lean {
    /// The largest lean, degrees.
    degrees: f64,
    /// What the sheet may differ from the body by there (mm³): for each
    /// such face the wedge between it and the square cut through the flat
    /// face's edge, half the thickness times its area times the sine of its
    /// lean.
    wedge: f64,
    /// How many faces lean.
    faces: usize,
    /// The refusal of the face that leans most, where the sheet is not the
    /// body within those wedges.
    refusal: Option<String>,
}

/// The faces beside the sheet's flat faces that are not square to them,
/// which no sheet has (mitcad#3830): a plane leaning from the flat face's
/// normal (an edge cut at a slant), a cylinder whose axis is oblique to it
/// (a hole drilled or a corner rounded at a slant; cylinders lying along
/// the face, bends and rounds, are left alone), or a cone (a countersink).
/// A cone or a face leaning more than [`LEAN_DEGREES`] is refused at once;
/// faces leaning less are gathered (mitcad#3886): the sheet is cut square
/// along the flat faces' edges there.
fn leaning<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    faces: &[Face],
    bends: &[Formed],
    thickness: f64,
    aside: &std::collections::BTreeSet<String>,
) -> Result<Lean, String> {
    let mut lean = Lean::default();
    let Ok(edges) = ctx.kernel.edges(shape) else {
        return Ok(lean);
    };
    let areas = ctx.kernel.faces(shape).unwrap_or_default();
    let limit = LEAN_DEGREES.to_radians().sin();
    // Each leaning face once, at its largest lean, with the flat face beside
    // it.
    let mut found: Vec<(FaceName, FaceName, f64)> = Vec::new();
    for flat in faces {
        for info in &edges {
            let Some(name) = &info.name else { continue };
            let Ok(TopoName::Edge(edge)) = name.parse::<TopoName>() else {
                continue;
            };
            let [a, b] = edge.faces();
            // The panel's face or a piece of it (mitcad#4602).
            let (mine, other) = if flat.is(a) {
                (a, b)
            } else if flat.is(b) {
                (b, a)
            } else {
                continue;
            };
            // Items set aside and countersinks (mitcad#4088) are no edges
            // of the sheet.
            if faces.iter().any(|f| f.is(other))
                || bends.iter().any(|b| b.holds(other))
                || aside.contains(&other.to_string())
            {
                continue;
            }
            let Ok(surface) = ctx.kernel.face_geometry(shape, other) else {
                continue;
            };
            // The sine of the angle the face is cut off square; none for a
            // cone.
            let off = match surface {
                SurfaceGeometry::Plane { normal, .. } => match unit(normal) {
                    Ok(n) => Some(dot(n, flat.normal).abs()),
                    Err(_) => continue,
                },
                SurfaceGeometry::Cylinder { axis, .. } => match unit(axis) {
                    Ok(axis) if dot(axis, flat.normal).abs() > PARALLEL => {
                        Some(norm(cross(axis, flat.normal)))
                    }
                    _ => continue,
                },
                SurfaceGeometry::Cone { .. } => None,
                _ => continue,
            };
            let places = vec![
                NoticePlace::face(other.to_string()),
                NoticePlace::face(mine.to_string()),
            ];
            match off {
                Some(sine) if sine > limit => {
                    return Err(off_square(other, mine, sine));
                }
                Some(sine) if sine > 1e-6 => {
                    match found.iter_mut().find(|(f, _, _)| *f == *other) {
                        Some(known) if known.2 < sine => {
                            known.1 = mine.clone();
                            known.2 = sine;
                        }
                        Some(_) => {}
                        None => found.push((other.clone(), mine.clone(), sine)),
                    }
                }
                Some(_) => {}
                None => {
                    return Err(placed_at(
                        places,
                        "a face of the body beside one of its flat faces is cone-shaped (a \
                         countersink): a sheet's edges and holes are cut square to its faces, so \
                         the body is no such sheet there",
                        format!(
                            "face {other} beside face {mine} is cone-shaped (a countersink): a \
                             sheet's edges and holes are cut square to its faces"
                        ),
                    ));
                }
            }
        }
    }
    let mut most = 0.0;
    for (face, flat, sine) in found {
        let name = face.to_string();
        let area = areas
            .iter()
            .find(|f| f.names.contains(&name))
            .map_or(0.0, |f| f.area);
        lean.wedge += 0.5 * thickness * area * sine;
        lean.degrees = lean.degrees.max(sine.min(1.0).asin().to_degrees());
        if sine > most {
            most = sine;
            lean.refusal = Some(off_square(&face, &flat, sine));
        }
        lean.faces += 1;
    }
    Ok(lean)
}

/// The refusal of face `other` beside the flat face `flat`, cut off square
/// to it by the angle whose sine is `sine`.
fn off_square(other: &FaceName, flat: &FaceName, sine: f64) -> String {
    let degrees = sine.min(1.0).asin().to_degrees();
    placed_at(
        vec![
            NoticePlace::face(other.to_string()),
            NoticePlace::face(flat.to_string()),
        ],
        format!(
            "a face of the body beside one of its flat faces is cut {degrees:.2} degrees off \
             square to it: a sheet's edges, holes and rounded corners are cut square to its \
             faces, so the body is no such sheet there"
        ),
        format!(
            "face {other} beside face {flat} is cut {degrees:.2} degrees off square to it: a \
             sheet's edges, holes and rounded corners are cut square to its faces"
        ),
    )
}

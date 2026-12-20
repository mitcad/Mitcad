// SPDX-License-Identifier: MIT
//! Edit Polyline's edits of a polyline (mitcad#5221), shared by the
//! command `pedit`, the polyline grips' options and the model's
//! `drafting_edit_polyline`: closing and opening, joining, the width of
//! every segment, the vertices' edits, fitting and taking a fit off,
//! reversing.
//!
//! A fitted polyline keeps its frame ([`PolylineCurve::frame`]): Fit puts
//! two arcs on each frame segment, tangent where they meet and at the
//! frame's vertices (the tangents a vertex was given, otherwise the
//! direction through its neighbours); Spline puts the points of a
//! quadratic or cubic B-spline with the frame's vertices as its control
//! points (`$SPLINETYPE` 5 or 6, `$SPLINESEGS` points to a frame segment).
//! The vertex edits of a fitted polyline work on its frame and fit it
//! again; Decurve gives the frame back with straight segments.

use mitcad_geom2d::bulge::{BulgePath, BulgeVertex, bulge_of, segment_point};
use mitcad_geom2d::geometry::{
    Nurbs, P2, add, angle_after, clamped_uniform_knots, cross, dist, dot, lerp, line_crossing,
    norm, perp, scale, sub, unit,
};

use serde::{Deserialize, Serialize};

use crate::entity::{EntityKind, Polyline, PolylineCurve, PolylineFit, Vertex};
use crate::handle::Handle;
use crate::header::HeaderVar;
use crate::raw::RawGroup;
use crate::space::{Drafting, SpaceId};

/// How many points a spline fit puts on a frame segment when the drawing
/// has no `$SPLINESEGS`.
pub const SPLINE_SEGMENTS: u32 = 8;

/// How Join closes a gap up to its fuzz distance between two ends
/// (Multiple's Jointype).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinType {
    /// The two end segments run on (or cut back) to where their lines
    /// meet; a straight segment between them where they do not.
    Extend,
    /// A straight segment between the ends.
    Add,
    /// Extend where the end segments' lines meet, otherwise Add.
    Both,
}

/// The polyline a line or an arc becomes, or a polyline's copy; None for
/// another object.
pub fn polyline_from(kind: &EntityKind) -> Option<Polyline> {
    match kind {
        EntityKind::Line(l) => Some(Polyline::new(
            vec![Vertex::at(l.start), Vertex::at(l.end)],
            false,
        )),
        EntityKind::Arc(a) => {
            let sweep = angle_after(a.start_angle, a.end_angle) - a.start_angle;
            let on = |angle: f64| {
                [
                    a.center[0] + a.radius * angle.cos(),
                    a.center[1] + a.radius * angle.sin(),
                ]
            };
            Some(Polyline::new(
                vec![
                    Vertex {
                        bulge: bulge_of(sweep),
                        ..Vertex::at(on(a.start_angle))
                    },
                    Vertex::at(on(a.start_angle + sweep)),
                ],
                false,
            ))
        }
        EntityKind::Polyline(p) => Some(p.clone()),
        _ => None,
    }
}

/// How the polyline is fitted; None when it is not.
pub fn fit_of(p: &Polyline) -> Option<PolylineFit> {
    p.curve
        .as_ref()
        .filter(|c| !c.frame.is_empty())
        .and_then(|c| c.fit)
}

/// The vertices the vertex edits work on: a fitted polyline's frame,
/// otherwise its own vertices.
pub fn frame(p: &Polyline) -> &[Vertex] {
    match &p.curve {
        Some(c) if c.fit.is_some() && !c.frame.is_empty() => &c.frame,
        _ => &p.vertices,
    }
}

/// The tangent a frame's vertex was given (radians); None for none.
pub fn tangent(p: &Polyline, i: usize) -> Option<f64> {
    p.curve
        .as_ref()
        .and_then(|c| c.tangents.get(i).copied().flatten())
}

/// A polyline's frame as the vertex edits change it.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub vertices: Vec<Vertex>,
    /// A tangent for each vertex, None where it has none.
    pub tangents: Vec<Option<f64>>,
    pub closed: bool,
}

impl Frame {
    /// How many segments it has.
    pub fn segments(&self) -> usize {
        match self.vertices.len() {
            0 | 1 => 0,
            n if self.closed => n,
            n => n - 1,
        }
    }

    /// Puts a vertex at `i`, without a tangent.
    pub fn insert(&mut self, i: usize, v: Vertex) {
        self.vertices.insert(i, v);
        self.tangents.insert(i, None);
    }

    /// Takes the vertex at `i` away.
    pub fn remove(&mut self, i: usize) {
        self.vertices.remove(i);
        self.tangents.remove(i);
    }
}

/// How many points the spline fit of a polyline put on each frame
/// segment, for fitting it again after an edit of its frame.
fn spline_segments(p: &Polyline) -> u32 {
    let segments = match frame(p).len() {
        0 | 1 => 0,
        n if p.closed => n,
        n => n - 1,
    };
    if segments == 0 {
        return SPLINE_SEGMENTS;
    }
    let points = if p.closed {
        p.vertices.len()
    } else {
        p.vertices.len().saturating_sub(1)
    };
    ((points / segments).max(1)) as u32
}

/// The polyline's frame to edit.
pub fn frame_of(p: &Polyline) -> Frame {
    let vertices = frame(p).to_vec();
    let tangents = (0..vertices.len()).map(|i| tangent(p, i)).collect();
    Frame {
        vertices,
        tangents,
        closed: p.closed,
    }
}

/// Gives a polyline a frame and fits it as `fit` says (`segments`: a
/// spline fit's points to a frame segment).
pub fn set_frame(p: &mut Polyline, frame: Frame, fit: Option<PolylineFit>, segments: u32) {
    let Frame {
        vertices,
        mut tangents,
        closed,
    } = frame;
    p.closed = closed;
    tangents.resize(vertices.len(), None);
    if tangents.iter().all(Option::is_none) {
        tangents.clear();
    }
    let fit = fit.filter(|_| vertices.len() >= 2);
    match fit {
        None => {
            p.vertices = vertices;
            p.curve = (!tangents.is_empty()).then(|| {
                Box::new(PolylineCurve {
                    fit: None,
                    frame: Vec::new(),
                    tangents,
                })
            });
        }
        Some(kind) => {
            p.vertices = match kind {
                PolylineFit::Curve => curve_fit(&vertices, &tangents, closed),
                PolylineFit::Quadratic => spline_fit(&vertices, closed, 2, segments),
                PolylineFit::Cubic => spline_fit(&vertices, closed, 3, segments),
            };
            p.curve = Some(Box::new(PolylineCurve {
                fit: Some(kind),
                frame: vertices,
                tangents,
            }));
        }
    }
}

/// Changes a polyline's frame with `f` and fits it again as it was
/// fitted; what `f` gives.
pub fn edit_frame<R>(p: &mut Polyline, f: impl FnOnce(&mut Frame) -> R) -> R {
    let fit = fit_of(p);
    let segments = spline_segments(p);
    let mut frame = frame_of(p);
    let out = f(&mut frame);
    set_frame(p, frame, fit, segments);
    out
}

/// Close: a segment from the last vertex back to the first.
pub fn close(p: &mut Polyline) {
    edit_frame(p, |f| f.closed = true);
}

/// Open: the closing segment taken away.
pub fn open(p: &mut Polyline) {
    edit_frame(p, |f| f.closed = false);
}

/// Width: one width for every segment.
pub fn set_width(p: &mut Polyline, width: f64) {
    p.width = width.max(0.0);
    let clear = |v: &mut Vertex| {
        v.start_width = 0.0;
        v.end_width = 0.0;
    };
    p.vertices.iter_mut().for_each(clear);
    if let Some(c) = p.curve.as_mut() {
        c.frame.iter_mut().for_each(clear);
    }
}

/// Fit: two arcs on each segment of the frame.
pub fn fit(p: &mut Polyline) {
    let frame = frame_of(p);
    set_frame(p, frame, Some(PolylineFit::Curve), SPLINE_SEGMENTS);
}

/// Spline: the points of a B-spline of the frame (`Quadratic` or
/// `Cubic`), `segments` to a frame segment.
pub fn spline(p: &mut Polyline, kind: PolylineFit, segments: u32) {
    let kind = match kind {
        PolylineFit::Curve => PolylineFit::Cubic,
        k => k,
    };
    let frame = frame_of(p);
    set_frame(p, frame, Some(kind), segments.max(1));
}

/// Decurve: the frame of a fitted polyline back, every segment straight;
/// the tangents kept for a later fit.
pub fn decurve(p: &mut Polyline) {
    let mut frame = frame_of(p);
    for v in &mut frame.vertices {
        v.bulge = 0.0;
    }
    set_frame(p, frame, None, SPLINE_SEGMENTS);
}

/// The vertices of a polyline's path the other way round.
fn reversed_vertices(vertices: &[Vertex], closed: bool) -> Vec<Vertex> {
    let path = path_of_vertices(vertices, closed).reversed();
    vertices_of_path(&path)
}

/// Where the vertex `i` of `n` goes when a path is reversed.
fn reversed_index(i: usize, n: usize, closed: bool) -> usize {
    if closed { (n - i) % n } else { n - 1 - i }
}

/// Reverse: the vertices the other way round (a fitted polyline's frame
/// with them), each tangent turned half a turn.
pub fn reverse(p: &mut Polyline) {
    let closed = p.closed;
    p.vertices = reversed_vertices(&p.vertices, closed);
    if let Some(c) = p.curve.as_mut() {
        let n = if c.frame.is_empty() {
            p.vertices.len()
        } else {
            c.frame.len()
        };
        if !c.frame.is_empty() {
            c.frame = reversed_vertices(&c.frame, closed);
        }
        if !c.tangents.is_empty() && n > 0 {
            let mut tangents = vec![None; n];
            for (i, t) in c.tangents.iter().enumerate().take(n) {
                tangents[reversed_index(i, n, closed)] =
                    t.map(|a| (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU));
            }
            c.tangents = tangents;
        }
    }
}

/// Insert: a vertex at `at` after the frame's vertex `after`, its
/// segment split into two straight ones.
pub fn insert_vertex(p: &mut Polyline, after: usize, at: P2) -> Result<(), String> {
    edit_frame(p, |f| {
        if after >= f.vertices.len() || (!f.closed && after + 1 >= f.vertices.len()) {
            return Err("A vertex is inserted after a vertex that has a next one.".to_string());
        }
        let v = &mut f.vertices[after];
        let middle = 0.5 * (v.start_width + v.end_width);
        let end = v.end_width;
        v.bulge = 0.0;
        v.end_width = middle;
        f.insert(
            after + 1,
            Vertex {
                at,
                bulge: 0.0,
                start_width: middle,
                end_width: end,
            },
        );
        Ok(())
    })
}

/// Move: the frame's vertex `i` to `to`.
pub fn move_vertex(p: &mut Polyline, i: usize, to: P2) -> Result<(), String> {
    edit_frame(p, |f| {
        let v = f.vertices.get_mut(i).ok_or(NO_VERTEX)?;
        v.at = to;
        Ok(())
    })
}

/// The refusal for a vertex number the polyline has not.
const NO_VERTEX: &str = "The polyline has no such vertex.";

/// Remove: the frame's vertex `i` taken away, the segment before it run
/// straight to the next one (a polyline keeps two vertices at least).
pub fn remove_vertex(p: &mut Polyline, i: usize) -> Result<(), String> {
    edit_frame(p, |f| {
        let n = f.vertices.len();
        if i >= n {
            return Err(NO_VERTEX.to_string());
        }
        if n <= 2 {
            return Err("A polyline keeps two vertices at least.".to_string());
        }
        let removed = f.vertices[i].clone();
        f.remove(i);
        let n = n - 1;
        let before = if i > 0 {
            Some(i - 1)
        } else if f.closed {
            Some(n - 1)
        } else {
            None
        };
        if let Some(b) = before {
            let v = &mut f.vertices[b];
            v.bulge = 0.0;
            v.end_width = removed.end_width;
        }
        Ok(())
    })
}

/// Straighten: one straight segment from the frame's vertex `i` to `j`,
/// the vertices between taken away (`i` = `j`: the segment after `i`
/// made straight). A fitted polyline's fit is taken off.
pub fn straighten(p: &mut Polyline, i: usize, j: usize) -> Result<(), String> {
    let mut f = frame_of(p);
    let n = f.vertices.len();
    if i >= n || j >= n {
        return Err(NO_VERTEX.to_string());
    }
    let (i, j) = (i.min(j), i.max(j));
    if i == j {
        if !f.closed && i + 1 >= n {
            return Err("The last vertex has no segment after it.".to_string());
        }
    } else {
        for k in (i + 1..j).rev() {
            f.remove(k);
        }
    }
    f.vertices[i].bulge = 0.0;
    set_frame(p, f, None, SPLINE_SEGMENTS);
    Ok(())
}

/// Break: the segments between the frame's vertices `i` and `j` taken
/// away (`i` = `j`: the polyline split at `i`), a closed polyline opened
/// there; the pieces with a segment at least, each a polyline of its own
/// with the first's properties. A fitted polyline's fit is taken off.
pub fn break_at(p: &Polyline, i: usize, j: usize) -> Result<Vec<Polyline>, String> {
    let f = frame_of(p);
    let n = f.vertices.len();
    if i >= n || j >= n {
        return Err(NO_VERTEX.to_string());
    }
    let (i, j) = (i.min(j), i.max(j));
    let piece = |range: Vec<usize>| -> Option<Polyline> {
        if range.len() < 2 {
            return None;
        }
        let last = range.len() - 1;
        let vertices: Vec<Vertex> = range
            .iter()
            .enumerate()
            .map(|(k, &v)| {
                let mut v = f.vertices[v].clone();
                if k == last {
                    v.bulge = 0.0;
                }
                v
            })
            .collect();
        let tangents: Vec<Option<f64>> = range.iter().map(|&v| f.tangents[v]).collect();
        let mut out = p.clone();
        set_frame(
            &mut out,
            Frame {
                vertices,
                tangents,
                closed: false,
            },
            None,
            SPLINE_SEGMENTS,
        );
        Some(out)
    };
    let pieces: Vec<Polyline> = if f.closed {
        // From `j` round to `i` (from `i` round to itself when they are
        // one).
        piece((j..n).chain(0..=i).collect()).into_iter().collect()
    } else {
        if i == j && (i == 0 || i == n - 1) {
            return Err("An end vertex does not split the polyline.".to_string());
        }
        [piece((0..=i).collect()), piece((j..n).collect())]
            .into_iter()
            .flatten()
            .collect()
    };
    if pieces.is_empty() {
        return Err("Nothing of the polyline would be left.".to_string());
    }
    Ok(pieces)
}

/// Tangent: the direction (radians) a curve fit leaves the frame's
/// vertex `i` in.
pub fn set_tangent(p: &mut Polyline, i: usize, angle: f64) -> Result<(), String> {
    if !angle.is_finite() {
        return Err("The tangent is not a direction.".to_string());
    }
    edit_frame(p, |f| {
        let t = f.tangents.get_mut(i).ok_or(NO_VERTEX)?;
        *t = Some(angle.rem_euclid(std::f64::consts::TAU));
        Ok(())
    })
}

/// Width of a vertex: the start and end width of the segment after the
/// frame's vertex `i` (a constant width first given to every segment).
pub fn set_vertex_width(p: &mut Polyline, i: usize, start: f64, end: f64) -> Result<(), String> {
    if !(start.is_finite() && end.is_finite()) || start < 0.0 || end < 0.0 {
        return Err("A width is zero or more.".to_string());
    }
    let constant = p.width;
    p.width = 0.0;
    edit_frame(p, |f| {
        if constant > 0.0 {
            for v in &mut f.vertices {
                if v.start_width == 0.0 && v.end_width == 0.0 {
                    v.start_width = constant;
                    v.end_width = constant;
                }
            }
        }
        let v = f.vertices.get_mut(i).ok_or(NO_VERTEX)?;
        v.start_width = start;
        v.end_width = end;
        Ok(())
    })
}

/// The polyline grips' Add Vertex at the vertex `i` (of a fitted
/// polyline's frame): a vertex at `at` in the segment after it, or after
/// an open polyline's last vertex the polyline run on to `at`.
pub fn add_vertex_after(p: &mut Polyline, i: usize, at: P2) -> Result<(), String> {
    let n = frame(p).len();
    if i >= n {
        return Err(NO_VERTEX.to_string());
    }
    if !p.closed && i + 1 == n {
        edit_frame(p, |f| {
            let width = f.vertices[i].end_width;
            f.vertices[i].bulge = 0.0;
            f.insert(
                i + 1,
                Vertex {
                    at,
                    bulge: 0.0,
                    start_width: width,
                    end_width: width,
                },
            );
        });
        return Ok(());
    }
    if fit_of(p).is_some() {
        insert_vertex(p, i, at)
    } else {
        add_segment_vertex(p, i, at)
    }
}

/// The middle of the polyline's segment `seg` (its middle grip).
pub fn segment_middle(p: &Polyline, seg: usize) -> Option<P2> {
    let (a, b, bulge) = segment_ends(&p.vertices, p.closed, seg)?;
    Some(segment_point(a, b, bulge, 0.5))
}

/// The arc of the polyline's segment `seg`: its center, radius, and its
/// start and end angles counter-clockwise (from the segment's start vertex
/// for a positive bulge, from its end vertex for a negative one;
/// mitcad#5350). None for a straight segment or one it does not have.
pub fn segment_arc(p: &Polyline, seg: usize) -> Option<(P2, f64, f64, f64)> {
    let (a, b, bulge) = segment_ends(&p.vertices, p.closed, seg)?;
    match mitcad_geom2d::bulge::segment(a, b, bulge) {
        mitcad_geom2d::geometry::Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => Some((center, radius, start, end)),
        _ => None,
    }
}

/// A segment's start, end and bulge.
fn segment_ends(vertices: &[Vertex], closed: bool, seg: usize) -> Option<(P2, P2, f64)> {
    let n = vertices.len();
    let count = match n {
        0 | 1 => 0,
        n if closed => n,
        n => n - 1,
    };
    if seg >= count {
        return None;
    }
    let v = &vertices[seg];
    Some((v.at, vertices[(seg + 1) % n].at, v.bulge))
}

/// The bulge of the arc from `a` through `m` to `b`; 0 when the three are
/// on a line.
pub fn bulge_through(a: P2, m: P2, b: P2) -> f64 {
    let turn = cross(sub(m, a), sub(b, m));
    let size = dist(a, m).max(dist(m, b)).max(dist(a, b));
    if turn.abs() <= 1e-12 * size * size || size <= 0.0 {
        return 0.0;
    }
    let Some(center) = circle_center(a, m, b) else {
        return 0.0;
    };
    // The tangent at `a` points along the arc towards `m`.
    let mut t = perp(unit(sub(a, center)));
    if dot(t, sub(m, a)) < 0.0 {
        t = scale(t, -1.0);
    }
    start_bulge(a, t, b)
}

/// The center of the circle through three points; None on a line.
fn circle_center(a: P2, b: P2, c: P2) -> Option<P2> {
    let d = 2.0 * cross(sub(b, a), sub(c, a));
    if d.abs() <= f64::MIN_POSITIVE {
        return None;
    }
    let (ab, ac) = (sub(b, a), sub(c, a));
    let (lb, lc) = (dot(ab, ab), dot(ac, ac));
    let x = (ac[1] * lb - ab[1] * lc) / d;
    let y = (ab[0] * lc - ac[0] * lb) / d;
    Some(add(a, [x, y]))
}

/// The bulge of the arc that leaves `a` in the direction `t` and ends at
/// `b`.
fn start_bulge(a: P2, t: P2, b: P2) -> f64 {
    let c = sub(b, a);
    let theta = cross(t, c).atan2(dot(t, c));
    let bulge = (0.5 * theta).tan();
    if bulge.is_finite() { bulge } else { 0.0 }
}

/// The polyline grips' Add Vertex on a segment: a vertex at `at` in the
/// segment `seg`, a straight segment split into two straight ones, an
/// arc into two arcs through the new vertex.
pub fn add_segment_vertex(p: &mut Polyline, seg: usize, at: P2) -> Result<(), String> {
    if fit_of(p).is_some() {
        return Err("A fitted polyline's vertices are its frame's.".to_string());
    }
    let (a, b, bulge) = segment_ends(&p.vertices, p.closed, seg).ok_or(NO_SEGMENT)?;
    let (first, second) = if bulge == 0.0 {
        (0.0, 0.0)
    } else {
        split_arc(a, at, b)
    };
    let mut f = frame_of(p);
    let v = &mut f.vertices[seg];
    let middle = 0.5 * (v.start_width + v.end_width);
    let end = v.end_width;
    v.bulge = first;
    v.end_width = middle;
    f.insert(
        seg + 1,
        Vertex {
            at,
            bulge: second,
            start_width: middle,
            end_width: end,
        },
    );
    set_frame(p, f, None, SPLINE_SEGMENTS);
    Ok(())
}

/// The bulges of the two arcs from `a` to `m` and from `m` to `b` on the
/// circle through the three; straight when they are on a line.
fn split_arc(a: P2, m: P2, b: P2) -> (f64, f64) {
    let whole = bulge_through(a, m, b);
    let Some(center) = circle_center(a, m, b).filter(|_| whole != 0.0) else {
        return (0.0, 0.0);
    };
    // The direction of travel round the circle at a point of it.
    let tangent = |p: P2| {
        let t = perp(unit(sub(p, center)));
        if whole > 0.0 { t } else { scale(t, -1.0) }
    };
    (start_bulge(a, tangent(a), m), start_bulge(m, tangent(m), b))
}

/// The refusal for a segment number the polyline has not.
const NO_SEGMENT: &str = "The polyline has no such segment.";

/// The polyline grips' Convert to Arc (`through`: a point the arc goes
/// through) and Convert to Line (None) of the segment `seg`.
pub fn convert_segment(p: &mut Polyline, seg: usize, through: Option<P2>) -> Result<(), String> {
    if fit_of(p).is_some() {
        return Err("A fitted polyline's segments are its fit's.".to_string());
    }
    let (a, b, _) = segment_ends(&p.vertices, p.closed, seg).ok_or(NO_SEGMENT)?;
    let bulge = match through {
        Some(m) => {
            let bulge = bulge_through(a, m, b);
            if bulge == 0.0 {
                return Err("The arc's point is on the segment's line.".to_string());
            }
            bulge
        }
        None => 0.0,
    };
    p.vertices[seg].bulge = bulge;
    Ok(())
}

/// The polyline's middle grip of the segment `seg` stretched to `to`: a
/// straight segment moved by as much with its two vertices, an arc made
/// to run through `to`.
pub fn stretch_segment(p: &mut Polyline, seg: usize, to: P2) -> Result<(), String> {
    if fit_of(p).is_some() {
        return Err("A fitted polyline's segments are its fit's.".to_string());
    }
    let (a, b, bulge) = segment_ends(&p.vertices, p.closed, seg).ok_or(NO_SEGMENT)?;
    let n = p.vertices.len();
    if bulge == 0.0 {
        let shift = sub(to, segment_point(a, b, 0.0, 0.5));
        p.vertices[seg].at = add(a, shift);
        p.vertices[(seg + 1) % n].at = add(b, shift);
    } else {
        p.vertices[seg].bulge = bulge_through(a, to, b);
    }
    Ok(())
}

/// The tangent direction a curve fit takes at the vertex `i` of points
/// without one given: through its neighbours, at an open end the circle's
/// through the end and its two neighbours.
fn auto_tangent(pts: &[P2], i: usize, closed: bool) -> P2 {
    let n = pts.len();
    let chord = |a: usize, b: usize| unit(sub(pts[b], pts[a]));
    if n == 2 {
        return chord(0, 1);
    }
    if closed || (i > 0 && i + 1 < n) {
        let prev = pts[(i + n - 1) % n];
        let next = pts[(i + 1) % n];
        let a = unit(sub(pts[i], prev));
        let b = unit(sub(next, pts[i]));
        let s = add(a, b);
        if norm(s) < 1e-12 { b } else { unit(s) }
    } else if i == 0 {
        let t = auto_tangent(pts, 1, false);
        let c = chord(0, 1);
        sub(scale(c, 2.0 * dot(t, c)), t)
    } else {
        let t = auto_tangent(pts, n - 2, false);
        let c = chord(n - 2, n - 1);
        sub(scale(c, 2.0 * dot(t, c)), t)
    }
}

/// Two arcs from `p0` (leaving in `t0`) to `p1` (arriving in `t1`),
/// tangent where they meet: the first's bulge, where they meet, the
/// second's bulge. Straight when the tangents run along the chord.
fn biarc(p0: P2, t0: P2, p1: P2, t1: P2) -> (f64, P2, f64) {
    let v = sub(p1, p0);
    let straight = (0.0, lerp(p0, p1, 0.5), 0.0);
    if norm(v) <= 0.0 {
        return straight;
    }
    let t = add(t0, t1);
    let vt = dot(v, t);
    let vv = dot(v, v);
    let k = 2.0 * (1.0 - dot(t0, t1));
    let d = if k.abs() < 1e-12 {
        let vt1 = dot(v, t1);
        if vt1.abs() < 1e-12 {
            return straight;
        }
        vv / (4.0 * vt1)
    } else {
        (-vt + (vt * vt + k * vv).sqrt()) / k
    };
    if !d.is_finite() || d <= 0.0 {
        return straight;
    }
    let mid = scale(add(add(p0, scale(t0, d)), sub(p1, scale(t1, d))), 0.5);
    (
        start_bulge(p0, t0, mid),
        mid,
        -start_bulge(p1, scale(t1, -1.0), mid),
    )
}

/// A curve fit's vertices: two arcs on each frame segment, the widths of
/// the segment shared out between them.
fn curve_fit(frame: &[Vertex], tangents: &[Option<f64>], closed: bool) -> Vec<Vertex> {
    let n = frame.len();
    if n < 2 {
        return frame.to_vec();
    }
    let pts: Vec<P2> = frame.iter().map(|v| v.at).collect();
    let dirs: Vec<P2> = (0..n)
        .map(|i| match tangents.get(i).copied().flatten() {
            Some(a) => [a.cos(), a.sin()],
            None => auto_tangent(&pts, i, closed),
        })
        .collect();
    let spans = if closed { n } else { n - 1 };
    let mut out = Vec::with_capacity(2 * spans + 1);
    for i in 0..spans {
        let j = (i + 1) % n;
        let (b1, mid, b2) = biarc(pts[i], dirs[i], pts[j], dirs[j]);
        let (sw, ew) = (frame[i].start_width, frame[i].end_width);
        let mw = 0.5 * (sw + ew);
        out.push(Vertex {
            at: pts[i],
            bulge: b1,
            start_width: sw,
            end_width: mw,
        });
        out.push(Vertex {
            at: mid,
            bulge: b2,
            start_width: mw,
            end_width: ew,
        });
    }
    if !closed {
        out.push(Vertex {
            bulge: 0.0,
            ..frame[n - 1].clone()
        });
    }
    out
}

/// A spline fit's vertices: `segments` points to a frame segment on the
/// B-spline of `degree` with the frame's vertices as control points
/// (clamped at the ends of an open frame, periodic round a closed one).
fn spline_fit(frame: &[Vertex], closed: bool, degree: usize, segments: u32) -> Vec<Vertex> {
    let n = frame.len();
    if n < 3 {
        return frame
            .iter()
            .map(|v| Vertex {
                bulge: 0.0,
                ..v.clone()
            })
            .collect();
    }
    let degree = degree.clamp(1, n - 1);
    let pts: Vec<P2> = frame.iter().map(|v| v.at).collect();
    let spans = if closed { n } else { n - 1 };
    let count = segments.max(1) as usize * spans;
    let (control, knots) = if closed {
        let mut control = pts.clone();
        control.extend(pts[..degree].iter().copied());
        let knots: Vec<f64> = (0..control.len() + degree + 1).map(|i| i as f64).collect();
        (control, knots)
    } else {
        (pts.clone(), clamped_uniform_knots(n, degree))
    };
    let spline = Nurbs {
        degree,
        control,
        weights: Vec::new(),
        knots,
    };
    let (t0, t1) = spline.domain();
    let width = |f: f64| {
        let s = (f * spans as f64).clamp(0.0, spans as f64);
        let i = (s.floor() as usize).min(spans - 1);
        let v = &frame[i];
        v.start_width + (v.end_width - v.start_width) * (s - i as f64)
    };
    let samples = if closed { count } else { count + 1 };
    (0..samples)
        .map(|k| {
            let f = k as f64 / count as f64;
            let g = ((k + 1) as f64 / count as f64).min(1.0);
            let at = spline.point(t0 + (t1 - t0) * f);
            Vertex {
                at,
                bulge: 0.0,
                start_width: width(f),
                end_width: width(g),
            }
        })
        .collect()
}

/// A polyline's vertices as a path.
pub fn path_of_vertices(vertices: &[Vertex], closed: bool) -> BulgePath {
    BulgePath::new(
        vertices
            .iter()
            .map(|v| BulgeVertex {
                at: v.at,
                bulge: v.bulge,
                widths: [v.start_width, v.end_width],
            })
            .collect(),
        closed,
    )
}

/// A path's vertices.
pub fn vertices_of_path(path: &BulgePath) -> Vec<Vertex> {
    path.vertices
        .iter()
        .map(|v| Vertex {
            at: v.at,
            bulge: v.bulge,
            start_width: v.widths[0],
            end_width: v.widths[1],
        })
        .collect()
}

/// An object as a path Join takes: a line, an arc or an open polyline (a
/// fitted one as drawn); None for another object.
pub fn join_path(kind: &EntityKind) -> Option<BulgePath> {
    match kind {
        EntityKind::Line(_) | EntityKind::Arc(_) => {
            let p = polyline_from(kind)?;
            Some(path_of_vertices(&p.vertices, false))
        }
        EntityKind::Polyline(p) if !p.closed && p.vertices.len() >= 2 => {
            Some(path_of_vertices(&p.vertices, false))
        }
        _ => None,
    }
}

/// The two ends of an open path.
fn ends(p: &BulgePath) -> (P2, P2) {
    (p.vertices[0].at, p.vertices[p.vertices.len() - 1].at)
}

/// A length tolerance for joining paths of this size.
fn join_tolerance(paths: &[&BulgePath]) -> f64 {
    let size = paths
        .iter()
        .flat_map(|p| p.vertices.iter())
        .fold(1.0_f64, |m, v| m.max(v.at[0].abs()).max(v.at[1].abs()));
    1e-6 * size
}

/// `b` joined after `a` (`a`'s end is near `b`'s start): a gap wider than
/// `tol` closed as `how` says.
fn attach(mut a: BulgePath, mut b: BulgePath, tol: f64, how: JoinType) -> BulgePath {
    let (_, end) = ends(&a);
    let (start, _) = ends(&b);
    if dist(end, start) <= tol {
        a.append(&b);
        return a;
    }
    let na = a.vertices.len();
    let straight_ends = a.vertices[na - 2].bulge == 0.0 && b.vertices[0].bulge == 0.0;
    if how != JoinType::Add && straight_ends {
        let crossing = line_crossing((a.vertices[na - 2].at, end), (start, b.vertices[1].at));
        if let Some(x) = crossing {
            a.vertices[na - 1].at = x;
            b.vertices[0].at = x;
            a.append(&b);
            return a;
        }
    }
    // A straight segment from `a`'s end to `b`'s start.
    a.vertices[na - 1].bulge = 0.0;
    a.vertices[na - 1].widths = [0.0; 2];
    a.vertices.extend(b.vertices.iter().copied());
    a
}

/// Join: `others` joined onto `first` end to end, in turn the one whose
/// end is nearest an end of what is joined, gaps up to `fuzz` closed as
/// `how` says; the path (closed when its ends meet) and the indices of
/// the others joined.
pub fn join_paths(
    first: BulgePath,
    others: &[BulgePath],
    fuzz: f64,
    how: JoinType,
) -> (BulgePath, Vec<usize>) {
    let mut all: Vec<&BulgePath> = others.iter().collect();
    all.push(&first);
    let tol = join_tolerance(&all);
    let reach = fuzz.max(0.0) + tol;
    let mut joined = first;
    let mut used: Vec<usize> = Vec::new();
    if joined.closed || joined.vertices.len() < 2 {
        return (joined, used);
    }
    loop {
        let (s, e) = ends(&joined);
        let mut best: Option<(f64, usize, bool, bool)> = None;
        for (k, p) in others.iter().enumerate() {
            if used.contains(&k) || p.closed || p.vertices.len() < 2 {
                continue;
            }
            let (a, b) = ends(p);
            for (d, at_end, reverse) in [
                (dist(e, a), true, false),
                (dist(e, b), true, true),
                (dist(s, b), false, false),
                (dist(s, a), false, true),
            ] {
                if d <= reach && best.is_none_or(|x| d < x.0) {
                    best = Some((d, k, at_end, reverse));
                }
            }
        }
        let Some((_, k, at_end, reverse)) = best else {
            break;
        };
        used.push(k);
        let next = if reverse {
            others[k].reversed()
        } else {
            others[k].clone()
        };
        joined = if at_end {
            attach(joined, next, tol, how)
        } else {
            attach(next, joined, tol, how)
        };
    }
    let (s, e) = ends(&joined);
    if joined.vertices.len() > 2 && dist(s, e) <= tol {
        joined.vertices.pop();
        joined.closed = true;
    }
    (joined, used)
}

/// Joins the objects of `kinds` into chains (Edit Polyline's Multiple
/// Join): each chain grown from the first object not yet joined; the
/// chains' paths and the indices of the objects in each.
pub fn join_all(kinds: &[EntityKind], fuzz: f64, how: JoinType) -> Vec<(BulgePath, Vec<usize>)> {
    let paths: Vec<Option<BulgePath>> = kinds.iter().map(join_path).collect();
    let mut taken = vec![false; kinds.len()];
    let mut out = Vec::new();
    for i in 0..kinds.len() {
        if taken[i] {
            continue;
        }
        taken[i] = true;
        let Some(first) = paths[i].clone() else {
            continue;
        };
        let rest: Vec<usize> = (0..kinds.len())
            .filter(|&k| !taken[k] && paths[k].is_some())
            .collect();
        let others: Vec<BulgePath> = rest.iter().filter_map(|&k| paths[k].clone()).collect();
        let (path, used) = join_paths(first, &others, fuzz, how);
        let mut members = vec![i];
        for u in used {
            taken[rest[u]] = true;
            members.push(rest[u]);
        }
        out.push((path, members));
    }
    out
}

/// A whole number the drawing keeps in its header (group 70).
fn header_int(drafting: &Drafting, name: &str) -> Option<i64> {
    drafting
        .header
        .other(name)?
        .groups
        .iter()
        .find(|g| g.0 == 70)?
        .1
        .trim()
        .parse()
        .ok()
}

/// Keeps a whole number in the drawing's header (group 70).
fn set_header_int(drafting: &mut Drafting, name: &str, value: i64) {
    let groups = vec![RawGroup::new(70, format!("{value}"))];
    let header = drafting.header_mut();
    match header
        .others
        .iter_mut()
        .find(|v| v.name.eq_ignore_ascii_case(name))
    {
        Some(var) => var.groups = groups,
        None => header.others.push(HeaderVar {
            name: name.to_string(),
            groups,
        }),
    }
}

/// The drawing's spline type for Spline (`$SPLINETYPE`: 5 quadratic, 6
/// cubic, the default).
pub fn spline_type(drafting: &Drafting) -> PolylineFit {
    match header_int(drafting, "$SPLINETYPE") {
        Some(5) => PolylineFit::Quadratic,
        _ => PolylineFit::Cubic,
    }
}

/// Keeps the drawing's spline type (`$SPLINETYPE`).
pub fn set_spline_type(drafting: &mut Drafting, kind: PolylineFit) {
    let value = if kind == PolylineFit::Quadratic { 5 } else { 6 };
    set_header_int(drafting, "$SPLINETYPE", value);
}

/// The drawing's points to a frame segment for Spline (`$SPLINESEGS`, 8
/// by default).
pub fn spline_segments_of(drafting: &Drafting) -> u32 {
    header_int(drafting, "$SPLINESEGS")
        .map(|v| v.unsigned_abs().clamp(1, 1024) as u32)
        .unwrap_or(SPLINE_SEGMENTS)
}

/// Keeps the drawing's points to a frame segment (`$SPLINESEGS`).
pub fn set_spline_segments(drafting: &mut Drafting, segments: u32) {
    set_header_int(drafting, "$SPLINESEGS", i64::from(segments.clamp(1, 1024)));
}

/// What the model's `drafting_edit_polyline` gives an operation besides
/// its polylines (mitcad#5221); each operation reads those it needs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EditValues {
    /// A vertex of the frame, from 0.
    pub vertex: Option<usize>,
    /// Straighten's and Break's other vertex.
    pub to_vertex: Option<usize>,
    /// A segment, from 0 (the one after its vertex).
    pub segment: Option<usize>,
    /// A point: an inserted or added vertex's, a moved vertex's place, the
    /// point an arc of Convert runs through.
    pub at: Option<P2>,
    /// Width: every segment's.
    pub width: Option<f64>,
    /// A vertex's segment widths.
    pub start_width: Option<f64>,
    pub end_width: Option<f64>,
    /// Tangent: radians, counter-clockwise.
    pub angle: Option<f64>,
    /// Ltype gen.
    pub on: Option<bool>,
    /// Spline: `quadratic` or `cubic`, kept as the drawing's
    /// `$SPLINETYPE`; the drawing's when left out.
    pub spline_type: Option<String>,
    /// Spline: points to a frame segment, kept as `$SPLINESEGS`.
    pub segments: Option<u32>,
    /// Join: the objects joined onto the polylines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<Handle>,
    /// Join: the widest gap closed.
    pub fuzz: Option<f64>,
    /// Join: `extend`, `add` or `both`.
    pub join_type: Option<String>,
}

/// What `drafting_edit_polyline` did: the polylines edited (the pieces of
/// a Break with them), those a line or an arc became, the objects a Join
/// erased and the pieces a Break added.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct EditOutcome {
    pub polylines: Vec<Handle>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub converted: Vec<Handle>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub erased: Vec<Handle>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<Handle>,
}

/// The refusal when the space is gone.
const NO_SPACE: &str = "The drawing has no such space.";

/// A value an operation needs, or its refusal in words.
fn needed<T: Copy>(value: Option<T>, what: &str) -> Result<T, String> {
    value.ok_or_else(|| format!("The operation needs {what}."))
}

/// Gives the polyline of `h` the changes of `f`.
fn change(
    d: &mut Drafting,
    space: &SpaceId,
    h: Handle,
    f: impl FnOnce(&mut Polyline) -> Result<(), String>,
) -> Result<(), String> {
    let mut e = (**d.space(space).ok_or(NO_SPACE)?.get(h).ok_or(GONE)?).clone();
    let EntityKind::Polyline(p) = &mut e.kind else {
        return Err(NOT_POLYLINE.to_string());
    };
    f(p)?;
    d.place(&mut e);
    d.space_mut(space).ok_or(NO_SPACE)?.replace(e);
    Ok(())
}

/// The refusal for an object that is gone.
const GONE: &str = "Something given is not in this space.";
/// The refusal for an object Edit Polyline does not take.
const NOT_POLYLINE: &str = "Edit Polyline takes polylines, lines and arcs.";

/// A join type by its name.
fn join_type_named(name: Option<&str>) -> Result<JoinType, String> {
    match name.map(str::to_ascii_lowercase).as_deref() {
        None | Some("extend") => Ok(JoinType::Extend),
        Some("add") => Ok(JoinType::Add),
        Some("both") => Ok(JoinType::Both),
        Some(_) => Err("The join type is extend, add or both.".to_string()),
    }
}

/// Edit Polyline's `operation` on the polylines of `handles` in a space
/// with `values` (the model's `drafting_edit_polyline`, mitcad#5221): a
/// line or an arc among them becomes a polyline first when `convert`, and
/// is refused otherwise. Every operation takes several polylines but the
/// vertex edits, which take one. A refusal may leave the drawing part
/// changed: the model edits a copy and keeps it only when it is taken.
pub fn edit_polylines(
    d: &mut Drafting,
    space: &SpaceId,
    handles: &[Handle],
    operation: &str,
    values: &EditValues,
    convert: bool,
) -> Result<EditOutcome, String> {
    if handles.is_empty() {
        return Err("Give a polyline at least.".to_string());
    }
    let mut out = EditOutcome::default();
    for h in handles {
        if out.polylines.contains(h) {
            continue;
        }
        let kind = d
            .space(space)
            .ok_or(NO_SPACE)?
            .get(*h)
            .ok_or(GONE)?
            .kind
            .clone();
        match &kind {
            EntityKind::Polyline(_) => {}
            EntityKind::Line(_) | EntityKind::Arc(_) if convert => {
                let p = polyline_from(&kind).ok_or(NOT_POLYLINE)?;
                let store = d.space(space).ok_or(NO_SPACE)?;
                let mut e = (**store.get(*h).ok_or(GONE)?).clone();
                e.kind = EntityKind::Polyline(p);
                d.space_mut(space).ok_or(NO_SPACE)?.replace(e);
                out.converted.push(*h);
            }
            EntityKind::Line(_) | EntityKind::Arc(_) => {
                return Err(
                    "A line or an arc is edited only when it may become a polyline.".to_string(),
                );
            }
            _ => return Err(NOT_POLYLINE.to_string()),
        }
        out.polylines.push(*h);
    }
    let targets = out.polylines.clone();
    let one = || -> Result<Handle, String> {
        match targets.as_slice() {
            [h] => Ok(*h),
            _ => Err("A vertex edit takes one polyline.".to_string()),
        }
    };
    let each = |d: &mut Drafting, f: &dyn Fn(&mut Polyline) -> Result<(), String>| {
        for h in &targets {
            change(d, space, *h, f)?;
        }
        Ok::<(), String>(())
    };
    let vertex_edit = matches!(
        operation,
        "insert_vertex"
            | "move_vertex"
            | "remove_vertex"
            | "straighten"
            | "break"
            | "tangent"
            | "vertex_width"
            | "add_vertex"
            | "convert_segment"
    );
    if vertex_edit {
        one()?;
    }
    match operation {
        "close" => each(d, &|p| {
            close(p);
            Ok(())
        })?,
        "open" => each(d, &|p| {
            open(p);
            Ok(())
        })?,
        "width" => {
            let w = needed(values.width, "a width")?;
            if !(w.is_finite() && w >= 0.0) {
                return Err("A width is zero or more.".to_string());
            }
            each(d, &|p| {
                set_width(p, w);
                Ok(())
            })?;
        }
        "fit" => each(d, &|p| {
            fit(p);
            Ok(())
        })?,
        "spline" => {
            let kind = match values.spline_type.as_deref().map(str::to_ascii_lowercase) {
                None => spline_type(d),
                Some(t) if t == "quadratic" => PolylineFit::Quadratic,
                Some(t) if t == "cubic" => PolylineFit::Cubic,
                Some(_) => return Err("The spline type is quadratic or cubic.".to_string()),
            };
            if values.spline_type.is_some() {
                set_spline_type(d, kind);
            }
            let segments = match values.segments {
                Some(0) => {
                    return Err("A spline fit puts one point at least on a segment.".to_string());
                }
                Some(s) => {
                    set_spline_segments(d, s);
                    s.min(1024)
                }
                None => spline_segments_of(d),
            };
            each(d, &|p| {
                spline(p, kind, segments);
                Ok(())
            })?;
        }
        "decurve" => each(d, &|p| {
            decurve(p);
            Ok(())
        })?,
        "reverse" => each(d, &|p| {
            reverse(p);
            Ok(())
        })?,
        "ltype_gen" => {
            let on = needed(values.on, "on or off")?;
            each(d, &|p| {
                p.linetype_gen = on;
                Ok(())
            })?;
        }
        "insert_vertex" => {
            let (i, at) = (
                needed(values.vertex, "a vertex")?,
                needed(values.at, "a point")?,
            );
            change(d, space, one()?, |p| insert_vertex(p, i, at))?;
        }
        "move_vertex" => {
            let (i, at) = (
                needed(values.vertex, "a vertex")?,
                needed(values.at, "a point")?,
            );
            change(d, space, one()?, |p| move_vertex(p, i, at))?;
        }
        "remove_vertex" => {
            let i = needed(values.vertex, "a vertex")?;
            change(d, space, one()?, |p| remove_vertex(p, i))?;
        }
        "straighten" => {
            let i = needed(values.vertex, "a vertex")?;
            let j = values.to_vertex.unwrap_or(i);
            change(d, space, one()?, |p| straighten(p, i, j))?;
        }
        "tangent" => {
            let (i, a) = (
                needed(values.vertex, "a vertex")?,
                needed(values.angle, "an angle")?,
            );
            change(d, space, one()?, |p| set_tangent(p, i, a))?;
        }
        "vertex_width" => {
            let i = needed(values.vertex, "a vertex")?;
            let start = needed(values.start_width, "a start width")?;
            let end = values.end_width.unwrap_or(start);
            change(d, space, one()?, |p| set_vertex_width(p, i, start, end))?;
        }
        "add_vertex" => {
            let at = needed(values.at, "a point")?;
            let h = one()?;
            match (values.vertex, values.segment) {
                (Some(i), None) => change(d, space, h, |p| add_vertex_after(p, i, at))?,
                (None, Some(s)) => change(d, space, h, |p| add_segment_vertex(p, s, at))?,
                _ => return Err("Add Vertex takes a vertex or a segment.".to_string()),
            }
        }
        "convert_segment" => {
            let s = needed(values.segment, "a segment")?;
            change(d, space, one()?, |p| convert_segment(p, s, values.at))?;
        }
        "break" => {
            let h = one()?;
            let i = needed(values.vertex, "a vertex")?;
            let j = values.to_vertex.unwrap_or(i);
            let store = d.space(space).ok_or(NO_SPACE)?;
            let original = (**store.get(h).ok_or(GONE)?).clone();
            let EntityKind::Polyline(p) = &original.kind else {
                return Err(NOT_POLYLINE.to_string());
            };
            let mut pieces = break_at(p, i, j)?.into_iter();
            let first = pieces
                .next()
                .ok_or("Nothing of the polyline would be left.")?;
            change(d, space, h, |p| {
                *p = first;
                Ok(())
            })?;
            let mut anchor = h;
            for piece in pieces {
                let added = d
                    .add(space, original.common.clone(), EntityKind::Polyline(piece))
                    .ok_or(NO_SPACE)?;
                d.space_mut(space)
                    .ok_or(NO_SPACE)?
                    .move_next_to(added, anchor, true);
                anchor = added;
                out.added.push(added);
                out.polylines.push(added);
            }
        }
        "join" => join_in(d, space, values, &mut out)?,
        _ => return Err("Edit Polyline has no such operation.".to_string()),
    }
    Ok(out)
}

/// Join of `drafting_edit_polyline`: one polyline grown by the objects
/// meeting its ends, or several polylines and the objects joined among
/// themselves; gaps up to the fuzz distance closed as its join type says.
fn join_in(
    d: &mut Drafting,
    space: &SpaceId,
    values: &EditValues,
    out: &mut EditOutcome,
) -> Result<(), String> {
    let fuzz = values.fuzz.unwrap_or(0.0);
    if !(fuzz.is_finite() && fuzz >= 0.0) {
        return Err("The fuzz distance is zero or more.".to_string());
    }
    let how = join_type_named(values.join_type.as_deref())?;
    let mut members = out.polylines.clone();
    for h in &values.objects {
        if !members.contains(h) {
            members.push(*h);
        }
    }
    let store = d.space(space).ok_or(NO_SPACE)?;
    let mut kinds = Vec::with_capacity(members.len());
    for h in &members {
        kinds.push(store.get(*h).ok_or(GONE)?.kind.clone());
    }
    let chains: Vec<(BulgePath, Vec<usize>)> = if out.polylines.len() == 1 {
        let EntityKind::Polyline(p) = &kinds[0] else {
            return Err(NOT_POLYLINE.to_string());
        };
        if p.closed {
            return Err("A closed polyline cannot be joined: open it first.".to_string());
        }
        let first = path_of_vertices(&p.vertices, false);
        let mut others = Vec::new();
        for k in &kinds[1..] {
            others.push(join_path(k).ok_or(
                "Join takes lines, arcs and open polylines that meet the polyline's ends.",
            )?);
        }
        let (path, used) = join_paths(first, &others, fuzz, how);
        let mut chain = vec![0];
        chain.extend(used.iter().map(|u| u + 1));
        vec![(path, chain)]
    } else {
        join_all(&kinds, fuzz, how)
    };
    let mut kept = Vec::new();
    for (path, chain) in chains {
        let head = members[chain[0]];
        if chain.len() < 2 {
            if out.polylines.contains(&head) {
                kept.push(head);
            }
            continue;
        }
        let mut e = (**d.space(space).ok_or(NO_SPACE)?.get(head).ok_or(GONE)?).clone();
        let mut p = match &e.kind {
            EntityKind::Polyline(p) => p.clone(),
            _ => Polyline::new(Vec::new(), false),
        };
        p.vertices = vertices_of_path(&path);
        p.closed = path.closed;
        p.curve = None;
        e.kind = EntityKind::Polyline(p);
        d.place(&mut e);
        let store = d.space_mut(space).ok_or(NO_SPACE)?;
        store.replace(e);
        for m in &chain[1..] {
            store.remove(members[*m]);
            out.erased.push(members[*m]);
        }
        kept.push(head);
    }
    if out.erased.is_empty() {
        return Err(
            "Nothing given meets an end of a polyline within the fuzz distance.".to_string(),
        );
    }
    out.polylines = kept;
    Ok(())
}

#[cfg(test)]
mod tests;

// SPDX-License-Identifier: MIT
//! Extrusions whose sketch the file no longer has (mitcad#3359).
//!
//! A sketch deleted after the extrusions made from it leaves them in the
//! file with their extents and operation, but their profile records name
//! curves no sketch has: the file keeps no profile geometry of its own. The
//! item's result is in the file's history, though: a new body, or the
//! material a cut removed (a join added), is a prism along the extrusion's
//! direction whose cap is the profile (where a cut's profile reaches past
//! the body, the part of it over the material, which cuts the same). That
//! cap's edges, read from the history's bodies exactly, become a sketch on
//! the cap's plane (a planar face of the replay there, else an origin plane
//! moved to it), and its regions inside the cap are extruded by the file's
//! own distance parameter and operation. Every definition is a guess the
//! history checks (a cut through the body from either cap, each way along
//! the direction): the profile is inferred, the extent and the operation
//! are the file's, and the items after it are replayed on it.
//!
//! Only untapered one-sided distance extents from the profile plane, of
//! solid profiles whose edges are lines, circles and circular arcs.
//!
//! The same holds for an extrusion whose profile is sketch texts the file
//! no longer has (mitcad#4030: texts deleted from their sketch after the
//! extrusions that use them were made; the sketch itself is still there,
//! the texts' objects are not, and nothing in the file keeps their string,
//! font or glyphs). Its profile plane is known then: the plane of that
//! sketch, where the extrusion starts. The cap is read from the item's
//! result as above and moved into that plane along the direction (a cut
//! that deepens an earlier pocket of the same letters removes only the
//! part below the pocket's floor, but starts where the file's extrusion
//! starts), and the regions there are extruded by the file's own distance
//! and operation; no other start is tried.
//!
//! And for an extrusion whose profile names only curves its sketch no
//! longer has (mitcad#5091: the sketch is still there, but the curves the
//! profile was made of were deleted from it after the item was made; the
//! original application itself reports the profile reference as lost and
//! keeps the item's cached result). No region of the sketch is the
//! profile by the file's records, so the regions the history suggests are
//! guesses only, and the profile read from the result, in the plane of
//! that sketch, is tried after the decoded definitions and before those
//! guesses (`extrude` in `features.rs`). A profile that lost only some of
//! its curves keeps its regions alone (mitcad#4016: the loop's other
//! pieces may close without the curve that is gone).

use mitcad_dump::{ExtrudeDetail, TimelineItem};
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::SketchPlane;
use mitcad_model::{Curve3, ElementKind, SketchFrame};
use mitcad_vec3::Vec3;
use serde_json::{Value, json};

use super::{param, with_participants};
use crate::geom::{self, mm};
use crate::report::InputProvenance;
use crate::scaffold::CandidateCore;
use crate::{Candidate, Importer, refs};

/// Directions closer than this (1 − |cos|) are parallel.
const PARALLEL: f64 = 1e-7;
/// Points within this (mm) are one point; the file's geometry is exact.
const SAME_POINT: f64 = 1e-6;
/// Relative tolerance of a prism's volume against its cap's area times
/// its length, and of its two caps' areas.
const PRISM_RELATIVE: f64 = 1e-4;
/// Segments a circle is sampled into for the regions' inside test.
const CIRCLE_SEGMENTS: usize = 96;

/// A face of a body as the prism search reads it.
#[derive(Debug, Clone)]
pub(crate) struct FaceRead {
    pub surface: SurfaceGeometry,
    pub area: f64,
    /// Its boundary edges' curves (model space).
    pub curves: Vec<Curve3>,
}

/// A body that is a prism: two planar caps at right angles to `axis`,
/// alike, the other faces parallel to it, its volume the cap's area times
/// the distance between them.
#[derive(Debug, Clone)]
pub(crate) struct Prism {
    /// A unit vector (from the low cap to the high one).
    pub axis: Vec3,
    /// The caps' heights along the axis (mm from the model origin).
    pub low: f64,
    pub high: f64,
    /// A cap's area (mm²).
    pub area: f64,
    /// The boundary curves of the low and of the high cap (an edge two
    /// pieces of a split cap share left out).
    pub low_curves: Vec<Curve3>,
    pub high_curves: Vec<Curve3>,
    /// A point of each planar side (the middle of its boundary's ends).
    pub sides: Vec<Vec3>,
}

impl Prism {
    pub fn length(&self) -> f64 {
        self.high - self.low
    }
}

fn parallel(a: Vec3, b: Vec3) -> bool {
    1.0 - geom::dot(a, b).abs() < PARALLEL
}

fn perpendicular(a: Vec3, b: Vec3) -> bool {
    geom::dot(a, b).abs() < PARALLEL.sqrt() * 1e-2
}

/// The prisms a body is, one per axis (a box is one along each of its
/// three); `volume` is the body's.
pub(crate) fn prisms(faces: &[FaceRead], volume: f64) -> Vec<Prism> {
    // The axes: the planar faces' normals, each once (either sign).
    let mut axes: Vec<Vec3> = Vec::new();
    for f in faces {
        if let SurfaceGeometry::Plane { normal, .. } = &f.surface
            && let Some(n) = geom::unit(*normal)
            && !axes.iter().any(|a| parallel(*a, n))
        {
            // One sign for each axis: its largest component positive.
            let k = (0..3)
                .max_by(|&i, &j| n[i].abs().total_cmp(&n[j].abs()))
                .unwrap_or(0);
            axes.push(if n[k] < 0.0 { geom::scale(n, -1.0) } else { n });
        }
    }
    let mut out = Vec::new();
    'axes: for axis in axes {
        // The caps by height, with their areas and curves.
        let mut caps: Vec<(f64, f64, Vec<Curve3>)> = Vec::new();
        let mut sides: Vec<Vec3> = Vec::new();
        for f in faces {
            match &f.surface {
                SurfaceGeometry::Plane { origin, normal } if parallel(*normal, axis) => {
                    let h = geom::dot(*origin, axis);
                    match caps.iter_mut().find(|c| (c.0 - h).abs() < SAME_POINT) {
                        Some(c) => {
                            c.1 += f.area;
                            c.2.extend(f.curves.iter().cloned());
                        }
                        None => caps.push((h, f.area, f.curves.clone())),
                    }
                }
                SurfaceGeometry::Plane { normal, .. } if perpendicular(*normal, axis) => {
                    sides.extend(middle(&f.curves));
                }
                SurfaceGeometry::Cylinder { axis: a, .. } if parallel(*a, axis) => {}
                // A free-form side (an extruded spline) is told by the
                // volume below.
                SurfaceGeometry::Other { .. } => {}
                _ => continue 'axes,
            }
        }
        let [a, b] = caps.as_slice() else {
            continue;
        };
        let (lo, hi) = if a.0 < b.0 { (a, b) } else { (b, a) };
        let length = hi.0 - lo.0;
        let area = lo.1;
        if length < SAME_POINT
            || area <= 0.0
            || (lo.1 - hi.1).abs() > PRISM_RELATIVE * area
            || (volume - area * length).abs() > PRISM_RELATIVE * volume.abs().max(1e-9)
        {
            continue;
        }
        out.push(Prism {
            axis,
            low: lo.0,
            high: hi.0,
            area,
            low_curves: without_shared(&lo.2),
            high_curves: without_shared(&hi.2),
            sides: sides.clone(),
        });
    }
    out
}

/// The middle of the curves' ends (a point inside a convex planar face
/// they bound); None without lines or circular curves.
fn middle(curves: &[Curve3]) -> Option<Vec3> {
    let ends: Vec<Vec3> = curves
        .iter()
        .filter_map(curve_points)
        .flat_map(|[a, _, b]| [a, b])
        .collect();
    (!ends.is_empty()).then(|| {
        let sum = ends.iter().fold([0.0; 3], |s, p| geom::add(s, *p));
        geom::scale(sum, 1.0 / ends.len() as f64)
    })
}

/// A curve's start, middle and end points (a closed circle's start twice
/// and its opposite point); None for other curves.
fn curve_points(c: &Curve3) -> Option<[Vec3; 3]> {
    match c {
        Curve3::Line { start, end } => {
            Some([*start, geom::scale(geom::add(*start, *end), 0.5), *end])
        }
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            let y = geom::cross(geom::unit(*normal)?, geom::unit(*x_axis)?);
            let x = geom::unit(*x_axis)?;
            let at = |t: f64| {
                geom::add(
                    *center,
                    geom::add(
                        geom::scale(x, major * t.cos()),
                        geom::scale(y, minor * t.sin()),
                    ),
                )
            };
            let (t0, t1) = if *closed {
                (*start, *start + std::f64::consts::TAU)
            } else {
                (*start, *end)
            };
            Some([at(t0), at(0.5 * (t0 + t1)), at(t1)])
        }
        _ => None,
    }
}

/// The curves without those that come twice (the edge two pieces of a
/// split face share, which bounds neither).
fn without_shared(curves: &[Curve3]) -> Vec<Curve3> {
    let same = |a: &Curve3, b: &Curve3| match (curve_points(a), curve_points(b)) {
        (Some(p), Some(q)) => {
            let near = |u: Vec3, v: Vec3| geom::distance(u, v) < SAME_POINT;
            near(p[1], q[1])
                && ((near(p[0], q[0]) && near(p[2], q[2]))
                    || (near(p[0], q[2]) && near(p[2], q[0])))
        }
        _ => false,
    };
    (0..curves.len())
        .filter(|&i| !(0..curves.len()).any(|j| j != i && same(&curves[i], &curves[j])))
        .map(|i| curves[i].clone())
        .collect()
}

/// The sketch entities (points first, then curves) of curves that lie in
/// `frame`'s plane, in its coordinates; None when one is not a line, circle
/// or circular arc, or lies off the plane.
pub(crate) fn sketch_entities(curves: &[Curve3], frame: &SketchFrame) -> Option<Vec<Value>> {
    let normal = geom::normal(frame);
    let on_plane = |p: Vec3| geom::dot(geom::sub(p, frame.origin), normal).abs() < 1e-5;
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut point = |p: Vec3| -> Option<String> {
        if !on_plane(p) {
            return None;
        }
        let q = geom::to_sketch(frame, p);
        let k = match points
            .iter()
            .position(|o| (o[0] - q[0]).hypot(o[1] - q[1]) < SAME_POINT)
        {
            Some(k) => k,
            None => {
                points.push(q);
                points.len() - 1
            }
        };
        Some(format!("p{}", k + 1))
    };
    let mut out = Vec::new();
    // (Numbered after the points below: one numbering for both.)
    let id = Value::Null;
    for c in curves {
        match c {
            Curve3::Line { start, end } => {
                let (a, b) = (point(*start)?, point(*end)?);
                if a == b {
                    continue;
                }
                out.push(json!({"id": id, "type": "line", "start": a, "end": b}));
            }
            Curve3::Conic {
                center,
                normal: axis,
                major,
                minor,
                closed,
                ..
            } => {
                if (major - minor).abs() > 1e-9 * major.abs().max(1.0)
                    || !parallel(geom::unit(*axis)?, normal)
                {
                    return None;
                }
                let centre = point(*center)?;
                if *closed {
                    out.push(
                        json!({"id": id, "type": "circle", "center": centre, "radius": major}),
                    );
                    continue;
                }
                let [from, _, to] = curve_points(c)?;
                let (from, to) = (point(from)?, point(to)?);
                // Counter-clockwise about the sketch's normal from start to end.
                let (start, end) = if geom::dot(*axis, normal) > 0.0 {
                    (from, to)
                } else {
                    (to, from)
                };
                out.push(
                    json!({"id": id, "type": "arc", "center": centre, "start": start, "end": end}),
                );
            }
            Curve3::Point(_) => {}
            _ => return None,
        }
    }
    let mut entities: Vec<Value> = points
        .iter()
        .enumerate()
        .map(|(k, at)| json!({"id": format!("p{}", k + 1), "type": "point", "at": at}))
        .collect();
    for (k, mut c) in out.into_iter().enumerate() {
        c["id"] = json!(format!("c{}", points.len() + k + 1));
        entities.push(c);
    }
    Some(entities)
}

/// The curves sampled into segments in `frame`'s coordinates (lines and
/// circular curves; others left out).
fn segments(curves: &[Curve3], frame: &SketchFrame) -> Vec<([f64; 2], [f64; 2])> {
    let mut out = Vec::new();
    for c in curves {
        match c {
            Curve3::Line { start, end } => {
                out.push((geom::to_sketch(frame, *start), geom::to_sketch(frame, *end)));
            }
            Curve3::Conic {
                center,
                normal,
                x_axis,
                major,
                minor,
                start,
                end,
                closed,
            } => {
                let (Some(n), Some(x)) = (geom::unit(*normal), geom::unit(*x_axis)) else {
                    continue;
                };
                let y = geom::cross(n, x);
                let (t0, t1) = if *closed {
                    (*start, *start + std::f64::consts::TAU)
                } else {
                    (*start, *end)
                };
                let steps = ((CIRCLE_SEGMENTS as f64) * (t1 - t0).abs() / std::f64::consts::TAU)
                    .ceil()
                    .max(1.0) as usize;
                let at = |t: f64| {
                    geom::to_sketch(
                        frame,
                        geom::add(
                            *center,
                            geom::add(
                                geom::scale(x, major * t.cos()),
                                geom::scale(y, minor * t.sin()),
                            ),
                        ),
                    )
                };
                for k in 0..steps {
                    let a = t0 + (t1 - t0) * k as f64 / steps as f64;
                    let b = t0 + (t1 - t0) * (k + 1) as f64 / steps as f64;
                    out.push((at(a), at(b)));
                }
            }
            _ => {}
        }
    }
    out
}

/// Whether a point lies inside the face the segments bound (an odd number
/// of them crossed by the ray from it along +x).
fn inside(p: [f64; 2], segments: &[([f64; 2], [f64; 2])]) -> bool {
    let mut odd = false;
    for (a, b) in segments {
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if x > p[0] {
                odd = !odd;
            }
        }
    }
    odd
}

/// A point inside a region given by its outline (counter-clockwise,
/// sampled): just inside the middle of its longest side.
fn inside_point(outline: &[[f64; 2]]) -> Option<[f64; 2]> {
    let n = outline.len();
    if n < 3 {
        return None;
    }
    let (a, b) = (0..n)
        .map(|i| (outline[i], outline[(i + 1) % n]))
        .max_by(|(a, b), (c, d)| {
            (b[0] - a[0])
                .hypot(b[1] - a[1])
                .total_cmp(&(d[0] - c[0]).hypot(d[1] - c[1]))
        })?;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx.hypot(dy);
    if length < 1e-9 {
        return None;
    }
    let step = (1e-3 * length).min(1e-3);
    Some([
        0.5 * (a[0] + b[0]) - dy / length * step,
        0.5 * (a[1] + b[1]) + dx / length * step,
    ])
}

/// The regions (by index) of a sketch inside the faces the curves bound.
pub(crate) fn regions_inside(
    outlines: &[Vec<[f64; 2]>],
    curves: &[Curve3],
    frame: &SketchFrame,
) -> Vec<usize> {
    let segments = segments(curves, frame);
    outlines
        .iter()
        .enumerate()
        .filter(|(_, o)| inside_point(o).is_some_and(|p| inside(p, &segments)))
        .map(|(i, _)| i)
        .collect()
}

/// `curves` moved by `by` (model space).
fn moved(curves: &[Curve3], by: Vec3) -> Vec<Curve3> {
    let m = |p: Vec3| geom::add(p, by);
    curves
        .iter()
        .map(|c| match c {
            Curve3::Point(p) => Curve3::Point(m(*p)),
            Curve3::Line { start, end } => Curve3::Line {
                start: m(*start),
                end: m(*end),
            },
            Curve3::Conic {
                center,
                normal,
                x_axis,
                major,
                minor,
                start,
                end,
                closed,
            } => Curve3::Conic {
                center: m(*center),
                normal: *normal,
                x_axis: *x_axis,
                major: *major,
                minor: *minor,
                start: *start,
                end: *end,
                closed: *closed,
            },
            other => other.clone(),
        })
        .collect()
}

/// A sketch plane for a cap in the plane through `point` at right angles
/// to `axis`: the definition's `plane`, the plane's frame and the frame
/// moved into the cap's plane (the sketch's).
type CapPlane = (Value, SketchFrame, SketchFrame);

/// The heights along `axis` the caps of the pieces `along` are moved to and
/// which of their caps: for an extrusion whose profile plane is known
/// (`plane`, the frame of the sketch whose texts or curves the file no
/// longer has, [`Gone::plane`]),
/// that plane alone, with the caps nearer to it (the extrusion runs from
/// it towards the pieces); else from the low caps' plane up and from the
/// high caps' down, and where the pieces are shorter than the extent
/// (`length`, mm) also from where the distance ends at the far caps. Each
/// start is `(low, height)`: `low` the low caps moved there, running along
/// `axis`. None when the profile plane is not at right angles to `axis`.
pub(crate) fn cap_starts(
    along: &[&Prism],
    axis: Vec3,
    length: f64,
    plane: Option<&SketchFrame>,
) -> Option<Vec<(bool, f64)>> {
    let lowest = along.iter().map(|p| p.low).fold(f64::INFINITY, f64::min);
    let highest = along
        .iter()
        .map(|p| p.high)
        .fold(f64::NEG_INFINITY, f64::max);
    if let Some(frame) = plane {
        if !parallel(geom::normal(frame), axis) {
            return None;
        }
        let h = geom::dot(frame.origin, axis);
        return Some(vec![((h - lowest).abs() <= (h - highest).abs(), h)]);
    }
    let short = highest - lowest < length - 1e-6;
    let starts = [
        (true, lowest),
        (false, highest),
        (true, highest - length),
        (false, lowest + length),
    ];
    Some(starts.into_iter().take(if short { 4 } else { 2 }).collect())
}

/// What of an extrusion's profile the file no longer has, where its
/// profile is read from its result in the history: where the extrusion
/// starts and what its note says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Gone {
    /// Its sketch (mitcad#3359): no profile plane is known.
    Sketch,
    /// The sketch texts it was made of (mitcad#4030): it starts in the
    /// plane of the sketch they were in (its frame).
    Texts(SketchFrame),
    /// Every curve its profile names, from a sketch the file still has
    /// (mitcad#5091: the curves deleted after the item was made): it starts
    /// in that sketch's plane (its frame).
    Curves(SketchFrame),
}

impl Gone {
    /// The plane the extrusion starts from, where the file has it.
    pub(crate) fn plane(&self) -> Option<&SketchFrame> {
        match self {
            Gone::Sketch => None,
            Gone::Texts(frame) | Gone::Curves(frame) => Some(frame),
        }
    }

    /// The note of a definition whose profile is read so.
    pub(crate) fn note(&self) -> &'static str {
        match self {
            Gone::Sketch => {
                "the profile read from its result in the file's history (the file no longer \
                 has its sketch)"
            }
            Gone::Texts(_) => {
                "the profile read from its result in the file's history (the file no longer \
                 has the sketch texts it was made of)"
            }
            Gone::Curves(_) => {
                "the profile read from its result in the file's history (its sketch no longer \
                 has the curves it was made of)"
            }
        }
    }
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// The extrusion's definitions with its profile read from its result
    /// in the file's history (see the module); none where the history does
    /// not show a prism of the item's extent. `gone`: what of the profile
    /// the file no longer has, which tells the plane the extrusion starts
    /// from where the file still has it ([`Gone`]).
    pub(crate) fn history_profiles(
        &mut self,
        index: i64,
        item: &TimelineItem,
        d: &ExtrudeDetail,
        gone: Gone,
    ) -> Vec<Candidate> {
        let name = crate::item_name(item);
        let raw = item.f3d.as_ref().and_then(|f| f.extrude.as_ref());
        let operation = Self::operation(
            d.operation
                .as_deref()
                .or(raw.and_then(|r| r.operation.clone().flatten()).as_deref()),
        );
        match self.history_profiles_or(index, d, operation, &gone) {
            Ok(c) => {
                if crate::tracing() {
                    eprintln!(
                        "import: {name}: {} definitions with the profile read from the history",
                        c.len()
                    );
                }
                c
            }
            Err(e) => {
                if crate::tracing() {
                    eprintln!("import: {name}: no profile read from the history: {e}");
                }
                Vec::new()
            }
        }
    }

    fn history_profiles_or(
        &mut self,
        index: i64,
        d: &ExtrudeDetail,
        operation: &str,
        gone: &Gone,
    ) -> Result<Vec<Candidate>, String> {
        let start_plane = gone.plane();
        if !self.oracle.enabled {
            return Err("no history".to_owned());
        }
        if d.is_solid == Some(false) || d.is_thin_extrude == Some(true) {
            return Err("not a solid extrusion".to_owned());
        }
        if d.has_two_extents == Some(true)
            || d.symmetric_extent.is_some()
            || d.extent_type
                .as_deref()
                .is_some_and(|k| !k.starts_with("OneSide"))
        {
            return Err("not one side".to_owned());
        }
        let one = d.extent_one.as_ref().ok_or("no extent")?;
        if one.definition_type.as_deref() != Some("DistanceExtentDefinition") {
            return Err("not a distance".to_owned());
        }
        if self.taper_of(&d.taper_angle_one).is_some() {
            return Err("tapered".to_owned());
        }
        if self.extrude_start(d)?.is_some() {
            return Err("not from the profile plane".to_owned());
        }
        let raw = param(&one.distance)
            .and_then(|p| p.value)
            .map(mm)
            .ok_or("no distance")?;
        let length = raw.abs();
        if length < 1e-9 {
            return Err("a zero distance".to_owned());
        }
        let distance = self.value_or(&one.distance, "distance")?;
        if operation == "intersect" {
            return Err("an intersection".to_owned());
        }
        // The item's change as solids: new bodies, else what it removed or
        // added.
        // (The replay's bodies a cut or join changed, for its participants.)
        let mut changed: Vec<String> = Vec::new();
        let shapes: Vec<K::Shape> = if operation == "new_body" {
            let state = self
                .oracle
                .item_state(index)
                .unwrap_or_else(|| self.oracle.next_index());
            let current = self.current_sigs();
            let kernel = self.doc.kernel();
            let target = self.oracle.state(kernel, state)?.to_vec();
            let mut used = vec![false; current.len()];
            target
                .into_iter()
                .filter(|(_, t)| {
                    match (0..current.len()).find(|&j| !used[j] && current[j].same(t)) {
                        Some(j) => {
                            used[j] = true;
                            false
                        }
                        None => true,
                    }
                })
                .map(|(b, _)| b.shape)
                .collect()
        } else {
            self.changed_pieces(operation == "join")?
                .into_iter()
                .map(|(body, _, s)| {
                    if !changed.contains(&body.to_string()) {
                        changed.push(body.to_string());
                    }
                    s
                })
                .collect()
        };
        if shapes.is_empty() {
            return Err("the history shows no change".to_owned());
        }
        // Each piece's prisms.
        let mut found: Vec<Vec<Prism>> = Vec::new();
        // The change: the pieces' volume (a cut past the material removes
        // less than its prism), one estimate for every definition, which
        // keeps them in their order.
        let mut change = 0.0;
        for shape in &shapes {
            crate::tick();
            let faces = self
                .faces_read(shape)
                .ok_or("a piece's faces were not read")?;
            let volume = self
                .doc
                .kernel()
                .mass_properties(shape)
                .map_err(|e| e.to_string())?
                .volume;
            change += volume;
            let p = prisms(&faces, volume);
            if p.is_empty() {
                return Err("a piece is no prism".to_owned());
            }
            found.push(p);
        }
        // The bodies the cut or join changed, as the replay has them.
        let before: Vec<K::Shape> = crate::body_scope::bodies(self.doc)
            .into_iter()
            .filter(|b| changed.contains(&b.uid.to_string()))
            .map(|b| b.shape.clone())
            .collect();
        // How many sides of the pieces along an axis lie on those bodies'
        // own faces: a profile there was cut back to the material (a cut
        // along a plate whose profile spans its thickness, where the file's
        // profile went past it), which stops following the material when
        // the body changes (a thicker plate leaves a skin the file's cut
        // takes away).
        let clipped = |along: &[&Prism]| -> usize {
            let points: Vec<Vec3> = along.iter().flat_map(|p| p.sides.iter().copied()).collect();
            if points.is_empty() {
                return 0;
            }
            let kernel = self.doc.kernel();
            let mut on = vec![false; points.len()];
            for shape in &before {
                if let Ok(d) = kernel.boundary_distances(shape, &points) {
                    for (o, d) in on.iter_mut().zip(d) {
                        *o |= d < 1e-6;
                    }
                }
            }
            on.iter().filter(|o| **o).count()
        };
        // The axes every piece is a prism along: those whose sides do not
        // lie on the bodies' faces first, then those whose pieces are as
        // long as the extent, then the shortest (a cut through a plate goes
        // through its thickness).
        let mut axes: Vec<(usize, bool, Vec<&Prism>)> = found[0]
            .iter()
            .filter_map(|first| {
                let along: Vec<&Prism> = found
                    .iter()
                    .map(|p| p.iter().find(|q| parallel(q.axis, first.axis)))
                    .collect::<Option<_>>()?;
                let full = along.iter().all(|p| (p.length() - length).abs() < 1e-4);
                Some((clipped(&along), full, along))
            })
            .collect();
        axes.sort_by(|(ca, a, pa), (cb, b, pb)| {
            let long = |p: &[&Prism]| p.iter().map(|q| q.length()).sum::<f64>();
            ca.cmp(cb)
                .then(b.cmp(a))
                .then(long(pa).total_cmp(&long(pb)))
        });
        if crate::tracing() {
            for (c, full, along) in &axes {
                eprintln!(
                    "import:   pieces along {:?}: {c} sides on the bodies' faces, as long as the \
                     extent {full}",
                    along[0].axis
                );
            }
        }
        let options = if operation == "new_body" {
            vec![Vec::new()]
        } else {
            self.participant_options_in(
                index,
                &d.participant_bodies,
                operation,
                Some(self.component),
            )
        };
        // Participants that leave out a body the history shows changed
        // cannot give its state (a decoded body the cut does not reach).
        let mut options = options;
        options.retain(|o| o.is_empty() || changed.iter().all(|b| o.contains(b)));
        if options.is_empty() {
            options.push(Vec::new());
        }
        let sign = if operation == "cut" { -1.0 } else { 1.0 };
        let note = gone.note();
        let mut first = Vec::new();
        let mut second = Vec::new();
        for (_, _, along) in &axes {
            let axis = along[0].axis;
            let area: f64 = along.iter().map(|p| p.area).sum();
            // From the low caps' plane up, and from the high caps' down;
            // where the pieces are shorter than the distance (a cut whose
            // profile lay off the material), also from where the distance
            // ends at the far caps; from the profile's plane alone where
            // the file still has it ([`cap_starts`]).
            let Some(starts) = cap_starts(along, axis, length, start_plane) else {
                continue;
            };
            for (low, h) in starts {
                let curves: Vec<Curve3> = along
                    .iter()
                    .flat_map(|p| {
                        let (at, c) = if low {
                            (p.low, &p.low_curves)
                        } else {
                            (p.high, &p.high_curves)
                        };
                        moved(c, geom::scale(axis, h - at))
                    })
                    .collect();
                let towards = if low { axis } else { geom::scale(axis, -1.0) };
                let point = geom::scale(axis, h);
                let Some((sketch, keys, plane_normal)) =
                    self.cap_sketch(point, axis, towards, operation, &curves, area)
                else {
                    continue;
                };
                let profiles: Vec<Value> = keys
                    .iter()
                    .map(|k| json!({"sketch": "$0", "region": k}))
                    .collect();
                // Along `towards` first: the distance's sign along the
                // plane's normal unless flipped.
                let along_normal = geom::dot(plane_normal, towards) > 0.0;
                let flip = along_normal != (raw > 0.0);
                for (f, into) in [(flip, &mut first), (!flip, &mut second)] {
                    let c = Candidate {
                        core: CandidateCore::of(vec![
                            sketch.clone(),
                            json!({"type": "extrude", "profiles": profiles,
                                   "extent": {"type": "distance", "distance": distance},
                                   "flip": f, "operation": operation}),
                        ]),
                        note: Some(note.to_owned()),
                        guess: true,
                        predicted: Some(sign * change),
                        input_provenance: InputProvenance::Inferred,
                        first: true,
                    };
                    into.push(with_participants(&c, &options));
                }
            }
        }
        first.extend(second);
        if first.is_empty() {
            return Err("no sketch of a cap came out".to_owned());
        }
        // Every profile with the first participants before any with the
        // others: the import tries only so many definitions of an item.
        let rounds = first.iter().map(Vec::len).max().unwrap_or(0);
        let out: Vec<Candidate> = (0..rounds)
            .flat_map(|k| first.iter().filter_map(move |c| c.get(k).cloned()))
            .collect();
        if crate::tracing() {
            for c in &out {
                eprintln!(
                    "import:   history profile: {} {}",
                    c.defs[0]["plane"],
                    c.defs.last().map(|d| d.to_string()).unwrap_or_default()
                );
            }
        }
        Ok(out)
    }

    /// A shape's faces with their surfaces, areas and boundary curves.
    fn faces_read(&self, shape: &K::Shape) -> Option<Vec<FaceRead>> {
        let kernel = self.doc.kernel();
        let surfaces = kernel.face_geometries(shape).ok()?;
        let infos = kernel.faces(shape).ok()?;
        if surfaces.len() != infos.len() {
            return None;
        }
        surfaces
            .into_iter()
            .zip(infos)
            .enumerate()
            .map(|(i, ((_, surface), info))| {
                let element = kernel.indexed_element(shape, ElementKind::Face, i).ok()??;
                Some(FaceRead {
                    surface,
                    area: info.area,
                    curves: element.curves,
                })
            })
            .collect()
    }

    /// The planes a sketch of a cap may lie on: the planar faces of the
    /// item's component in the cap's plane (one facing away from where
    /// the extrusion goes first for a cut or a join, towards it for a new
    /// body), else the origin plane parallel to it moved there.
    fn cap_planes(&self, point: Vec3, axis: Vec3, towards: Vec3, operation: &str) -> Vec<CapPlane> {
        let mut faces: Vec<_> = refs::planar_faces(self.doc)
            .into_iter()
            .filter(|(b, _, p)| {
                parallel(geom::unit(p.normal).unwrap_or([0.0; 3]), axis)
                    && geom::dot(geom::sub(p.origin, point), axis).abs() < 1e-6
                    && self.doc.body_component(*b) == Some(self.component)
            })
            .collect();
        faces.sort_by_key(|(_, _, p)| {
            (geom::dot(p.normal, towards) > 0.0) != (operation == "new_body")
        });
        let mut out: Vec<CapPlane> = faces
            .into_iter()
            .take(1)
            .map(|(body, face, p)| {
                let f = SketchPlane::face_frame(p.origin, p.normal);
                (
                    json!({"face": face.to_string(), "body": body.to_string()}),
                    f,
                    f,
                )
            })
            .collect();
        for (plane, text) in [
            (SketchPlane::Xy, "xy"),
            (SketchPlane::Xz, "xz"),
            (SketchPlane::Yz, "yz"),
        ] {
            let Some(f) = plane.origin_frame() else {
                continue;
            };
            let n = geom::normal(&f);
            if !parallel(n, axis) {
                continue;
            }
            let at = SketchFrame {
                origin: geom::add(
                    f.origin,
                    geom::scale(n, geom::dot(geom::sub(point, f.origin), n)),
                ),
                ..f
            };
            out.push((json!(text), f, at));
        }
        out
    }

    /// A sketch of the cap's curves on the first of its planes that gives
    /// regions inside the cap, of the cap's area (`area`, mm²; the regions'
    /// areas come from sampled outlines): its definition, those regions'
    /// keys and the sketch's normal. Added and taken back.
    fn cap_sketch(
        &mut self,
        point: Vec3,
        axis: Vec3,
        towards: Vec3,
        operation: &str,
        curves: &[Curve3],
        area: f64,
    ) -> Option<(Value, Vec<String>, Vec3)> {
        let planes = self.cap_planes(point, axis, towards, operation);
        if crate::tracing() {
            eprintln!(
                "import:   a cap through {point:?} across {axis:?}: {} curves, {} planes",
                curves.len(),
                planes.len()
            );
        }
        for (plane, plane_frame, at) in planes {
            // In the frame assumed; where the sketch got another one in the
            // same plane (a face's frame placed otherwise), once more in
            // that one.
            let mut frame = at;
            for attempt in 0..2 {
                let Some(entities) = sketch_entities(curves, &frame) else {
                    if crate::tracing() {
                        eprintln!(
                            "import:   a cap's curves on {plane} are not all lines and arcs in \
                             its plane: {curves:?}"
                        );
                    }
                    break;
                };
                let mut def = json!({"type": "sketch", "plane": plane, "entities": entities,
                                     "constraints": [], "dimensions": []});
                if let Some(f) = geom::relative_frame(&plane_frame, &frame) {
                    def["frame"] = serde_json::to_value(f).ok()?;
                }
                let depth = self.doc.undo_depth();
                let uid = match self.add(&def, None) {
                    Ok(uid) => uid,
                    Err(e) => {
                        if crate::tracing() {
                            eprintln!("import:   a cap's sketch on {plane} was refused: {e}");
                        }
                        self.undo_to(depth);
                        break;
                    }
                };
                let found = self.doc.sketch_output(uid).map(|o| {
                    let same = geom::distance(o.frame.origin, frame.origin) < SAME_POINT
                        && geom::distance(o.frame.x_axis, frame.x_axis) < 1e-9
                        && geom::distance(o.frame.y_axis, frame.y_axis) < 1e-9;
                    let outlines: Vec<Vec<[f64; 2]>> =
                        o.region_info.iter().map(|r| r.outline.clone()).collect();
                    let chosen = regions_inside(&outlines, curves, &o.frame);
                    let area: f64 = chosen.iter().map(|&k| o.region_info[k].area).sum();
                    let keys: Vec<String> = chosen
                        .iter()
                        .map(|&k| o.region_info[k].profile.key.to_string())
                        .collect();
                    (same, keys, area, o.frame)
                });
                self.undo_to(depth);
                let Some((same, keys, found_area, got)) = found else {
                    if crate::tracing() {
                        eprintln!("import:   a cap's sketch on {plane} did not evaluate");
                    }
                    break;
                };
                let in_plane = parallel(geom::normal(&got), geom::normal(&frame))
                    && geom::dot(geom::sub(got.origin, frame.origin), geom::normal(&frame)).abs()
                        < SAME_POINT;
                if !same && attempt == 0 && in_plane {
                    frame = got;
                    continue;
                }
                if !same || keys.is_empty() || (found_area - area).abs() > 0.02 * area {
                    if crate::tracing() {
                        eprintln!(
                            "import:   a cap's sketch on {plane}: frame as assumed {same}, {} \
                             regions inside of {found_area:.4} mm² (the cap's {area:.4} mm²)",
                            keys.len()
                        );
                    }
                    break;
                }
                return Some((def, keys, geom::normal(&got)));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(origin: Vec3, normal: Vec3, area: f64, curves: Vec<Curve3>) -> FaceRead {
        FaceRead {
            surface: SurfaceGeometry::Plane { origin, normal },
            area,
            curves,
        }
    }

    fn line(a: Vec3, b: Vec3) -> Curve3 {
        Curve3::Line { start: a, end: b }
    }

    /// A rectangle's four sides at height z.
    fn rectangle(x: f64, y: f64, z: f64) -> Vec<Curve3> {
        vec![
            line([0.0, 0.0, z], [x, 0.0, z]),
            line([x, 0.0, z], [x, y, z]),
            line([x, y, z], [0.0, y, z]),
            line([0.0, y, z], [0.0, 0.0, z]),
        ]
    }

    /// A box 40 × 30 × 2.5 mm from the origin, as the history gives it.
    fn plate() -> Vec<FaceRead> {
        let (x, y, z) = (40.0, 30.0, 2.5);
        vec![
            plane(
                [0.0, 0.0, 0.0],
                [0.0, 0.0, -1.0],
                x * y,
                rectangle(x, y, 0.0),
            ),
            plane([0.0, 0.0, z], [0.0, 0.0, 1.0], x * y, rectangle(x, y, z)),
            plane([0.0, 0.0, 0.0], [0.0, -1.0, 0.0], x * z, Vec::new()),
            plane([0.0, y, 0.0], [0.0, 1.0, 0.0], x * z, Vec::new()),
            plane([0.0, 0.0, 0.0], [-1.0, 0.0, 0.0], y * z, Vec::new()),
            plane([x, 0.0, 0.0], [1.0, 0.0, 0.0], y * z, Vec::new()),
        ]
    }

    #[test]
    fn a_box_is_a_prism_along_each_of_its_axes() {
        let found = prisms(&plate(), 40.0 * 30.0 * 2.5);
        assert_eq!(found.len(), 3);
        let up = found
            .iter()
            .find(|p| parallel(p.axis, [0.0, 0.0, 1.0]))
            .expect("along z");
        assert!((up.length() - 2.5).abs() < 1e-12);
        assert!((up.area - 1200.0).abs() < 1e-9);
        assert_eq!(up.low_curves.len(), 4);
        assert!(up.low.abs() < 1e-12 && (up.high - 2.5).abs() < 1e-12);
    }

    #[test]
    fn a_body_whose_volume_is_not_its_caps_prism_is_none() {
        assert!(prisms(&plate(), 40.0 * 30.0 * 2.0).is_empty());
    }

    #[test]
    fn a_split_caps_shared_edge_is_left_out() {
        let mut faces = plate();
        // The top cap in two pieces with the edge x = 10 between them.
        let top = 2.5;
        faces[1] = plane(
            [0.0, 0.0, top],
            [0.0, 0.0, 1.0],
            300.0,
            vec![
                line([0.0, 0.0, top], [10.0, 0.0, top]),
                line([10.0, 0.0, top], [10.0, 30.0, top]),
                line([10.0, 30.0, top], [0.0, 30.0, top]),
                line([0.0, 30.0, top], [0.0, 0.0, top]),
            ],
        );
        faces.push(plane(
            [0.0, 0.0, top],
            [0.0, 0.0, 1.0],
            900.0,
            vec![
                line([10.0, 0.0, top], [40.0, 0.0, top]),
                line([40.0, 0.0, top], [40.0, 30.0, top]),
                line([40.0, 30.0, top], [10.0, 30.0, top]),
                line([10.0, 30.0, top], [10.0, 0.0, top]),
            ],
        ));
        let found = prisms(&faces, 40.0 * 30.0 * 2.5);
        let up = found
            .iter()
            .find(|p| parallel(p.axis, [0.0, 0.0, 1.0]))
            .expect("along z");
        assert_eq!(up.high_curves.len(), 6);
    }

    #[test]
    fn a_side_that_is_no_wall_spoils_the_axis() {
        let mut faces = plate();
        faces.push(FaceRead {
            surface: SurfaceGeometry::Sphere {
                center: [0.0; 3],
                radius: 1.0,
            },
            area: 1.0,
            curves: Vec::new(),
        });
        assert!(prisms(&faces, 40.0 * 30.0 * 2.5).is_empty());
    }

    #[test]
    fn a_caps_curves_become_a_sketch_in_its_plane() {
        let frame = SketchFrame {
            origin: [0.0, 0.0, 2.5],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 1.0, 0.0],
        };
        let mut curves = rectangle(40.0, 30.0, 2.5);
        // A hole: a circle of radius 3 about (20, 15).
        curves.push(Curve3::Conic {
            center: [20.0, 15.0, 2.5],
            normal: [0.0, 0.0, -1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 3.0,
            minor: 3.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        });
        // A quarter arc, clockwise about the sketch's normal in the file.
        curves.push(Curve3::Conic {
            center: [0.0, 0.0, 2.5],
            normal: [0.0, 0.0, -1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: std::f64::consts::FRAC_PI_2,
            closed: false,
        });
        let entities = sketch_entities(&curves, &frame).expect("a sketch");
        let points: Vec<&Value> = entities.iter().filter(|e| e["type"] == "point").collect();
        // Four corners, the circle's centre, the arc's two ends (its centre
        // is a corner).
        assert_eq!(points.len(), 7);
        let lines = entities.iter().filter(|e| e["type"] == "line").count();
        assert_eq!(lines, 4);
        let circle = entities
            .iter()
            .find(|e| e["type"] == "circle")
            .expect("a circle");
        assert_eq!(circle["radius"], json!(3.0));
        let arc = entities
            .iter()
            .find(|e| e["type"] == "arc")
            .expect("an arc");
        let at = |id: &Value| {
            let p = points.iter().find(|p| p["id"] == *id).expect("its point");
            [p["at"][0].as_f64().unwrap(), p["at"][1].as_f64().unwrap()]
        };
        // The file's arc runs from (5, 0) to (0, -5) seen from above;
        // counter-clockwise it starts at (0, -5).
        let start = at(&arc["start"]);
        let end = at(&arc["end"]);
        assert!(
            start[0].abs() < 1e-9 && (start[1] + 5.0).abs() < 1e-9,
            "{start:?}"
        );
        assert!(
            (end[0] - 5.0).abs() < 1e-9 && end[1].abs() < 1e-9,
            "{end:?}"
        );
        // Off the plane: none.
        assert!(sketch_entities(&rectangle(40.0, 30.0, 1.0), &frame).is_none());
    }

    /// A prism along z between two heights, as the history's piece of an
    /// item gives it.
    fn piece(low: f64, high: f64) -> Prism {
        Prism {
            axis: [0.0, 0.0, 1.0],
            low,
            high,
            area: 2.0,
            low_curves: Vec::new(),
            high_curves: Vec::new(),
            sides: Vec::new(),
        }
    }

    /// A sketch on a body's bottom face at z = -15.6, its normal pointing
    /// down out of the body.
    fn bottom() -> SketchFrame {
        SketchFrame {
            origin: [0.0, 0.0, -15.6],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, -1.0, 0.0],
        }
    }

    #[test]
    fn a_cut_whose_curves_are_gone_starts_in_its_sketchs_plane() {
        // mitcad#5091: a 10 mm cut through a disk 10 mm thick, its profile
        // a circle of radius 27.5 deleted from the sketch on the disk's top
        // face afterwards (the sketch keeps only the disk's edge). The
        // history shows the material removed: a cylinder of that radius
        // from face to face, a prism along the disk's axis whose cap is the
        // profile, read in the sketch's plane alone.
        let circle = |z: f64| Curve3::Conic {
            center: [0.0, 0.0, z],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 27.5,
            minor: 27.5,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        };
        let area = std::f64::consts::PI * 27.5 * 27.5;
        let faces = vec![
            plane(
                [0.0, 0.0, -10.0],
                [0.0, 0.0, -1.0],
                area,
                vec![circle(-10.0)],
            ),
            plane([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], area, vec![circle(0.0)]),
            FaceRead {
                surface: SurfaceGeometry::Cylinder {
                    origin: [0.0, 0.0, -5.0],
                    axis: [0.0, 0.0, 1.0],
                    radius: 27.5,
                },
                area: std::f64::consts::TAU * 27.5 * 10.0,
                curves: vec![circle(-10.0), circle(0.0)],
            },
        ];
        let found = prisms(&faces, area * 10.0);
        assert_eq!(found.len(), 1, "{found:?}");
        let cut = &found[0];
        assert_eq!(cut.axis, [0.0, 0.0, 1.0]);
        assert!((cut.length() - 10.0).abs() < 1e-12);
        // The sketch on the top face, its normal out of the disk: the cut
        // runs down from it, the high cap (the profile) where it lies.
        let top = SketchFrame {
            origin: [0.0, 0.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 1.0, 0.0],
        };
        let gone = Gone::Curves(top);
        assert_eq!(gone.plane(), Some(&top));
        assert_eq!(
            cap_starts(&[cut], cut.axis, 10.0, gone.plane()).unwrap(),
            vec![(false, 0.0)]
        );
        let entities = sketch_entities(&cut.high_curves, &top).unwrap();
        assert!(
            entities
                .iter()
                .any(|e| e["type"] == "circle" && e["radius"] == 27.5),
            "{entities:?}"
        );
        // Its note says what the file no longer has; an extrusion whose
        // sketch is gone has no plane to start from.
        assert!(gone.note().contains("its sketch no longer has the curves"));
        assert_eq!(Gone::Sketch.plane(), None);
        assert!(Gone::Texts(top).note().contains("sketch texts"));
    }

    #[test]
    fn letters_whose_texts_are_gone_start_in_their_sketchs_plane() {
        // A 3 mm cut of two letters whose pockets an earlier 0.5 mm cut of
        // the same letters made (mitcad#4030): the history shows the
        // material between the pockets' floor and 3 mm, 2.5 mm high, and
        // the cut starts in the plane of the sketch the texts were in.
        let (a, b) = (piece(-15.1, -12.6), piece(-15.1, -12.6));
        let along = [&a, &b];
        let starts = cap_starts(&along, [0.0, 0.0, 1.0], 3.0, Some(&bottom())).unwrap();
        assert_eq!(starts.len(), 1);
        let (low, h) = starts[0];
        assert!(low, "the low caps, moved down into the sketch's plane");
        assert!((h + 15.6).abs() < 1e-12, "{h}");
        // A new body of the letters 2 mm high from the plane: its low caps
        // lie in it already.
        let c = piece(-15.6, -13.6);
        let starts = cap_starts(&[&c], [0.0, 0.0, 1.0], 2.0, Some(&bottom())).unwrap();
        assert_eq!(starts, vec![(true, -15.6)]);
        // A sketch above the pieces: they run down from it.
        let top = SketchFrame {
            origin: [0.0, 0.0, -10.0],
            ..bottom()
        };
        let starts = cap_starts(&[&c], [0.0, 0.0, 1.0], 2.0, Some(&top)).unwrap();
        assert_eq!(starts, vec![(false, -10.0)]);
        // A sketch not at right angles to the axis gives no start along it.
        let side = SketchFrame {
            origin: [0.0, 0.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        };
        assert_eq!(cap_starts(&[&c], [0.0, 0.0, 1.0], 2.0, Some(&side)), None);
    }

    #[test]
    fn without_a_profile_plane_both_caps_start_and_short_pieces_the_far_ends() {
        let full = piece(0.0, 2.5);
        assert_eq!(
            cap_starts(&[&full], [0.0, 0.0, 1.0], 2.5, None).unwrap(),
            vec![(true, 0.0), (false, 2.5)]
        );
        // Shorter than the distance: also from where the distance ends.
        let short = piece(0.0, 2.0);
        assert_eq!(
            cap_starts(&[&short], [0.0, 0.0, 1.0], 3.0, None).unwrap(),
            vec![(true, 0.0), (false, 2.0), (true, -1.0), (false, 3.0)]
        );
    }

    #[test]
    fn the_regions_inside_a_cap_with_a_hole_leave_the_hole_out() {
        let frame = SketchFrame::XY;
        let mut curves = rectangle(40.0, 30.0, 0.0);
        curves.push(Curve3::Conic {
            center: [20.0, 15.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 3.0,
            minor: 3.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        });
        let square =
            |x0: f64, y0: f64, s: f64| vec![[x0, y0], [x0 + s, y0], [x0 + s, y0 + s], [x0, y0 + s]];
        let outlines = vec![
            // The plate's region (its outline; the hole is a hole of it).
            vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]],
            // The hole's own region (sampled as a square inside it).
            square(18.5, 13.5, 3.0),
            // A region outside the cap.
            square(50.0, 0.0, 5.0),
        ];
        assert_eq!(regions_inside(&outlines, &curves, &frame), vec![0]);
    }
}

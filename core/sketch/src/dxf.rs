// SPDX-License-Identifier: MIT
//! A DXF drawing into a sketch (U6, `sketch.import_dxf`): lines, arcs,
//! circles, ellipses and elliptical arcs, splines, points and text, in
//! millimetres, moved by an offset. End points and centres closer than a
//! micrometre's thousandth become one sketch point, so that the curves are
//! joined end to end; nothing is constrained or
//! dimensioned. Export is in `exchange.rs` (`sketch_drawing`).
//!
//! Two loose curve ends (ends no other curve meets) that lie closer than
//! [`LOOSE_ENDS`] to each other, each the other's nearest, are one point
//! too (mitcad#4514): a drawing written by another program may leave a
//! contour's corner open by a hundredth of a micrometre, which leaves its
//! outline without a profile. A line's end moves onto the other curve's;
//! ends farther apart, an end beside a joint of other curves and three
//! ends close together stay as they are, so an open contour stays open.
//!
//! A spline by control points comes in the form the geometry kernel can
//! build (mitcad#4682, `dxf_spline.rs`): one whose inner knot repeats
//! more than its degree (a chain of Bézier pieces written as one spline)
//! was kept as drawn, which the view could not draw nor a profile build, so
//! its curves were gone after Finish Sketch. Fit points at the place of
//! the one before go, and an elliptical arc whose ends meet is the ellipse
//! or, a sliver, left out: the sketch refused the whole drawing for them.
//!
//! The import reads no layer: every entity is profile geometry, unless the
//! caller says otherwise entity by entity ([`insert_drawing_as`] and
//! [`DxfRole`], mitcad#5190): a sketch's construction geometry and center
//! lines copied into a drawing and back come back as they were.

use std::collections::{BTreeSet, HashMap};
use std::f64::consts::TAU;

use mitcad_dxf::{Drawing, Geometry, Point2, Spline};

use super::dxf_spline::{SplinePiece, kernel_pieces};
use super::edit::SketchEdit;
use super::{Entity, EntityKind, SketchText};
use crate::ids::EntityUid;

/// What a drawing added to a sketch.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DxfInsert {
    pub curves: usize,
    pub points: usize,
    pub texts: usize,
    /// Entities left out, with the reason.
    pub skipped: Vec<String>,
    /// Of `curves`, those made construction geometry, and those made center
    /// lines ([`DxfRole`], mitcad#5190).
    pub construction: usize,
    pub center_lines: usize,
    /// Of `points`, those made construction points (mitcad#5190).
    pub construction_points: usize,
    /// The curves each of the drawing's entities became, by its index in
    /// the drawing (mitcad#5795: Insert Sheet Parts keeps which file
    /// entity and layer made which curve): empty for an entity left out, a
    /// point or a text, several for a spline made of pieces.
    pub entity_curves: Vec<Vec<EntityUid>>,
}

/// What a drawing's entity becomes in a sketch (mitcad#5190): profile
/// geometry (the default), construction geometry, or a center line (a
/// line; any other curve is then construction geometry). A point is a
/// construction point only when it is a point of its own, no curve's end
/// or center.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DxfRole {
    #[default]
    Profile,
    Construction,
    CenterLine,
}

/// Points closer than this (mm) are one.
const TOLERANCE: f64 = 1e-6;
/// The side of a cell of the point index; larger than the tolerance, so
/// that a match lies in the point's cell or a neighbour.
const CELL: f64 = 1e-4;
/// Two loose ends closer than this (mm, a tenth of a micrometre) are one
/// point (mitcad#4514); no larger than [`CELL`], so that the partner lies
/// in the end's cell or a neighbour.
pub const LOOSE_ENDS: f64 = 1e-4;

/// The points in a cell of the index, with their positions.
type Cell = Vec<(EntityUid, [f64; 2])>;

/// The shared points made so far, by position (also the SVG import's).
#[derive(Default)]
pub(super) struct SharedPoints {
    cells: HashMap<(i64, i64), Cell>,
    pub(super) made: usize,
    /// Loose ends moved onto their partners (mitcad#4514): from, to.
    moved: Vec<([f64; 2], [f64; 2])>,
}

impl SharedPoints {
    fn cell(p: [f64; 2]) -> (i64, i64) {
        ((p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64)
    }

    /// The point at a curve's end: as [`Self::at`], where a loose end
    /// joined to its partner (mitcad#4514) is at the partner's place.
    fn at_end(&mut self, edit: &mut SketchEdit<'_>, p: [f64; 2]) -> EntityUid {
        let p = self
            .moved
            .iter()
            .find(|(from, _)| *from == p)
            .map_or(p, |(_, to)| *to);
        self.at(edit, p)
    }

    /// The point at a position: an earlier one within the tolerance, or a
    /// new one.
    pub(super) fn at(&mut self, edit: &mut SketchEdit<'_>, p: [f64; 2]) -> EntityUid {
        let (cx, cy) = Self::cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(found) = self.cells.get(&(cx + dx, cy + dy)).and_then(|points| {
                    points
                        .iter()
                        .find(|(_, q)| (q[0] - p[0]).hypot(q[1] - p[1]) <= TOLERANCE)
                }) {
                    return found.0;
                }
            }
        }
        let id = edit.add_point(p);
        self.cells.entry((cx, cy)).or_default().push((id, p));
        self.made += 1;
        id
    }
}

fn finite(points: &[[f64; 2]]) -> bool {
    points.iter().flatten().all(|v| v.is_finite())
}

/// An end of one of the drawing's open curves: its place, its entity and
/// whether that is a line.
struct CurveEnd {
    at: [f64; 2],
    entity: usize,
    line: bool,
}

/// The ends of the drawing's open curves, placed by `place`, as the
/// insertion below makes them.
fn curve_ends(drawing: &Drawing, place: &dyn Fn(Point2) -> [f64; 2]) -> Vec<CurveEnd> {
    let mut out = Vec::new();
    for (entity, e) in drawing.entities.iter().enumerate() {
        let mut push = |at: [f64; 2], line: bool| {
            if finite(&[at]) {
                out.push(CurveEnd { at, entity, line });
            }
        };
        match &e.geometry {
            Geometry::Line { start, end } => {
                let (a, b) = (place(*start), place(*end));
                if (a[0] - b[0]).hypot(a[1] - b[1]) > TOLERANCE {
                    push(a, true);
                    push(b, true);
                }
            }
            Geometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } if end_angle - start_angle < TAU - 1e-12 => {
                let c = place(*center);
                let on = |angle: f64| [c[0] + radius * angle.cos(), c[1] + radius * angle.sin()];
                push(on(*start_angle), false);
                push(on(*end_angle), false);
            }
            Geometry::Ellipse {
                center,
                major_axis,
                ratio,
                start_param,
                end_param,
            } if !e.geometry.is_full_ellipse() => {
                let c = place(*center);
                let minor_axis = major_axis.perp() * *ratio;
                let on = |t: f64| {
                    let p = *major_axis * t.cos() + minor_axis * t.sin();
                    [c[0] + p.x, c[1] + p.y]
                };
                push(on(*start_param), false);
                push(on(*end_param), false);
            }
            Geometry::Spline(spline) => {
                // The ends of the pieces the insertion makes (mitcad#4682).
                let degree = spline.degree as usize;
                if has_control_polygon(spline) {
                    for piece in control_pieces(spline).unwrap_or_default() {
                        if piece.clamped_start(degree) {
                            push(place(piece.control[0]), false);
                        }
                        if piece.clamped_end(degree) {
                            push(place(piece.control[piece.control.len() - 1]), false);
                        }
                    }
                } else if let Ok(fit) = fit_points(spline, place) {
                    push(fit[0], false);
                    push(fit[fit.len() - 1], false);
                }
            }
            _ => {}
        }
    }
    out
}

/// The loose ends to move onto their partners (mitcad#4514): from, to.
/// The ends are taken as one point where they lie within [`TOLERANCE`], as
/// the insertion does; an end no other curve meets is loose. Two loose
/// ends of different curves within [`LOOSE_ENDS`] of each other are
/// joined when each is the other's nearest end of all (loose or not): a
/// line's end moves onto the other curve's, else the later curve's onto
/// the earlier one's.
fn loose_end_joins(ends: &[CurveEnd]) -> Vec<([f64; 2], [f64; 2])> {
    // The places the ends make, each with the ends there.
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut places: Vec<([f64; 2], Vec<usize>)> = Vec::new();
    for (i, end) in ends.iter().enumerate() {
        let (cx, cy) = SharedPoints::cell(end.at);
        let found = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy)))
            .filter_map(|cell| cells.get(&cell))
            .flatten()
            .copied()
            .find(|&k| {
                let q = places[k].0;
                (q[0] - end.at[0]).hypot(q[1] - end.at[1]) <= TOLERANCE
            });
        match found {
            Some(k) => places[k].1.push(i),
            None => {
                cells.entry((cx, cy)).or_default().push(places.len());
                places.push((end.at, vec![i]));
            }
        }
    }
    let distance = |a: usize, b: usize| {
        let (p, q) = (places[a].0, places[b].0);
        (p[0] - q[0]).hypot(p[1] - q[1])
    };
    // The nearest other place within reach, and whether it is the only one
    // that near.
    let nearest = |k: usize| -> Option<usize> {
        let (cx, cy) = SharedPoints::cell(places[k].0);
        let mut best: Option<(f64, usize)> = None;
        let mut tied = false;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &j in cells.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                    let d = distance(k, j);
                    if j == k || d > LOOSE_ENDS {
                        continue;
                    }
                    match best {
                        Some((b, _)) if d > b => {}
                        Some((b, _)) if d == b => tied = true,
                        _ => {
                            best = Some((d, j));
                            tied = false;
                        }
                    }
                }
            }
        }
        best.filter(|_| !tied).map(|(_, j)| j)
    };
    let loose = |k: usize| places[k].1.len() == 1;
    let mut out = Vec::new();
    for k in 0..places.len() {
        if !loose(k) {
            continue;
        }
        let Some(j) = nearest(k) else { continue };
        if j < k || !loose(j) || nearest(j) != Some(k) {
            continue;
        }
        let (a, b) = (&ends[places[k].1[0]], &ends[places[j].1[0]]);
        if a.entity == b.entity {
            continue;
        }
        // A line's end goes onto the curve's; else the later onto the
        // earlier.
        let (moving, staying) = match (a.line, b.line) {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ if a.entity > b.entity => (a, b),
            _ => (b, a),
        };
        out.push((moving.at, staying.at));
    }
    out
}

/// Adds the drawing's entities to the sketch being edited, moved by `at`,
/// all of them profile geometry.
pub fn insert_drawing(
    edit: &mut SketchEdit<'_>,
    drawing: &Drawing,
    at: [f64; 2],
) -> Result<DxfInsert, String> {
    insert_drawing_as(edit, drawing, at, &[])
}

/// As [`insert_drawing`], each entity as `roles` says (by its index in the
/// drawing; one past the end of `roles` is profile geometry, mitcad#5190).
pub fn insert_drawing_as(
    edit: &mut SketchEdit<'_>,
    drawing: &Drawing,
    at: [f64; 2],
    roles: &[DxfRole],
) -> Result<DxfInsert, String> {
    let mut shared = SharedPoints::default();
    // The points of construction points, made so once the curves are in.
    let mut construction_points: Vec<EntityUid> = Vec::new();
    let mut result = DxfInsert::default();
    let place = |p: Point2| [p.x + at[0], p.y + at[1]];
    shared.moved = loose_end_joins(&curve_ends(drawing, &place));
    for (index, entity) in drawing.entities.iter().enumerate() {
        let role = roles.get(index).copied().unwrap_or_default();
        // The entity's record (mitcad#5795), filled by `add_curve`.
        result.entity_curves.push(Vec::new());
        let skip = |result: &mut DxfInsert, why: &str| {
            result
                .skipped
                .push(format!("entity {index} (layer {}): {why}", entity.layer));
        };
        match &entity.geometry {
            Geometry::Point(p) => {
                let p = place(*p);
                if finite(&[p]) {
                    let made = shared.made;
                    let id = shared.at(edit, p);
                    // A point of its own: not one made before.
                    if role != DxfRole::Profile && shared.made > made {
                        construction_points.push(id);
                    }
                } else {
                    skip(&mut result, "a point that is not finite");
                }
            }
            Geometry::Line { start, end } => {
                let (a, b) = (place(*start), place(*end));
                if !finite(&[a, b]) || (a[0] - b[0]).hypot(a[1] - b[1]) <= TOLERANCE {
                    skip(&mut result, "a line without length");
                    continue;
                }
                let start = shared.at_end(edit, a);
                let end = shared.at_end(edit, b);
                add_curve(
                    edit,
                    &mut result,
                    role,
                    EntityKind::Line {
                        start,
                        end,
                        centerline: false,
                    },
                );
            }
            Geometry::Circle { center, radius, .. } => {
                let c = place(*center);
                if !finite(&[c]) || !(radius.is_finite() && *radius > TOLERANCE) {
                    skip(&mut result, "a circle without radius");
                    continue;
                }
                let center = shared.at(edit, c);
                add_curve(
                    edit,
                    &mut result,
                    role,
                    EntityKind::Circle {
                        center,
                        radius: *radius,
                        start: 0.0,
                    },
                );
            }
            Geometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                let c = place(*center);
                if !finite(&[c]) || !(radius.is_finite() && *radius > TOLERANCE) {
                    skip(&mut result, "an arc without radius");
                    continue;
                }
                let center = shared.at(edit, c);
                if end_angle - start_angle >= TAU - 1e-12 {
                    add_curve(
                        edit,
                        &mut result,
                        role,
                        EntityKind::Circle {
                            center,
                            radius: *radius,
                            start: 0.0,
                        },
                    );
                    continue;
                }
                let on = |angle: f64| [c[0] + radius * angle.cos(), c[1] + radius * angle.sin()];
                let start = shared.at_end(edit, on(*start_angle));
                let end = shared.at_end(edit, on(*end_angle));
                if start == end {
                    skip(&mut result, "an arc too short to keep");
                    continue;
                }
                add_curve(
                    edit,
                    &mut result,
                    role,
                    EntityKind::Arc { center, start, end },
                );
            }
            Geometry::Ellipse {
                center,
                major_axis,
                ratio,
                start_param,
                end_param,
            } => {
                let c = place(*center);
                let major = major_axis.length();
                let minor_radius = major * ratio;
                if !finite(&[c]) || !(major > TOLERANCE && minor_radius > TOLERANCE) {
                    skip(&mut result, "an ellipse without size");
                    continue;
                }
                let minor_axis = major_axis.perp() * *ratio;
                let on = |t: f64| {
                    let p = *major_axis * t.cos() + minor_axis * t.sin();
                    [c[0] + p.x, c[1] + p.y]
                };
                // Ends at one place (mitcad#4682): the sketch takes no
                // elliptical arc without two ends, and refused the whole
                // drawing for it. Nearly all round, it is the ellipse; a
                // sliver is left out.
                let (a, b) = (on(*start_param), on(*end_param));
                let closed = (a[0] - b[0]).hypot(a[1] - b[1]) <= TOLERANCE;
                if closed && (end_param - start_param).abs() < std::f64::consts::PI {
                    skip(&mut result, "an elliptical arc too short to keep");
                    continue;
                }
                let center = shared.at(edit, c);
                // The end of the major axis is the ellipse's own handle.
                let major_point = edit.add_point([c[0] + major_axis.x, c[1] + major_axis.y]);
                if closed || entity.geometry.is_full_ellipse() {
                    add_curve(
                        edit,
                        &mut result,
                        role,
                        EntityKind::Ellipse {
                            center,
                            major: major_point,
                            minor_radius,
                        },
                    );
                    continue;
                }
                let start = shared.at_end(edit, on(*start_param));
                let end = shared.at_end(edit, on(*end_param));
                if start == end {
                    skip(&mut result, "an elliptical arc too short to keep");
                    continue;
                }
                add_curve(
                    edit,
                    &mut result,
                    role,
                    EntityKind::EllipticalArc {
                        center,
                        major: major_point,
                        minor_radius,
                        start,
                        end,
                    },
                );
            }
            // A spline the kernel cannot build as it is drawn comes as the
            // pieces it can (mitcad#4682).
            Geometry::Spline(spline) => match spline_kinds(edit, &mut shared, spline, &place) {
                Ok(kinds) => {
                    for kind in kinds {
                        add_curve(edit, &mut result, role, kind);
                    }
                }
                Err(why) => skip(&mut result, &why),
            },
            Geometry::Text(text) => {
                let content = text.content.trim();
                let p = place(text.position);
                if content.is_empty()
                    || !finite(&[p])
                    || !(text.height.is_finite() && text.height > 0.0)
                {
                    skip(&mut result, "an empty text");
                    continue;
                }
                edit.text(SketchText {
                    angle: text.rotation,
                    ..SketchText::new(EntityUid(0), content, p, text.height)
                })?;
                result.texts += 1;
            }
        }
    }
    result.points = shared.made;
    result.construction_points = mark_construction_points(edit, &construction_points);
    if result.curves == 0 && result.points == 0 && result.texts == 0 {
        return Err("the drawing has nothing a sketch can hold".to_owned());
    }
    Ok(result)
}

/// Adds a curve as `role` says: a center line (a line), construction
/// geometry, or profile geometry.
fn add_curve(edit: &mut SketchEdit<'_>, result: &mut DxfInsert, role: DxfRole, kind: EntityKind) {
    let id = edit.id();
    let mut entity = Entity::new(id, kind);
    match (role, &mut entity.kind) {
        (DxfRole::Profile, _) => {}
        (DxfRole::CenterLine, EntityKind::Line { centerline, .. }) => {
            *centerline = true;
            result.center_lines += 1;
        }
        _ => {
            entity.construction = true;
            result.construction += 1;
        }
    }
    edit.push(entity);
    result.curves += 1;
    if let Some(made) = result.entity_curves.last_mut() {
        made.push(id);
    }
}

/// Makes `points` construction points, those no curve uses (a later curve
/// may end at one); returns how many.
fn mark_construction_points(edit: &mut SketchEdit<'_>, points: &[EntityUid]) -> usize {
    if points.is_empty() {
        return 0;
    }
    let used: BTreeSet<EntityUid> = edit
        .def
        .entities
        .iter()
        .flat_map(|e| e.kind.points())
        .collect();
    let marked: BTreeSet<EntityUid> = points
        .iter()
        .copied()
        .filter(|id| !used.contains(id))
        .collect();
    for e in &mut edit.def.entities {
        if marked.contains(&e.id) {
            e.construction = true;
        }
    }
    marked.len()
}

/// Whether a spline comes by its control points (else by its fit points).
fn has_control_polygon(spline: &Spline) -> bool {
    let (degree, n) = (spline.degree as usize, spline.control_points.len());
    degree >= 1 && n > degree && spline.knots.len() == n + degree + 1
}

/// A spline by its control points as the pieces the geometry kernel can
/// build (mitcad#4682, `dxf_spline.rs`), in the drawing's place.
fn control_pieces(spline: &Spline) -> Result<Vec<SplinePiece>, String> {
    kernel_pieces(
        spline.degree as usize,
        &spline.control_points,
        &spline.weights,
        &spline.knots,
        TOLERANCE,
    )
}

/// A spline's fit points, placed, without a point at the place of the one
/// before it (the spline through them needs distinct consecutive points);
/// the last one kept is the drawing's last.
fn fit_points(
    spline: &Spline,
    place: &dyn Fn(Point2) -> [f64; 2],
) -> Result<Vec<[f64; 2]>, String> {
    let all: Vec<[f64; 2]> = spline.fit_points.iter().map(|p| place(*p)).collect();
    if !finite(&all) {
        return Err("a spline that is not finite".to_owned());
    }
    let apart = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) > TOLERANCE;
    let mut fit: Vec<[f64; 2]> = Vec::with_capacity(all.len());
    for p in &all {
        match fit.last() {
            Some(last) if !apart(*last, *p) => {}
            _ => fit.push(*p),
        }
    }
    if fit.len() < 2 {
        return Err("a spline whose fit points all lie at one place".to_owned());
    }
    if let (Some(kept), Some(last)) = (fit.last_mut(), all.last()) {
        *kept = *last;
    }
    Ok(fit)
}

/// A spline by its control points, knots and weights (as the pieces the
/// geometry kernel can build, mitcad#4682), or through its fit points; the
/// ends of a clamped piece join other curves.
fn spline_kinds(
    edit: &mut SketchEdit<'_>,
    shared: &mut SharedPoints,
    spline: &Spline,
    place: &dyn Fn(Point2) -> [f64; 2],
) -> Result<Vec<EntityKind>, String> {
    let degree = spline.degree as usize;
    if has_control_polygon(spline) {
        let pieces = control_pieces(spline)?;
        if !pieces
            .iter()
            .all(|piece| finite(&piece.control.iter().map(|p| place(*p)).collect::<Vec<_>>()))
        {
            return Err("a spline that is not finite".to_owned());
        }
        let mut kinds = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let n = piece.control.len();
            let (start, end) = (piece.clamped_start(degree), piece.clamped_end(degree));
            let mut ids = Vec::with_capacity(n);
            for (i, p) in piece.control.iter().enumerate() {
                let p = place(*p);
                ids.push(if (i == 0 && start) || (i == n - 1 && end) {
                    shared.at_end(edit, p)
                } else {
                    edit.add_point(p)
                });
            }
            kinds.push(EntityKind::Spline {
                degree: spline.degree,
                control: ids,
                weights: piece.weights,
                knots: piece.knots,
            });
        }
        return Ok(kinds);
    }
    if spline.fit_points.len() >= 2 {
        let fit = fit_points(spline, place)?;
        let last = fit.len() - 1;
        let points = fit
            .iter()
            .enumerate()
            .map(|(i, p)| {
                if i == 0 || i == last {
                    shared.at_end(edit, *p)
                } else {
                    edit.add_point(*p)
                }
            })
            .collect();
        return Ok(vec![EntityKind::FittedSpline {
            points,
            closed: false,
            tangents: Vec::new(),
        }]);
    }
    Err("a spline without a valid control polygon or fit points".to_owned())
}

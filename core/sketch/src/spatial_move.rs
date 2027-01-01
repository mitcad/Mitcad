// SPDX-License-Identifier: MIT
//! Move/Copy of 3D sketch geometry (mitcad#6144): points, lines, arcs,
//! circles and splines moved once by a rigid map ([`SpatialMap`]: a
//! translation, or a turn about an axis), or copied where the map takes
//! them.
//!
//! **A move** ([`SpatialEdit::move_entities`]) keeps the relations, as the
//! planar sketch's Move/Copy does: every moved point starts the solve at
//! its image and is pulled there ([`SpatialEdit::drag`]) as far as the
//! relations let it. What is wholly in the moved geometry turns with it, so
//! that a turn is rigid:
//!
//! - arcs' and circles' normals and fit-point splines' end tangents;
//! - a plane-bound arc or circle turned off the frame's axes gets a free
//!   normal held along its turned direction, as a circle drawn on a rotated
//!   plane has it;
//! - the relations and dimensions along a direction or in a plane
//!   (alignments, planar relations of shapes, plane memberships, offsets):
//!   along the turned direction or in the turned plane, a frame axis again
//!   where the turn puts them on one.
//!
//! What holds a moved point where it is (a fixed point, an attachment, On
//! Sketch Plane, a relation to geometry that stays) is kept and stops the
//! move short; [`SpatialMoved::held`] says by how much and what holds it. A
//! turn out of the sketch plane of geometry On Sketch Plane keeps there
//! would flatten it, and is refused in words.
//!
//! **A copy** ([`SpatialEdit::copy_moved`]) is geometry of its own: it has
//! the relations among the copied entities, turned with them, and none of
//! the dimensions; what ties an original to its place or to other geometry
//! is not copied (On Sketch Plane is, for a copy that stays in the plane).

use std::collections::{BTreeMap, BTreeSet};

/// The rigid maps of a move, for the callers that have no solver.
pub use mitcad_solver::SpatialMap;
use mitcad_vec3::{distance, dot, sub, unit};

use crate::ids::EntityUid;
use crate::modify::quarter_turned;
use crate::spatial::{
    SpatialAxis, SpatialConstraintKind, SpatialCurve, SpatialCurveKind, SpatialDimensionKind,
    SpatialDirection, SpatialFrame, SpatialPlane, SpatialSense, SpatialSketchDef,
};
use crate::spatial_clipboard::renamed;
use crate::spatial_edit::SpatialEdit;
use crate::spatial_pattern::{SpatialLine, copyable};
use crate::{ConstraintKind, ConstraintUid, DimensionKind, Ref, said};

/// A moved point farther than this (mm) from its image was held.
const SHORT: f64 = 1e-3;
/// A turned normal farther than this from its image was held.
const UNTURNED: f64 = 1e-6;
/// How far from square to the other axes a direction on an axis may be.
const SQUARE: f64 = 1e-9;

/// What was moved and where it was to go ([`SpatialEdit::move_entities`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpatialMoved {
    /// Every moved point's image.
    pub points: Vec<(EntityUid, [f64; 3])>,
    /// Every moved arc's and circle's turned unit normal.
    pub normals: Vec<(EntityUid, [f64; 3])>,
    /// The curves moved whole.
    pub curves: BTreeSet<EntityUid>,
}

/// What holds geometry that a move did not take to its images, the first
/// that applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SpatialHeldBy {
    /// A fixed point or entity.
    Fixed,
    /// An attachment, a point on a face or on a reference curve.
    Linked,
    /// On Sketch Plane.
    SketchPlane,
    /// A relation or dimension to geometry that stays, a plane, a pattern.
    Relation,
}

/// What a move was held by ([`SpatialMoved::held`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SpatialHeld {
    /// How far (mm) the point stopped farthest from its image is from it.
    pub short: f64,
    pub by: SpatialHeldBy,
    /// The relations and dimensions that hold it, of the kind `by` says.
    pub relations: Vec<ConstraintUid>,
    /// The points stopped short of their images.
    pub points: Vec<EntityUid>,
    /// The arcs and circles whose normals did not turn whole.
    pub unturned: Vec<EntityUid>,
}

/// A relation or dimension that has no form in the plane a turn takes it
/// to.
struct Unturnable;

/// The points and curves a move or copy takes.
struct Taken {
    points: BTreeSet<EntityUid>,
    curves: BTreeSet<EntityUid>,
}

impl Taken {
    fn all(&self, points: &[EntityUid], curves: &[EntityUid]) -> bool {
        points.iter().all(|p| self.points.contains(p))
            && curves.iter().all(|c| self.curves.contains(c))
    }
}

/// Whether a map turns directions (a translation does not).
fn turns(map: &SpatialMap) -> bool {
    map.linear
        .iter()
        .flatten()
        .zip(SpatialMap::IDENTITY.linear.iter().flatten())
        .any(|(a, b)| (a - b).abs() > 1e-12)
}

/// A unit direction's image, of unit length.
fn turned(map: &SpatialMap, direction: [f64; 3]) -> [f64; 3] {
    let image = map.turn(direction);
    unit(image).unwrap_or(image)
}

/// The frame axis a unit direction lies along, with its sense.
fn along_axis(d: [f64; 3]) -> Option<SpatialDirection> {
    (0..3).find_map(|k| {
        let square = (0..3).all(|i| i == k || d[i].abs() <= SQUARE);
        let axis = SpatialAxis::of_index(k)?;
        let sense = if d[k] < 0.0 {
            SpatialSense::Negative
        } else {
            SpatialSense::Positive
        };
        square.then_some(SpatialDirection { axis, sense })
    })
}

/// A line held along the unit direction `d`.
fn aligned(line: EntityUid, d: [f64; 3]) -> SpatialConstraintKind {
    match along_axis(d) {
        Some(SpatialDirection { axis, sense }) => {
            SpatialConstraintKind::Align { line, axis, sense }
        }
        None => SpatialConstraintKind::AlignAlong {
            line,
            direction: d,
            sense: SpatialSense::Positive,
        },
    }
}

/// The signed offset from `a` to `b` along the unit direction `d`: along a
/// frame axis where `d` lies on one, from `b` to `a` where it points
/// against it.
fn offset(a: EntityUid, b: EntityUid, d: [f64; 3]) -> SpatialDimensionKind {
    match along_axis(d) {
        Some(SpatialDirection {
            axis,
            sense: SpatialSense::Positive,
        }) => SpatialDimensionKind::Offset { a, b, axis },
        Some(SpatialDirection {
            axis,
            sense: SpatialSense::Negative,
        }) => SpatialDimensionKind::Offset { a: b, b: a, axis },
        None => SpatialDimensionKind::OffsetAlong { a, b, direction: d },
    }
}

/// `plane`'s in-plane x direction and its normal, turned.
fn turned_plane(map: &SpatialMap, plane: SpatialPlane) -> ([f64; 3], [f64; 3]) {
    (
        turned(map, plane.place([1.0, 0.0], 0.0)),
        turned(map, plane.normal()),
    )
}

/// Whether planar `refs` name an arc, or a spline.
fn names_arc_or_spline(def: &SpatialSketchDef, refs: &[Ref]) -> (bool, bool) {
    let mut found = (false, false);
    for r in refs {
        if let Ref::Curve(c) | Ref::Mid(c) = r
            && let Some(curve) = def.curve(*c)
        {
            found.0 |= matches!(curve.kind, SpatialCurveKind::Arc { .. });
            found.1 |= curve.is_spline();
        }
    }
    found
}

/// Whether a planar relation or dimension on `refs` can be solved in the
/// frame plane square to `to`: an arc must run counter-clockwise about its
/// axis, a spline lies in the sketch plane.
fn fits_axis(def: &SpatialSketchDef, refs: &[Ref], to: SpatialDirection) -> bool {
    let (arc, spline) = names_arc_or_spline(def, refs);
    !(arc && to.sense == SpatialSense::Negative) && !(spline && to.axis != SpatialAxis::Z)
}

/// A planar relation in the frame `x`, `normal` of a rotated plane: of
/// points, lines and circles only.
fn in_frame(
    def: &SpatialSketchDef,
    relation: &ConstraintKind,
    x: [f64; 3],
    normal: [f64; 3],
) -> Result<SpatialConstraintKind, Unturnable> {
    let (arc, spline) = names_arc_or_spline(def, &relation.refs());
    if arc || spline || matches!(relation, ConstraintKind::EqualSpacing { .. }) {
        return Err(Unturnable);
    }
    Ok(SpatialConstraintKind::InFrame {
        relation: relation.clone(),
        frame: SpatialFrame::new(x, normal).map_err(|_| Unturnable)?,
    })
}

/// The planar relation of the frame plane square to `normal`, turned.
fn in_plane(
    def: &SpatialSketchDef,
    relation: &ConstraintKind,
    normal: SpatialAxis,
    map: &SpatialMap,
) -> Result<SpatialConstraintKind, Unturnable> {
    let (x, n) = turned_plane(map, SpatialPlane::Axis(normal));
    let Some(to) = along_axis(n) else {
        return in_frame(def, relation, x, n);
    };
    let relation = match quarter_turned(relation) {
        None => relation.clone(),
        // Level or plumb: along the new plane's first axis, along its
        // second, or in between.
        Some(quarter) => {
            let across = dot(x, to.axis.place([1.0, 0.0], 0.0)).abs();
            if across >= 1.0 - SQUARE {
                relation.clone()
            } else if across <= SQUARE {
                quarter
            } else {
                return in_frame(def, relation, x, n);
            }
        }
    };
    if !fits_axis(def, &relation.refs(), to) {
        return Err(Unturnable);
    }
    Ok(SpatialConstraintKind::InPlane {
        relation,
        normal: to.axis,
    })
}

/// Points kept in one plane, turned.
fn plane_bound(
    points: &[EntityUid],
    plane: SpatialPlane,
    map: &SpatialMap,
) -> Result<SpatialConstraintKind, Unturnable> {
    let points = points.to_vec();
    let (x, n) = turned_plane(map, plane);
    Ok(match along_axis(n) {
        Some(to) => SpatialConstraintKind::PlaneBound {
            points,
            normal: to.axis,
        },
        None => SpatialConstraintKind::FrameBound {
            points,
            frame: SpatialFrame::new(x, n).map_err(|_| Unturnable)?,
        },
    })
}

/// A relation wholly on turned geometry, turned with it; None for one that
/// means the same in any direction, or that holds a place or a plane of its
/// own.
fn turned_relation(
    def: &SpatialSketchDef,
    kind: &SpatialConstraintKind,
    map: &SpatialMap,
) -> Result<Option<SpatialConstraintKind>, Unturnable> {
    use SpatialConstraintKind as K;
    let signed = |direction: &[f64; 3], sense: &SpatialSense| {
        turned(map, direction.map(|v| v * sense.sign()))
    };
    let of_axis = |axis: &SpatialAxis, sense: &SpatialSense| {
        turned(
            map,
            SpatialDirection {
                axis: *axis,
                sense: *sense,
            }
            .unit(),
        )
    };
    let segment_along = |segment, d: [f64; 3]| match along_axis(d) {
        Some(SpatialDirection { axis, sense }) => K::SegmentAlign {
            segment,
            axis,
            sense,
        },
        None => K::SegmentAlignAlong {
            segment,
            direction: d,
            sense: SpatialSense::Positive,
        },
    };
    Ok(Some(match kind {
        K::Align { line, axis, sense } => aligned(*line, of_axis(axis, sense)),
        K::AlignAlong {
            line,
            direction,
            sense,
        } => aligned(*line, signed(direction, sense)),
        K::NormalAlign { curve, axis, sense } => {
            let d = of_axis(axis, sense);
            match along_axis(d) {
                Some(SpatialDirection { axis, sense }) => K::NormalAlign {
                    curve: *curve,
                    axis,
                    sense,
                },
                None => K::NormalAlong {
                    curve: *curve,
                    direction: d,
                },
            }
        }
        K::NormalAlong { curve, direction } => K::NormalAlong {
            curve: *curve,
            direction: turned(map, *direction),
        },
        K::SegmentAlign {
            segment,
            axis,
            sense,
        } => segment_along(*segment, of_axis(axis, sense)),
        K::SegmentAlignAlong {
            segment,
            direction,
            sense,
        } => segment_along(*segment, signed(direction, sense)),
        K::InPlane { relation, normal } => in_plane(def, relation, *normal, map)?,
        // Its circles have free normals, which a frame plane's relations do
        // not take: it stays a rotated plane's.
        K::InFrame { relation, frame } => {
            let (x, n) = turned_plane(map, SpatialPlane::Frame(*frame));
            in_frame(def, relation, x, n)?
        }
        K::PlaneBound { points, normal } => plane_bound(points, SpatialPlane::Axis(*normal), map)?,
        K::FrameBound { points, frame } => plane_bound(points, SpatialPlane::Frame(*frame), map)?,
        K::Coincident { .. }
        | K::Fix { .. }
        | K::Attach { .. }
        | K::PointOn { .. }
        | K::Midpoint { .. }
        | K::Tangent { .. }
        | K::Equal { .. }
        | K::OnSketchPlane { .. }
        | K::InPlaneFixed { .. }
        | K::OnFace { .. }
        | K::Parallel { .. }
        | K::Perpendicular { .. }
        | K::Symmetric { .. }
        | K::Concentric { .. }
        | K::Curvature { .. }
        | K::OnPlane { .. }
        | K::SegmentParallel { .. }
        | K::SegmentPerpendicular { .. }
        | K::SegmentEqual { .. } => return Ok(None),
    }))
}

/// A dimension wholly on turned geometry, turned with it; None for one that
/// measures the same in any direction.
fn turned_dimension(
    def: &SpatialSketchDef,
    kind: &SpatialDimensionKind,
    map: &SpatialMap,
) -> Result<Option<SpatialDimensionKind>, Unturnable> {
    use SpatialDimensionKind as D;
    let (dimension, normal) = match kind {
        D::Offset { a, b, axis } => {
            return Ok(Some(offset(*a, *b, turned(map, axis.place([0.0; 2], 1.0)))));
        }
        D::OffsetAlong { a, b, direction } => {
            return Ok(Some(offset(*a, *b, turned(map, *direction))));
        }
        D::InPlane { dimension, normal } => (dimension, *normal),
        D::Length { .. }
        | D::Extension { .. }
        | D::Radius { .. }
        | D::Diameter { .. }
        | D::ArcLength { .. }
        | D::SplineLength { .. }
        | D::MajorRadius { .. }
        | D::MinorRadius { .. }
        | D::Angle { .. }
        | D::TangentMagnitude { .. }
        | D::SegmentLength { .. }
        | D::SegmentAngle { .. } => return Ok(None),
    };
    let (_, n) = turned_plane(map, SpatialPlane::Axis(normal));
    let to = along_axis(n);
    // A distance along one of the plane's axes: the offset along its
    // turned direction, on the side its second point is.
    let level = match dimension {
        DimensionKind::HorizontalDistance { a, b, .. } => Some((a, b, [1.0, 0.0])),
        DimensionKind::VerticalDistance { a, b, .. } => Some((a, b, [0.0, 1.0])),
        _ => None,
    };
    if let Some((a, b, uv)) = level {
        let before = normal.place(uv, 0.0);
        let d = turned(map, before);
        if distance(d, before) <= SQUARE {
            return Ok(None);
        }
        let (Ref::Point(a), Ref::Point(b)) = (*a, *b) else {
            return Err(Unturnable);
        };
        let (Some(pa), Some(pb)) = (def.position(a), def.position(b)) else {
            return Err(Unturnable);
        };
        // The stored direction (mitcad#5804), else the side `b` is on now.
        let turned_round = dimension
            .stored_direction()
            .unwrap_or_else(|| dot(sub(pb, pa), before) < 0.0);
        return Ok(Some(if turned_round {
            offset(b, a, d)
        } else {
            offset(a, b, d)
        }));
    }
    if let Some(to) = to {
        let capped = matches!(
            dimension,
            DimensionKind::TangentDistance { cap: Some(_), .. }
        );
        if !fits_axis(def, &dimension.refs(), to) || (capped && to.sense == SpatialSense::Negative)
        {
            return Err(Unturnable);
        }
        return Ok(Some(D::InPlane {
            dimension: dimension.clone(),
            normal: to.axis,
        }));
    }
    // Off the frame's planes: the sizes that are the same in space.
    Ok(Some(match dimension {
        DimensionKind::Length { line } => D::Length { line: *line },
        DimensionKind::Radius { curve } => D::Radius { curve: *curve },
        DimensionKind::Diameter { curve } => D::Diameter { curve: *curve },
        DimensionKind::ArcLength { arc } => D::ArcLength { curve: *arc },
        _ => return Err(Unturnable),
    }))
}

/// Turns a curve's own directions: an arc's or circle's normal, a fit-point
/// spline's end tangents. A plane-bound normal turned off the frame's axes
/// is free then; its direction is returned, for the relation that holds it.
fn turn_curve(kind: &mut SpatialCurveKind, map: &SpatialMap) -> Option<[f64; 3]> {
    match kind {
        SpatialCurveKind::Arc { normal, plane, .. }
        | SpatialCurveKind::Circle { normal, plane, .. } => {
            let to = turned(map, plane.map_or(*normal, SpatialDirection::unit));
            *normal = to;
            if plane.is_none() {
                return None;
            }
            *plane = along_axis(to);
            plane.is_none().then_some(to)
        }
        SpatialCurveKind::FittedSpline { tangents, .. } => {
            *tangents = tangents.map(|t| t.map(|v| map.turn(v)));
            None
        }
        _ => None,
    }
}

/// Whether a relation ties an entity to its place or to geometry outside
/// the sketch: a copy of the entity does not have it.
fn ties_to_place(kind: &SpatialConstraintKind) -> bool {
    use SpatialConstraintKind as K;
    matches!(
        kind,
        K::Fix { .. }
            | K::InPlaneFixed { .. }
            | K::Attach { .. }
            | K::OnFace { .. }
            | K::OnPlane { .. }
            | K::OnSketchPlane { .. }
            | K::Symmetric { .. }
    )
}

impl SpatialEdit<'_> {
    /// The points and curves of `entities`: points, lines, arcs, circles
    /// and splines, a curve's points with it. `whole`: also the lines, arcs
    /// and splines all of whose points go.
    fn taken(&self, entities: &[Ref], whole: bool) -> Result<Taken, String> {
        let mut taken = Taken {
            points: BTreeSet::new(),
            curves: BTreeSet::new(),
        };
        for r in entities {
            match r {
                Ref::Point(p) => {
                    self.position(*p)?;
                    taken.points.insert(*p);
                }
                Ref::Curve(c) => {
                    let curve = self.require_curve(*c)?;
                    if !copyable(curve) {
                        return Err(said(
                            "Move/Copy in a 3D sketch takes points, lines, arcs, circles and \
                             splines",
                            format!("{r} is not a line, an arc, a circle or a spline"),
                        ));
                    }
                    taken.points.extend(curve.points());
                    taken.curves.insert(*c);
                }
                Ref::Mid(_) | Ref::Tip(_) => {
                    return Err(said(
                        "Move/Copy takes points and curves, not a midpoint",
                        format!("{r} is a midpoint"),
                    ));
                }
            }
        }
        if taken.points.is_empty() {
            return Err("pick points or curves of the sketch to move".to_owned());
        }
        if whole {
            let more: Vec<EntityUid> = self
                .def
                .curves
                .iter()
                .filter(|c| copyable(c) && !matches!(c.kind, SpatialCurveKind::Circle { .. }))
                .filter(|c| c.points().iter().all(|p| taken.points.contains(p)))
                .map(|c| c.id)
                .collect();
            taken.curves.extend(more);
        }
        Ok(taken)
    }

    /// Where a map takes points.
    fn images(
        &self,
        points: &BTreeSet<EntityUid>,
        map: &SpatialMap,
    ) -> Result<Vec<(EntityUid, [f64; 3])>, String> {
        points
            .iter()
            .map(|p| {
                let to = map.apply(self.position(*p)?);
                if to.iter().all(|v| v.is_finite()) {
                    Ok((*p, to))
                } else {
                    Err("the move is not finite".to_owned())
                }
            })
            .collect()
    }

    /// A line of the sketch as the axis of a turn of `entities`, read where
    /// it is before the turn: not one of the entities.
    pub fn turn_axis(&self, line: EntityUid, entities: &[Ref]) -> Result<SpatialLine, String> {
        if entities.contains(&Ref::Curve(line)) {
            return Err(said(
                "the axis is one of the lines to turn: pick another line or edge",
                format!("c{} is one of the entities", line.0),
            ));
        }
        let Some([start, end]) = self.require_curve(line)?.as_line() else {
            return Err(said(
                "a curve of the sketch is an axis only when it is a straight line",
                format!("c{} is not a line", line.0),
            ));
        };
        let origin = self.position(start)?;
        let direction = unit(sub(self.position(end)?, origin))
            .ok_or_else(|| "the line picked as the axis has no length".to_owned())?;
        Ok(SpatialLine { origin, direction })
    }

    /// Moves `entities` by a rigid map, their relations kept (the module's
    /// documentation says how): the solve that finishes the edit takes them
    /// as near their images as the relations let them.
    pub fn move_entities(
        &mut self,
        entities: &[Ref],
        map: &SpatialMap,
    ) -> Result<SpatialMoved, String> {
        let taken = self.taken(entities, true)?;
        let points = self.images(&taken.points, map)?;
        if turns(map) {
            self.turn_taken(&taken, map, &points)?;
        }
        // The solve starts from the images; not of a point held where it is,
        // which it would have to bring back.
        let mut fast: BTreeSet<EntityUid> = BTreeSet::new();
        for c in &self.def.constraints {
            match &c.kind {
                SpatialConstraintKind::Fix { point, .. }
                | SpatialConstraintKind::Attach { point, .. }
                | SpatialConstraintKind::InPlaneFixed {
                    entity: Ref::Point(point),
                } => {
                    fast.insert(*point);
                }
                SpatialConstraintKind::InPlaneFixed {
                    entity: Ref::Curve(curve) | Ref::Mid(curve),
                } => {
                    fast.extend(
                        self.def
                            .curve(*curve)
                            .map(SpatialCurve::points)
                            .unwrap_or_default(),
                    );
                }
                _ => {}
            }
        }
        for (p, to) in points.iter().filter(|(p, _)| !fast.contains(p)) {
            self.move_point(*p, *to)?;
        }
        self.drag(&points)?;
        let normals = taken
            .curves
            .iter()
            .filter(|c| self.def.curve(**c).is_some_and(SpatialCurve::is_round))
            .filter_map(|c| self.def.stored_round(*c).map(|(normal, _)| (*c, normal)))
            .collect();
        Ok(SpatialMoved {
            points,
            normals,
            curves: taken.curves,
        })
    }

    /// Turns what is wholly in the moved geometry: its curves' directions,
    /// its relations and its dimensions. Called before its points move.
    fn turn_taken(
        &mut self,
        taken: &Taken,
        map: &SpatialMap,
        images: &[(EntityUid, [f64; 3])],
    ) -> Result<(), String> {
        let on_plane = self.held_on_sketch_plane();
        let tilts =
            along_axis(turned(map, [0.0, 0.0, 1.0])).is_none_or(|d| d.axis != SpatialAxis::Z);
        if tilts
            && images
                .iter()
                .any(|(p, to)| to[2].abs() > SHORT && on_plane.contains(p))
        {
            return Err(
                "On Sketch Plane keeps the geometry in the sketch plane: use Release from Plane \
                 before turning it out of the plane"
                    .to_owned(),
            );
        }
        if taken
            .points
            .iter()
            .any(|p| !self.def.texts_at(*p).is_empty())
        {
            return Err("the frame of a text cannot be turned in a 3D sketch".to_owned());
        }
        let refused = |id: ConstraintUid| {
            said(
                "a relation or dimension of the geometry is measured in a plane of the sketch and \
                 cannot turn out of it: delete it before the turn",
                format!("{id} has no form in the turned plane"),
            )
        };
        let mut relations: Vec<(usize, SpatialConstraintKind)> = Vec::new();
        for (i, c) in self.def.constraints.iter().enumerate() {
            if taken.all(&c.kind.points(), &c.kind.curves())
                && let Some(kind) =
                    turned_relation(&self.def, &c.kind, map).map_err(|_| refused(c.id))?
            {
                relations.push((i, kind));
            }
        }
        let mut dimensions: Vec<(usize, SpatialDimensionKind)> = Vec::new();
        for (i, d) in self.def.dimensions.iter().enumerate() {
            if taken.all(&d.kind.points(), &d.kind.curves())
                && let Some(kind) =
                    turned_dimension(&self.def, &d.kind, map).map_err(|_| refused(d.id))?
            {
                dimensions.push((i, kind));
            }
        }
        for (i, kind) in relations {
            self.def.constraints[i].kind = kind;
        }
        for (i, kind) in dimensions {
            self.def.dimensions[i].kind = kind;
        }
        let mut freed: Vec<(EntityUid, [f64; 3])> = Vec::new();
        for c in &mut self.def.curves {
            if taken.curves.contains(&c.id)
                && let Some(direction) = turn_curve(&mut c.kind, map)
            {
                freed.push((c.id, direction));
            }
        }
        for (curve, direction) in freed {
            self.add_constraint(SpatialConstraintKind::NormalAlong { curve, direction })?;
        }
        // A plane that turned ties its points' elevations no more: On
        // Sketch Plane lists again every point it held.
        if !on_plane.is_empty() {
            self.keep_held(&on_plane)?;
        }
        Ok(())
    }

    /// Copies `entities` to where a rigid map takes them, with the
    /// relations among them (the module's documentation says which), and
    /// leaves them where they are. Returns the copy of each, in order.
    pub fn copy_moved(&mut self, entities: &[Ref], map: &SpatialMap) -> Result<Vec<Ref>, String> {
        let taken = self.taken(entities, false)?;
        let images = self.images(&taken.points, map)?;
        let on_plane = self.held_on_sketch_plane();
        let mut copies: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        for (p, to) in &images {
            let copy = self.add_point(*to)?;
            copies.insert(*p, copy);
            names.insert(Ref::Point(*p).to_string(), Ref::Point(copy).to_string());
        }
        // The relations as they are before the copies bring theirs.
        let relations = self.def.constraints.clone();
        let mut made: Vec<SpatialConstraintKind> = Vec::new();
        for c in &relations {
            if ties_to_place(&c.kind) {
                continue;
            }
            // A plane keeps the copied points it lists, two at least.
            let kind = match &c.kind {
                SpatialConstraintKind::PlaneBound { points, normal } => {
                    SpatialConstraintKind::PlaneBound {
                        points: copied(points, &taken.points),
                        normal: *normal,
                    }
                }
                SpatialConstraintKind::FrameBound { points, frame } => {
                    SpatialConstraintKind::FrameBound {
                        points: copied(points, &taken.points),
                        frame: *frame,
                    }
                }
                kind => kind.clone(),
            };
            let bound = matches!(
                kind,
                SpatialConstraintKind::PlaneBound { .. } | SpatialConstraintKind::FrameBound { .. }
            );
            if (bound && kind.points().len() < 2) || !taken.all(&kind.points(), &kind.curves()) {
                continue;
            }
            if !turns(map) {
                made.push(kind);
                continue;
            }
            // One with no form in the turned plane is left out.
            match turned_relation(&self.def, &kind, map) {
                Ok(Some(kind)) => made.push(kind),
                Ok(None) => made.push(kind),
                Err(Unturnable) => {}
            }
        }
        for id in &taken.curves {
            let curve = self.require_curve(*id)?.clone();
            let mut kind: SpatialCurveKind = renamed(&curve.kind, &names)?;
            let direction = if turns(map) {
                turn_curve(&mut kind, map)
            } else {
                None
            };
            let copy = self.add_curve(kind, curve.construction)?;
            copies.insert(*id, copy);
            names.insert(Ref::Curve(*id).to_string(), Ref::Curve(copy).to_string());
            if let Some(direction) = direction {
                self.add_constraint(SpatialConstraintKind::NormalAlong {
                    curve: copy,
                    direction,
                })?;
            }
        }
        for kind in &made {
            self.add_constraint(renamed(kind, &names)?)?;
        }
        // A copy that stays in the sketch plane is kept there as its
        // originals are.
        let flat =
            along_axis(turned(map, [0.0, 0.0, 1.0])).is_some_and(|d| d.axis == SpatialAxis::Z);
        let kept: Vec<EntityUid> = images
            .iter()
            .filter(|(p, to)| flat && to[2].abs() <= SQUARE && on_plane.contains(p))
            .filter_map(|(p, _)| copies.get(p).copied())
            .collect();
        if !kept.is_empty() {
            self.keep_on_sketch_plane(&kept)?;
        }
        Ok(entities
            .iter()
            .filter_map(|r| copies.get(&r.uid()).map(|copy| r.with_uid(*copy)))
            .collect())
    }
}

/// The points of `listed` that are copied.
fn copied(listed: &[EntityUid], points: &BTreeSet<EntityUid>) -> Vec<EntityUid> {
    listed
        .iter()
        .copied()
        .filter(|p| points.contains(p))
        .collect()
}

impl SpatialMoved {
    /// What held the geometry, `def` the sketch after the move's solve:
    /// None when everything reached its image.
    pub fn held(&self, def: &SpatialSketchDef) -> Option<SpatialHeld> {
        let mut short = 0.0_f64;
        let mut points = Vec::new();
        let mut lifted = false; // held in its elevation
        for (p, to) in &self.points {
            let Some(at) = def.position(*p) else {
                continue;
            };
            let gap = distance(at, *to);
            if gap > SHORT {
                short = short.max(gap);
                lifted |= (at[2] - to[2]).abs() > SHORT;
                points.push(*p);
            }
        }
        let unturned: Vec<EntityUid> = self
            .normals
            .iter()
            .filter(|(c, normal)| {
                def.stored_round(*c)
                    .is_some_and(|(now, _)| distance(now, *normal) > UNTURNED)
            })
            .map(|(c, _)| *c)
            .collect();
        if points.is_empty() && unturned.is_empty() {
            return None;
        }
        // What is on the points that stopped short, else what is on any
        // that moved (a fixed end stops the other one of a line of a given
        // length).
        let all: Vec<EntityUid> = self.points.iter().map(|(p, _)| *p).collect();
        let (by, relations) = self
            .holders(def, &points, &unturned, lifted)
            .or_else(|| self.holders(def, &all, &unturned, lifted))
            .unwrap_or((SpatialHeldBy::Relation, Vec::new()));
        Some(SpatialHeld {
            short,
            by,
            relations,
            points,
            unturned,
        })
    }

    /// The relations and dimensions on `points` and `curves` that tie them
    /// to what does not move, of the first kind there is.
    fn holders(
        &self,
        def: &SpatialSketchDef,
        points: &[EntityUid],
        curves: &[EntityUid],
        lifted: bool,
    ) -> Option<(SpatialHeldBy, Vec<ConstraintUid>)> {
        use SpatialConstraintKind as K;
        let on_curve = |c: &EntityUid| {
            curves.contains(c)
                || def
                    .curve(*c)
                    .is_some_and(|k| k.points().iter().any(|p| points.contains(p)))
        };
        let touches = |named: &[EntityUid], along: &[EntityUid]| {
            named.iter().any(|p| points.contains(p)) || along.iter().any(on_curve)
        };
        let stays = |named: &[EntityUid], along: &[EntityUid]| {
            named
                .iter()
                .any(|p| !self.points.iter().any(|(q, _)| q == p))
                || along.iter().any(|c| !self.curves.contains(c))
        };
        let mut found: BTreeMap<SpatialHeldBy, Vec<ConstraintUid>> = BTreeMap::new();
        for c in &def.constraints {
            let (named, along) = (c.kind.points(), c.kind.curves());
            let by = match &c.kind {
                // It lists one point of each group of one elevation.
                K::OnSketchPlane { points: listed } => {
                    let groups = def.elevation_groups();
                    let held: BTreeSet<_> = listed.iter().filter_map(|p| groups.get(p)).collect();
                    let holds = points
                        .iter()
                        .any(|p| groups.get(p).is_some_and(|g| held.contains(g)));
                    if !(lifted && holds) {
                        continue;
                    }
                    SpatialHeldBy::SketchPlane
                }
                _ if !touches(&named, &along) => continue,
                K::Fix { .. } | K::InPlaneFixed { .. } => SpatialHeldBy::Fixed,
                K::Attach { .. } | K::OnFace { .. } => SpatialHeldBy::Linked,
                _ if along
                    .iter()
                    .any(|c| def.curve(*c).is_some_and(SpatialCurve::is_reference)) =>
                {
                    SpatialHeldBy::Linked
                }
                K::OnPlane { .. } | K::Symmetric { .. } => SpatialHeldBy::Relation,
                _ if stays(&named, &along) => SpatialHeldBy::Relation,
                _ => continue,
            };
            found.entry(by).or_default().push(c.id);
        }
        for d in &def.dimensions {
            let (named, along) = (d.kind.points(), d.kind.curves());
            if touches(&named, &along) && stays(&named, &along) && !d.is_driven() {
                found.entry(SpatialHeldBy::Relation).or_default().push(d.id);
            }
        }
        found.into_iter().next()
    }
}

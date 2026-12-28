// SPDX-License-Identifier: MIT
//! Offset in a 3D sketch (mitcad#6979): a copy of a chain that lies in one
//! plane, moved aside in that plane. The planar sketch's Offset does it: the
//! chain is put into a planar sketch in the plane, offset there with the same
//! corners, and the results come back as plain curves, not linked to their
//! source (a 3D sketch has no offset record). A chain that lies in no one
//! plane is refused.
//!
//! The plane is one of the sketch's frame planes (or parallel to one) where
//! the chain lies in such a plane, XY before YZ before ZX, else the plane
//! through its points. Its normal points to the side of the frame's Z, then
//! X, then Y; a distance above zero goes to the right of the chain's
//! direction seen against the normal, out of a circle or an ellipse, or to
//! the side of a place given.

use std::collections::{BTreeMap, BTreeSet};

use mitcad_vec3::{add_scaled, cross, distance, dot, unit};

use super::cut::{REACH, ShownSketch, plane_normal};
use super::{SpatialEdit, curve_name, finite};
use crate::def::{SketchDef, SketchPlane};
use crate::edit::SketchEdit;
use crate::ids::EntityUid;
use crate::space_curve::SpaceCurve;
use crate::spatial::{
    SpatialAxis, SpatialConstraintKind, SpatialCurveKind, SpatialDirection, SpatialFrame,
    SpatialSense,
};
use crate::values::ValueInput;
use crate::{ConstraintUid, Entity, EntityKind, said};

type V3 = [f64; 3];

/// An offset of a chain in one plane.
#[derive(Debug, Clone, PartialEq)]
pub struct SpatialOffsetRequest {
    /// The chain's curves, joined end to end; or one closed curve.
    pub curves: Vec<EntityUid>,
    /// Read once: above zero to the right of the chain, or out of a circle
    /// or an ellipse.
    pub distance: ValueInput,
    /// Round outer corners in place of sharp ones.
    pub round: bool,
    /// A place on the side the copy goes to, in local coordinates: a
    /// distance above zero goes there, whichever way the chain runs.
    pub toward: Option<V3>,
}

/// What an offset made.
#[derive(Debug, Clone, PartialEq)]
pub struct SpatialOffsetMade {
    pub curves: Vec<EntityUid>,
    /// The unit normal of the chain's plane, in local coordinates.
    pub normal: V3,
}

/// The plane an offset is made in.
struct Plane {
    frame: SpatialFrame,
    /// The frame axis its normal is, if it is one.
    axis: Option<SpatialAxis>,
    elevation: f64,
}

impl Plane {
    fn on_axis(axis: SpatialAxis, elevation: f64) -> Self {
        let mut x = [0.0; 3];
        x[axis.plane_axes()[0]] = 1.0;
        let mut normal = [0.0; 3];
        normal[axis.index()] = 1.0;
        Self {
            frame: SpatialFrame { x, normal },
            axis: Some(axis),
            elevation,
        }
    }

    /// The plane all of `points` lie in.
    fn of(points: &[V3]) -> Option<Self> {
        let from = *points.first()?;
        for axis in [SpatialAxis::Z, SpatialAxis::X, SpatialAxis::Y] {
            let k = axis.index();
            if points.iter().all(|p| (p[k] - from[k]).abs() <= REACH) {
                return Some(Self::on_axis(axis, from[k]));
            }
        }
        let normal = plane_normal(points)?;
        if points
            .iter()
            .any(|p| (dot(*p, normal) - dot(from, normal)).abs() > REACH)
        {
            return None;
        }
        let mut aside = [0.0; 3];
        let least = (0..3).min_by(|a, b| normal[*a].abs().total_cmp(&normal[*b].abs()))?;
        aside[least] = 1.0;
        let x = unit(cross(aside, normal))?;
        Some(Self {
            frame: SpatialFrame::new(x, normal).ok()?,
            axis: None,
            elevation: dot(from, normal),
        })
    }

    fn place(&self, uv: [f64; 2]) -> V3 {
        self.frame.place(uv, self.elevation)
    }
}

/// The chain as planar entities, with ids of their own for its points.
struct Flat<'a> {
    plane: &'a Plane,
    def: SketchDef,
    next: u32,
    /// The curves' ends placed: one point for all at one place.
    ends: Vec<(V3, EntityUid)>,
}

impl Flat<'_> {
    fn point(&mut self, at: V3) -> EntityUid {
        let id = EntityUid(self.next);
        self.next += 1;
        self.def
            .entities
            .push(Entity::point(id, self.plane.frame.planar(at)));
        id
    }

    fn end(&mut self, at: V3) -> EntityUid {
        if let Some((_, id)) = self
            .ends
            .iter()
            .find(|(place, _)| distance(*place, at) <= REACH)
        {
            return *id;
        }
        let id = self.point(at);
        self.ends.push((at, id));
        id
    }

    fn kind(&mut self, curve: &SpaceCurve, fit: Option<&[V3]>) -> Option<EntityKind> {
        let (lo, hi) = curve.domain();
        Some(match curve {
            SpaceCurve::Line { a, b } => EntityKind::Line {
                start: self.end(*a),
                end: self.end(*b),
                centerline: false,
            },
            SpaceCurve::Round {
                center,
                x,
                axis,
                major,
                minor,
                rise,
                closed,
                ..
            } => {
                if *rise != 0.0 {
                    return None;
                }
                let round = (major - minor).abs() <= 1e-12 * major;
                let middle = self.point(*center);
                if *closed && round {
                    return Some(EntityKind::Circle {
                        center: middle,
                        radius: *major,
                        start: 0.0,
                    });
                }
                if *closed {
                    return Some(EntityKind::Ellipse {
                        center: middle,
                        major: self.point(add_scaled(*center, *x, *major)),
                        minor_radius: *minor,
                    });
                }
                // Planar arcs run counter-clockwise.
                let (mut start, mut end) = (self.end(curve.point(lo)), self.end(curve.point(hi)));
                if dot(*axis, self.plane.frame.normal) < 0.0 {
                    (start, end) = (end, start);
                }
                if round {
                    EntityKind::Arc {
                        center: middle,
                        start,
                        end,
                    }
                } else {
                    EntityKind::EllipticalArc {
                        center: middle,
                        major: self.point(add_scaled(*center, *x, *major)),
                        minor_radius: *minor,
                        start,
                        end,
                    }
                }
            }
            SpaceCurve::Spline(spline) => {
                // A closed one through its fit points stays smooth where it
                // closes; the planar sketch's is the same curve.
                if let Some(points) = fit {
                    return Some(EntityKind::FittedSpline {
                        points: points.iter().map(|p| self.point(*p)).collect(),
                        closed: true,
                        tangents: Vec::new(),
                    });
                }
                let poles = spline.poles();
                let last = poles.len() - 1;
                let control = poles
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        if i == 0 || i == last {
                            self.end(*p)
                        } else {
                            self.point(*p)
                        }
                    })
                    .collect();
                EntityKind::Spline {
                    degree: spline.degree() as u32,
                    control,
                    weights: spline.weights().to_vec(),
                    knots: spline.knots().to_vec(),
                }
            }
        })
    }
}

impl SpatialEdit<'_> {
    /// Offsets a chain that lies in one plane (Offset): new curves in that
    /// plane, as the planar sketch's Offset makes them; a construction
    /// curve's is a construction curve. The new points stay on the sketch
    /// plane, and on the planes the whole chain is held on.
    pub fn offset(
        &mut self,
        shown: &ShownSketch,
        request: &SpatialOffsetRequest,
    ) -> Result<SpatialOffsetMade, String> {
        let mut sources: Vec<EntityUid> = Vec::new();
        for id in &request.curves {
            if !sources.contains(id) {
                sources.push(*id);
            }
        }
        if sources.is_empty() {
            return Err("pick the curves to offset".to_owned());
        }
        let mut chain: Vec<(EntityUid, &SpaceCurve)> = Vec::new();
        for id in &sources {
            self.require_curve(*id)?;
            chain.push((*id, shown.require(*id)?));
        }
        // Along each curve, and a spline's poles: it lies in a plane when
        // they do.
        let places: Vec<V3> = chain
            .iter()
            .flat_map(|(_, curve)| match curve {
                SpaceCurve::Spline(s) => s.poles(),
                other => other.params().into_iter().map(|t| other.point(t)).collect(),
            })
            .collect();
        let straight = plane_normal(&places).is_none();
        let plane = Plane::of(&places).ok_or_else(|| {
            let names: Vec<String> = sources.iter().map(|c| curve_name(*c)).collect();
            if straight {
                said(
                    "one straight line lies in many planes, and this one is parallel to none of \
                     the sketch's XY, YZ and ZX planes: pick it with a curve that joins it",
                    format!("{} gives no one plane", names.join(", ")),
                )
            } else {
                said(
                    "the curves do not lie in one plane, so there is no plane to offset them in: \
                     use Offset Curve for a curve on a face",
                    format!("{} do not lie in one plane", names.join(", ")),
                )
            }
        })?;
        let mut flat = Flat {
            plane: &plane,
            def: SketchDef::new(SketchPlane::Xy),
            next: self.def.next_entity().0,
            ends: Vec::new(),
        };
        for (id, curve) in &chain {
            let (construction, fit) = match self.def.curve(*id) {
                Some(c) => {
                    let fit: Option<Vec<V3>> = match &c.kind {
                        SpatialCurveKind::FittedSpline {
                            points,
                            closed: true,
                            ..
                        } => points.iter().map(|p| self.def.position(*p)).collect(),
                        _ => None,
                    };
                    (c.construction, fit)
                }
                None => (false, None),
            };
            let kind = flat.kind(curve, fit.as_deref()).ok_or_else(|| {
                said(
                    "a helix lies in no plane, so there is no plane to offset it in: use Offset \
                     Curve for a curve on a face",
                    format!("{} is a helix", curve_name(*id)),
                )
            })?;
            let mut entity = Entity::new(*id, kind);
            entity.construction = construction;
            flat.def.entities.push(entity);
        }
        let before: BTreeSet<EntityUid> = flat.def.entities.iter().map(|e| e.id).collect();
        // The planar Offset, with parameters of its own that go again.
        let mut params = self.params.clone();
        let mut planar = SketchEdit::new(flat.def, &mut params, self.owner, &self.owner_name);
        let offset_by = match request.toward {
            Some(at) if !finite(at) => return Err("a coordinate is not finite".to_owned()),
            Some(at) if !planar.offset_side_is_right(&sources, plane.frame.planar(at))? => {
                match &request.distance {
                    ValueInput::Number(mm) => ValueInput::Number(-mm),
                    ValueInput::Name(text) => ValueInput::Name(format!("-({text})")),
                }
            }
            _ => request.distance.clone(),
        };
        let (record, made) =
            planar.offset_cornered_as(&sources, &offset_by, request.round, true, false)?;
        planar.unlink_new_offsets(&[record])?;
        let (result, report) = planar.finish()?;
        self.report.notes.extend(report.warnings);

        let held = self.held_on_sketch_plane();
        let planes = self.planes_of_all(&sources, &held);
        let mut points: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
        // Curves that meet share the point there, as the chain's do.
        let mut ends: Vec<(V3, EntityUid)> = Vec::new();
        let mut curves = Vec::new();
        for id in made {
            let Some(entity) = result.entity(id) else {
                continue;
            };
            if before.contains(&id) || entity.is_point() {
                continue;
            }
            let own_ends = entity.kind.ends();
            for p in entity.kind.points() {
                if points.contains_key(&p) {
                    continue;
                }
                let Some(EntityKind::Point { at }) = result.entity(p).map(|e| &e.kind) else {
                    return Err("the offset has a curve without a point".to_owned());
                };
                let at = plane.place(*at);
                let is_end = own_ends.is_some_and(|(s, e)| s == p || e == p);
                let there = ends
                    .iter()
                    .find(|(place, _)| is_end && distance(*place, at) <= REACH)
                    .map(|(_, there)| *there);
                let made = match there {
                    Some(there) => there,
                    None => self.add_point(at)?,
                };
                if is_end {
                    ends.push((at, made));
                }
                points.insert(p, made);
            }
            let kind = back(&entity.kind, &plane, &points)
                .ok_or("the offset made a curve a 3D sketch does not have")?;
            curves.push(self.add_curve(kind, entity.construction)?);
        }
        if curves.is_empty() {
            return Err(
                "nothing is left of the curves at this distance: use a smaller one".to_owned(),
            );
        }
        self.join_planes(shown, &planes, &curves);
        Ok(SpatialOffsetMade {
            curves,
            normal: plane.frame.normal,
        })
    }

    /// The On Plane relations that list every point of all the curves, and
    /// whether On Sketch Plane holds them all.
    fn planes_of_all(
        &self,
        curves: &[EntityUid],
        held: &[EntityUid],
    ) -> (Vec<ConstraintUid>, bool) {
        let own: BTreeSet<EntityUid> = curves
            .iter()
            .filter_map(|c| self.def.curve(*c))
            .flat_map(|c| c.points())
            .collect();
        if own.is_empty() {
            return (Vec::new(), false); // reference curves have none
        }
        let relations = self
            .def
            .constraints
            .iter()
            .filter(|c| {
                matches!(&c.kind, SpatialConstraintKind::OnPlane { points, .. }
                    if own.iter().all(|p| points.contains(p)))
            })
            .map(|c| c.id)
            .collect();
        (relations, own.iter().all(|p| held.contains(p)))
    }
}

/// A planar curve of the offset as a curve of the 3D sketch in `plane`.
fn back(
    kind: &EntityKind,
    plane: &Plane,
    points: &BTreeMap<EntityUid, EntityUid>,
) -> Option<SpatialCurveKind> {
    let p = |id: &EntityUid| points.get(id).copied();
    let all = |ids: &[EntityUid]| ids.iter().map(p).collect::<Option<Vec<_>>>();
    let normal = plane.frame.normal;
    let bound = plane.axis.map(|axis| SpatialDirection {
        axis,
        sense: SpatialSense::Positive,
    });
    // An ellipse is always bound: to the frame plane, or the rotated one.
    let (axis, frame) = match plane.axis {
        Some(axis) => (axis, None),
        None => (SpatialAxis::Z, Some(plane.frame)),
    };
    Some(match kind {
        EntityKind::Line { start, end, .. } => SpatialCurveKind::Line {
            start: p(start)?,
            end: p(end)?,
        },
        EntityKind::Arc { center, start, end } => SpatialCurveKind::Arc {
            center: p(center)?,
            start: p(start)?,
            end: p(end)?,
            normal,
            plane: bound,
        },
        EntityKind::Circle { center, radius, .. } => SpatialCurveKind::Circle {
            center: p(center)?,
            radius: *radius,
            normal,
            plane: bound,
        },
        EntityKind::Ellipse {
            center,
            major,
            minor_radius,
        } => SpatialCurveKind::Ellipse {
            center: p(center)?,
            major: p(major)?,
            minor_radius: *minor_radius,
            normal: axis,
            frame,
        },
        EntityKind::EllipticalArc {
            center,
            major,
            minor_radius,
            start,
            end,
        } => SpatialCurveKind::EllipticalArc {
            center: p(center)?,
            major: p(major)?,
            minor_radius: *minor_radius,
            start: p(start)?,
            end: p(end)?,
            normal: axis,
            frame,
        },
        EntityKind::Spline {
            degree,
            control,
            weights,
            knots,
        } => SpatialCurveKind::Spline {
            degree: *degree,
            control: all(control)?,
            weights: weights.clone(),
            knots: knots.clone(),
        },
        EntityKind::FittedSpline {
            points: fit,
            closed: true,
            ..
        } => SpatialCurveKind::FittedSpline {
            points: all(fit)?,
            closed: true,
            ends: Default::default(),
            tangents: [None; 2],
        },
        EntityKind::Point { .. }
        | EntityKind::Conic { .. }
        | EntityKind::FittedSpline { closed: false, .. } => return None,
    })
}

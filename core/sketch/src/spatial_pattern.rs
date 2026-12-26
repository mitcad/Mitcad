// SPDX-License-Identifier: MIT
//! Mirror, Rectangular Pattern and Circular Pattern of a 3D sketch
//! (mitcad#4707): editable copies of points, lines, arcs, circles and
//! splines bound to their originals by the transforms of the body commands
//! (a reflection across a plane; moves along up to three directions; turns
//! about an axis and a second one).
//!
//! A pattern is a record of the definition ([`SpatialSketchDef::patterns`],
//! `k<n>`: relations, dimensions and patterns share the numbers) with its
//! originals, its transform and the copy of every original point and curve
//! per instance. The copies are points and curves of the sketch like any
//! other: other relations, dimensions and features use them. Their places
//! are not stored relations: every solve binds each copy to its original
//! with the instance's rigid map ([`SpatialPattern::bindings`]: the solver's
//! `Image`, `ImageNormal` and `ImageTangent` relations), so the copies follow
//! every edit of the originals and of the pattern's values (parameters:
//! distances and angles), and they add no degrees of freedom:
//!
//! - a copy point is the image of its original (three rows), an arc
//!   copy's end only across its radius (two rows: the arc keeps the
//!   rest), the end of two arc copies only square to both radii (one row,
//!   mitcad#5038: each arc keeps its distance);
//! - a circle copy's radius equals its original's and its normal is the
//!   image of the original's normal;
//! - an open fit-point spline's copy has free ends whose tangents are the
//!   images of the original's end tangents, so a tangency or a dragged
//!   tangent of the original carries over;
//! - a reflection turns an arc's sense: its copy runs from the image of
//!   the original's end to the image of its start, about the image of its
//!   normal.
//!
//! Each solve starts the copies at the images of their originals' stored
//! places ([`SpatialPattern::starts`]), so a copy stays on the branch of
//! its original (an arc's side, a normal's sense). The plane, directions
//! and axes are the sketch's own frame planes and axes, or references of
//! its component as the body commands take them (an origin or construction
//! plane or axis, a planar face, an edge, a face of revolution, another
//! sketch's line), which the model finds before each solve in the sketch's
//! local coordinates ([`crate::spatial::SpatialInputs::patterns`]).

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use mitcad_solver::{ImageAlong, SpatialMap};
use mitcad_vec3::{cross, norm, sub};

use crate::ids::EntityUid;
use crate::parameters::ParamId;
use crate::spatial::{
    SpatialAxis, SpatialCurve, SpatialCurveKind, SpatialSketchDef, SpatialSplineEnd,
};
use crate::{ConstraintUid, Ref, said};

/// At most this many instances, the originals included.
pub const MAX_INSTANCES: u64 = 1000;

/// A plane, a direction or an axis a 3D sketch's Mirror or pattern takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialPatternRef {
    /// The sketch's own frame (`{"frame": "x"}`): its axis through its
    /// origin (a direction, an axis), or for a mirror the plane through
    /// its origin square to that axis (`z` the sketch plane, `x` its YZ
    /// plane, `y` its ZX plane).
    Frame(SpatialAxis),
    /// A reference of the sketch's component as the body commands take it
    /// (`{"reference": "yz"}`, `reference/core.md` "References to geometry"):
    /// an origin or construction plane or axis, a planar face, a straight
    /// or circular edge, a face of revolution, another sketch's line. The
    /// model reads and finds it.
    Reference(Value),
}

impl SpatialPatternRef {
    /// The frame's own plane or axis in local coordinates (for a plane its
    /// origin and normal); None for a reference the model finds.
    pub fn frame_line(&self) -> Option<SpatialLine> {
        match self {
            Self::Frame(axis) => {
                let mut direction = [0.0; 3];
                direction[axis.index()] = 1.0;
                Some(SpatialLine {
                    origin: [0.0; 3],
                    direction,
                })
            }
            Self::Reference(_) => None,
        }
    }
}

/// A plane (its origin and unit normal) or a line (its origin and unit
/// direction) in a 3D sketch's local coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialLine {
    pub origin: [f64; 3],
    pub direction: [f64; 3],
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// One direction of a rectangular pattern.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpatialPatternDirection<P> {
    pub along: SpatialPatternRef,
    /// Instances along it, the originals' included.
    pub count: u32,
    /// From one instance to the next, or with `extent` from the first to
    /// the last; negative: against the direction.
    pub distance: P,
    #[serde(default, skip_serializing_if = "is_false")]
    pub extent: bool,
    /// The originals are the middle instance of an odd count, the others
    /// on both sides.
    #[serde(default, skip_serializing_if = "is_false")]
    pub symmetric: bool,
}

/// One axis of a circular pattern.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpatialPatternAxis<P> {
    pub axis: SpatialPatternRef,
    /// Instances about it, the originals' included.
    pub count: u32,
    /// The total angle (radians): a full turn spreads the instances
    /// evenly, a smaller one puts the last at the angle; positive
    /// counter-clockwise looking against the axis.
    pub angle: P,
    #[serde(default, skip_serializing_if = "is_false")]
    pub symmetric: bool,
}

/// What a pattern does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SpatialPatternKind<P> {
    /// One copy reflected across `plane`.
    Mirror { plane: SpatialPatternRef },
    /// Copies along one to three directions: rows, columns and layers.
    Rectangular {
        directions: Vec<SpatialPatternDirection<P>>,
    },
    /// Copies turned about an axis, and again about a second one.
    Circular { axes: Vec<SpatialPatternAxis<P>> },
}

impl<P> SpatialPatternKind<P> {
    /// Its plane, directions or axes, in order.
    pub fn refs(&self) -> Vec<&SpatialPatternRef> {
        match self {
            Self::Mirror { plane } => vec![plane],
            Self::Rectangular { directions } => directions.iter().map(|d| &d.along).collect(),
            Self::Circular { axes } => axes.iter().map(|a| &a.axis).collect(),
        }
    }

    /// The same with each value `f`'s.
    pub fn map_values<Q>(self, mut f: impl FnMut(P) -> Q) -> SpatialPatternKind<Q> {
        match self {
            Self::Mirror { plane } => SpatialPatternKind::Mirror { plane },
            Self::Rectangular { directions } => SpatialPatternKind::Rectangular {
                directions: directions
                    .into_iter()
                    .map(|d| SpatialPatternDirection {
                        along: d.along,
                        count: d.count,
                        distance: f(d.distance),
                        extent: d.extent,
                        symmetric: d.symmetric,
                    })
                    .collect(),
            },
            Self::Circular { axes } => SpatialPatternKind::Circular {
                axes: axes
                    .into_iter()
                    .map(|a| SpatialPatternAxis {
                        axis: a.axis,
                        count: a.count,
                        angle: f(a.angle),
                        symmetric: a.symmetric,
                    })
                    .collect(),
            },
        }
    }
}

/// One instance: its place in the pattern (`[i, j, k]` along the
/// directions or about the axes; `[1, 0, 0]` a mirror's copy) and the copy
/// of every original point and curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpatialPatternCopy {
    pub index: [u32; 3],
    pub entities: BTreeMap<Ref, Ref>,
    /// The originals whose copy in this instance was deleted
    /// (mitcad#5038): the pattern does not make it again, also when it is
    /// edited, as long as the instance stays. An instance whose copies
    /// were all deleted is kept with these alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deleted: Vec<Ref>,
}

/// A Mirror or pattern of a 3D sketch, `k<n>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialPattern<P = ParamId> {
    pub id: ConstraintUid,
    #[serde(flatten)]
    pub kind: SpatialPatternKind<P>,
    /// The points and curves picked (a curve's points go with it).
    pub originals: Vec<Ref>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<SpatialPatternCopy>,
}

/// How a copy is bound to its original in a solve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PatternBinding {
    /// Point `copy` the image of `original` (along the directions `along`
    /// gives: all three, or for an arc copy's end only what the arcs
    /// ending there leave free).
    Point {
        original: EntityUid,
        copy: EntityUid,
        map: SpatialMap,
        along: ImageAlong,
    },
    /// Circle `copy`'s radius equal to `original`'s.
    Radius {
        original: EntityUid,
        copy: EntityUid,
    },
    /// Circle `copy`'s normal the image of `original`'s.
    Normal {
        original: EntityUid,
        copy: EntityUid,
        map: SpatialMap,
    },
    /// Fit-point spline `copy`'s end tangent the image of `original`'s.
    Tangent {
        original: EntityUid,
        copy: EntityUid,
        end: usize,
        map: SpatialMap,
    },
}

/// Where each copy starts a solve: points' places and arcs' and circles'
/// normals, by id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PatternStarts {
    pub points: BTreeMap<EntityUid, [f64; 3]>,
    pub normals: BTreeMap<EntityUid, [f64; 3]>,
}

/// The step of a direction's or an axis's value: a distance or angle from
/// one instance to the next.
fn step(count: u32, value: f64, whole: bool, full_turn: bool) -> f64 {
    if count <= 1 {
        0.0
    } else if full_turn {
        value / f64::from(count)
    } else if whole {
        value / f64::from(count - 1)
    } else {
        value
    }
}

/// The originals' index along a direction or about an axis.
fn middle(count: u32, symmetric: bool) -> u32 {
    if symmetric {
        count.saturating_sub(1) / 2
    } else {
        0
    }
}

/// Whether an angle is a full turn (either way).
fn full_turn(angle: f64) -> bool {
    (angle.abs() - TAU).abs() <= 1e-9
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = norm(v);
    (n > 1e-12 && n.is_finite()).then(|| [v[0] / n, v[1] / n, v[2] / n])
}

/// Two unit directions at right angles to each other and to `r`.
fn across(r: [f64; 3]) -> [[f64; 3]; 2] {
    let r = unit(r).unwrap_or([1.0, 0.0, 0.0]);
    let k = (0..3)
        .min_by(|&a, &b| r[a].abs().total_cmp(&r[b].abs()))
        .unwrap_or(0);
    let mut e = [0.0; 3];
    e[k] = 1.0;
    let w1 = unit(cross(r, e)).unwrap_or([0.0, 1.0, 0.0]);
    [w1, cross(r, w1)]
}

/// How far from parallel two radii must be (the sine of their angle) to
/// hold a point that ends both arcs in two directions.
const RADII_APART: f64 = 1e-6;

/// What an image binds of a copy point that ends arc copies (mitcad#5038),
/// `radii` from their centres to it: each arc keeps the point's distance
/// from its centre, so the image binds only what the radii leave free:
/// across the radius (two rows) where they lie along one line, square to
/// two that do not (one row; two across rows would make one of the arcs'
/// rows redundant), and nothing where three radii span space.
fn arc_end_rows(radii: &[[f64; 3]]) -> Option<ImageAlong> {
    let units: Vec<[f64; 3]> = radii.iter().filter_map(|r| unit(*r)).collect();
    let Some(first) = units.first().copied() else {
        return Some(ImageAlong::Across(across(
            radii.first().copied().unwrap_or([1.0, 0.0, 0.0]),
        )));
    };
    let square = units.iter().find_map(|r| {
        let c = cross(first, *r);
        if norm(c) > RADII_APART { unit(c) } else { None }
    });
    let Some(square) = square else {
        return Some(ImageAlong::Across(across(first)));
    };
    let spans_space = units
        .iter()
        .any(|r| (r[0] * square[0] + r[1] * square[1] + r[2] * square[2]).abs() > RADII_APART);
    (!spans_space).then_some(ImageAlong::Square(square))
}

impl<P> SpatialPattern<P> {
    /// `mirror`, `rectangular_pattern` or `circular_pattern`.
    pub fn type_name(&self) -> &'static str {
        match self.kind {
            SpatialPatternKind::Mirror { .. } => "mirror",
            SpatialPatternKind::Rectangular { .. } => "rectangular_pattern",
            SpatialPatternKind::Circular { .. } => "circular_pattern",
        }
    }

    /// Its plane, directions or axes, in order.
    pub fn refs(&self) -> Vec<&SpatialPatternRef> {
        self.kind.refs()
    }

    /// Whether its reference is a plane (a mirror's) rather than lines.
    pub fn takes_plane(&self) -> bool {
        matches!(self.kind, SpatialPatternKind::Mirror { .. })
    }

    /// The counts and symmetry of each direction or axis (one for a
    /// mirror's single copy).
    fn counts(&self) -> Vec<(u32, bool)> {
        match &self.kind {
            SpatialPatternKind::Mirror { .. } => vec![(2, false)],
            SpatialPatternKind::Rectangular { directions } => {
                directions.iter().map(|d| (d.count, d.symmetric)).collect()
            }
            SpatialPatternKind::Circular { axes } => {
                axes.iter().map(|a| (a.count, a.symmetric)).collect()
            }
        }
    }

    /// The originals' instance.
    pub fn original_index(&self) -> [u32; 3] {
        let mut index = [0; 3];
        for (i, (count, symmetric)) in self.counts().into_iter().enumerate().take(3) {
            index[i] = middle(count, symmetric);
        }
        index
    }

    /// Every instance but the originals', in order.
    pub fn instances(&self) -> Vec<[u32; 3]> {
        let mut counts = [1u32; 3];
        for (i, (count, _)) in self.counts().into_iter().enumerate().take(3) {
            counts[i] = count.max(1);
        }
        let total: u64 = counts.iter().map(|&c| u64::from(c)).product();
        if total > MAX_INSTANCES {
            return Vec::new();
        }
        let original = self.original_index();
        let mut all = Vec::new();
        for k in 0..counts[2] {
            for j in 0..counts[1] {
                for i in 0..counts[0] {
                    let index = [i, j, k];
                    if index != original {
                        all.push(index);
                    }
                }
            }
        }
        all
    }

    /// Every copy's points and curves.
    pub fn copy_ids(&self) -> BTreeSet<EntityUid> {
        self.copies
            .iter()
            .flat_map(|c| c.entities.values().map(|r| r.uid()))
            .collect()
    }

    /// The slots of its values: `patterns3d[k5].distance1` … or
    /// `patterns3d[k5].angle1` ….
    pub fn slots(&self) -> Vec<String> {
        match &self.kind {
            SpatialPatternKind::Mirror { .. } => Vec::new(),
            SpatialPatternKind::Rectangular { directions } => (1..=directions.len())
                .map(|n| format!("patterns3d[{}].distance{n}", self.id))
                .collect(),
            SpatialPatternKind::Circular { axes } => (1..=axes.len())
                .map(|n| format!("patterns3d[{}].angle{n}", self.id))
                .collect(),
        }
    }

    /// Its values, in the order of [`Self::slots`].
    pub fn values(&self) -> Vec<&P> {
        match &self.kind {
            SpatialPatternKind::Mirror { .. } => Vec::new(),
            SpatialPatternKind::Rectangular { directions } => {
                directions.iter().map(|d| &d.distance).collect()
            }
            SpatialPatternKind::Circular { axes } => axes.iter().map(|a| &a.angle).collect(),
        }
    }

    pub fn map_value<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SpatialPattern<Q>, E> {
        let slots = self.slots();
        let kind = match &self.kind {
            SpatialPatternKind::Mirror { plane } => SpatialPatternKind::Mirror {
                plane: plane.clone(),
            },
            SpatialPatternKind::Rectangular { directions } => SpatialPatternKind::Rectangular {
                directions: directions
                    .iter()
                    .zip(&slots)
                    .map(|(d, slot)| {
                        Ok(SpatialPatternDirection {
                            along: d.along.clone(),
                            count: d.count,
                            distance: f(slot, &d.distance)?,
                            extent: d.extent,
                            symmetric: d.symmetric,
                        })
                    })
                    .collect::<Result<_, E>>()?,
            },
            SpatialPatternKind::Circular { axes } => SpatialPatternKind::Circular {
                axes: axes
                    .iter()
                    .zip(&slots)
                    .map(|(a, slot)| {
                        Ok(SpatialPatternAxis {
                            axis: a.axis.clone(),
                            count: a.count,
                            angle: f(slot, &a.angle)?,
                            symmetric: a.symmetric,
                        })
                    })
                    .collect::<Result<_, E>>()?,
            },
        };
        Ok(SpatialPattern {
            id: self.id,
            kind,
            originals: self.originals.clone(),
            copies: self.copies.clone(),
        })
    }

    /// The patterned points and curves: the original points and the
    /// original curves' points (each once, in order), and the original
    /// curves.
    pub fn patterned<Q>(&self, def: &SpatialSketchDef<Q>) -> (Vec<EntityUid>, Vec<EntityUid>) {
        let mut points = Vec::new();
        let mut curves = Vec::new();
        for r in &self.originals {
            match r {
                Ref::Point(p) => {
                    if !points.contains(p) {
                        points.push(*p);
                    }
                }
                Ref::Curve(c) | Ref::Mid(c) => {
                    curves.push(*c);
                    if let Some(curve) = def.curve(*c) {
                        for p in curve.points() {
                            if !points.contains(&p) {
                                points.push(p);
                            }
                        }
                    }
                }
                // A 3D sketch names no handle's tip (mitcad#6707).
                Ref::Tip(_) => {}
            }
        }
        (points, curves)
    }

    /// The rigid map of every instance but the originals', `lines` the
    /// plane, directions or axes in local coordinates (in the order of
    /// [`Self::refs`]) and `value` the values of the distances and
    /// angles.
    pub fn maps(
        &self,
        lines: &[SpatialLine],
        value: &mut dyn FnMut(&P) -> Result<f64, String>,
    ) -> Result<Vec<([u32; 3], SpatialMap)>, String> {
        let line = |i: usize| {
            lines.get(i).copied().ok_or_else(|| {
                said(
                    "a plane, direction or axis of the pattern was not found",
                    format!("{}: reference {} was not found", self.id, i + 1),
                )
            })
        };
        let no_direction = || {
            said(
                "a direction or axis of the pattern has no length",
                format!("{}: a direction or axis has no length", self.id),
            )
        };
        match &self.kind {
            SpatialPatternKind::Mirror { .. } => {
                let plane = line(0)?;
                let map = SpatialMap::mirror(plane.origin, plane.direction).ok_or_else(|| {
                    said(
                        "the mirror plane has no normal",
                        format!("{}: the mirror plane has no normal", self.id),
                    )
                })?;
                Ok(vec![([1, 0, 0], map)])
            }
            SpatialPatternKind::Rectangular { directions } => {
                let mut steps = Vec::new();
                for (i, d) in directions.iter().enumerate() {
                    let along = unit(line(i)?.direction).ok_or_else(no_direction)?;
                    let v = value(&d.distance)?;
                    let s = step(d.count, v, d.extent, false);
                    let mid = middle(d.count, d.symmetric);
                    steps.push((along, s, mid));
                }
                Ok(self
                    .instances()
                    .into_iter()
                    .map(|index| {
                        let mut t = [0.0; 3];
                        for (k, (along, s, mid)) in steps.iter().enumerate() {
                            let n = (f64::from(index[k]) - f64::from(*mid)) * s;
                            for (tc, ac) in t.iter_mut().zip(along) {
                                *tc += n * ac;
                            }
                        }
                        (index, SpatialMap::translation(t))
                    })
                    .collect())
            }
            SpatialPatternKind::Circular { axes } => {
                let mut turns = Vec::new();
                for (i, a) in axes.iter().enumerate() {
                    let axis = line(i)?;
                    unit(axis.direction).ok_or_else(no_direction)?;
                    let v = value(&a.angle)?;
                    let s = step(a.count, v, true, full_turn(v));
                    turns.push((axis, s, middle(a.count, a.symmetric)));
                }
                let mut all = Vec::new();
                for index in self.instances() {
                    let mut map = SpatialMap::IDENTITY;
                    for (k, (axis, s, mid)) in turns.iter().enumerate() {
                        let angle = (f64::from(index[k]) - f64::from(*mid)) * s;
                        let turn = SpatialMap::rotation(axis.origin, axis.direction, angle)
                            .ok_or_else(no_direction)?;
                        map = turn.after(&map);
                    }
                    all.push((index, map));
                }
                Ok(all)
            }
        }
    }

    /// The copy of original `r` in instance `index`.
    pub fn copy_of(&self, index: [u32; 3], r: Ref) -> Option<Ref> {
        self.copies
            .iter()
            .find(|c| c.index == index)
            .and_then(|c| c.entities.get(&r).copied())
    }

    /// Where each copy starts a solve: at the image of its original's
    /// stored place, an arc's or circle's normal the image of its
    /// original's.
    pub fn starts<Q>(
        &self,
        def: &SpatialSketchDef<Q>,
        maps: &[([u32; 3], SpatialMap)],
        starts: &mut PatternStarts,
    ) {
        let (points, curves) = self.patterned(def);
        for (index, map) in maps {
            for p in &points {
                let (Some(Ref::Point(copy)), Some(at)) =
                    (self.copy_of(*index, Ref::Point(*p)), def.position(*p))
                else {
                    continue;
                };
                let at = starts.points.get(p).copied().unwrap_or(at);
                starts.points.insert(copy, map.apply(at));
            }
            for c in &curves {
                let (Some(Ref::Curve(copy)), Some(curve)) =
                    (self.copy_of(*index, Ref::Curve(*c)), def.curve(*c))
                else {
                    continue;
                };
                if let Some(n) = curve_normal(curve) {
                    let n = starts.normals.get(c).copied().unwrap_or(n);
                    starts.normals.insert(copy, map.turn(n));
                }
            }
        }
    }

    /// How every copy is bound to its original, the copies starting where
    /// `starts` puts them.
    pub fn bindings<Q>(
        &self,
        def: &SpatialSketchDef<Q>,
        maps: &[([u32; 3], SpatialMap)],
        starts: &PatternStarts,
    ) -> Vec<PatternBinding> {
        let (points, curves) = self.patterned(def);
        let at = |id: EntityUid| starts.points.get(&id).copied().or_else(|| def.position(id));
        let mut bound = Vec::new();
        for (index, map) in maps {
            // An arc copy's end: across its radius only; the end of two
            // or more, only what their radii leave free (mitcad#5038).
            let mut arc_ends: BTreeMap<EntityUid, Vec<[f64; 3]>> = BTreeMap::new();
            for c in &curves {
                let Some(Ref::Curve(copy)) = self.copy_of(*index, Ref::Curve(*c)) else {
                    continue;
                };
                if let Some(SpatialCurveKind::Arc { center, end, .. }) =
                    def.curve(copy).map(|k| &k.kind)
                    && let (Some(e), Some(o)) = (at(*end), at(*center))
                {
                    arc_ends.entry(*end).or_default().push(sub(e, o));
                }
            }
            for p in &points {
                let Some(Ref::Point(copy)) = self.copy_of(*index, Ref::Point(*p)) else {
                    continue;
                };
                if def.position(copy).is_none() {
                    continue;
                }
                let along = match arc_ends.get(&copy) {
                    Some(radii) => arc_end_rows(radii),
                    None => Some(ImageAlong::Whole),
                };
                // Three arcs' radii hold it whole.
                let Some(along) = along else {
                    continue;
                };
                bound.push(PatternBinding::Point {
                    original: *p,
                    copy,
                    map: *map,
                    along,
                });
            }
            for c in &curves {
                let (Some(Ref::Curve(copy)), Some(original)) =
                    (self.copy_of(*index, Ref::Curve(*c)), def.curve(*c))
                else {
                    continue;
                };
                let Some(copied) = def.curve(copy) else {
                    continue;
                };
                match (&original.kind, &copied.kind) {
                    (SpatialCurveKind::Circle { .. }, SpatialCurveKind::Circle { .. }) => {
                        bound.push(PatternBinding::Radius { original: *c, copy });
                        bound.push(PatternBinding::Normal {
                            original: *c,
                            copy,
                            map: *map,
                        });
                    }
                    (
                        SpatialCurveKind::FittedSpline { closed: false, .. }
                        | SpatialCurveKind::Spline { .. },
                        SpatialCurveKind::FittedSpline {
                            closed: false,
                            ends,
                            ..
                        },
                    ) => {
                        for (end, kind) in ends.iter().enumerate() {
                            if *kind == SpatialSplineEnd::Free {
                                bound.push(PatternBinding::Tangent {
                                    original: *c,
                                    copy,
                                    end,
                                    map: *map,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        bound
    }
}

/// The stored normal of an arc or circle (its plane's axis for a
/// plane-bound one).
fn curve_normal(curve: &SpatialCurve) -> Option<[f64; 3]> {
    match &curve.kind {
        SpatialCurveKind::Arc { normal, plane, .. }
        | SpatialCurveKind::Circle { normal, plane, .. } => Some(match plane {
            Some(direction) => {
                let mut n = [0.0; 3];
                n[direction.axis.index()] = direction.sense.sign();
                n
            }
            None => *normal,
        }),
        _ => None,
    }
}

/// Whether a curve can be copied by a Mirror or pattern: a line, an arc, a
/// circle or a spline (not an ellipse, an elliptical arc or a reference
/// curve).
pub fn copyable(curve: &SpatialCurve) -> bool {
    matches!(
        curve.kind,
        SpatialCurveKind::Line { .. }
            | SpatialCurveKind::Arc { .. }
            | SpatialCurveKind::Circle { .. }
            | SpatialCurveKind::Spline { .. }
            | SpatialCurveKind::FittedSpline { .. }
    )
}

/// The copy of `original` under `map` with the points `points` gives
/// (original point to copy point) and the id `id`: a reflected arc runs
/// from the image of its end to the image of its start; arcs' and
/// circles' normals are free (the image of a frame axis is no frame axis
/// in general); an open fit-point spline's ends are free, held by the
/// images of the original's end tangents.
pub fn copied_curve(
    original: &SpatialCurve,
    id: EntityUid,
    map: &SpatialMap,
    points: &BTreeMap<EntityUid, EntityUid>,
) -> Option<SpatialCurve> {
    let p = |id: &EntityUid| points.get(id).copied();
    let normal = curve_normal(original).map(|n| map.turn(n));
    let kind = match &original.kind {
        SpatialCurveKind::Line { start, end } => SpatialCurveKind::Line {
            start: p(start)?,
            end: p(end)?,
        },
        SpatialCurveKind::Arc {
            center, start, end, ..
        } => {
            let (start, end) = if map.reflects() {
                (p(end)?, p(start)?)
            } else {
                (p(start)?, p(end)?)
            };
            SpatialCurveKind::Arc {
                center: p(center)?,
                start,
                end,
                normal: normal?,
                plane: None,
            }
        }
        SpatialCurveKind::Circle { center, radius, .. } => SpatialCurveKind::Circle {
            center: p(center)?,
            radius: *radius,
            normal: normal?,
            plane: None,
        },
        SpatialCurveKind::Spline {
            degree,
            control,
            weights,
            knots,
        } => SpatialCurveKind::Spline {
            degree: *degree,
            control: control.iter().map(p).collect::<Option<_>>()?,
            weights: weights.clone(),
            knots: knots.clone(),
        },
        SpatialCurveKind::FittedSpline {
            points: fit,
            closed,
            ends,
            tangents,
        } => SpatialCurveKind::FittedSpline {
            points: fit.iter().map(p).collect::<Option<_>>()?,
            closed: *closed,
            ends: if *closed {
                *ends
            } else {
                [SpatialSplineEnd::Free; 2]
            },
            tangents: tangents.map(|t| t.map(|v| map.turn(v))),
        },
        _ => return None,
    };
    Some(SpatialCurve::new(id, kind, original.construction))
}

/// Checks a pattern's values: finite; a distance or angle of nothing only
/// with one instance; an angle at most a full turn.
pub fn check_pattern_values(pattern: &SpatialPattern<f64>) -> Result<(), String> {
    let id = pattern.id;
    match &pattern.kind {
        SpatialPatternKind::Mirror { .. } => Ok(()),
        SpatialPatternKind::Rectangular { directions } => {
            for d in directions {
                if !d.distance.is_finite() {
                    return Err(said(
                        "a pattern's distance is not finite",
                        format!("{id}: a distance is not finite"),
                    ));
                }
                if d.count > 1 && d.distance.abs() <= mitcad_solver::SPATIAL_MIN_SEGMENT {
                    return Err(said(
                        "a pattern's distance of nothing puts the copies on their originals",
                        format!("{id}: a distance of nothing puts the copies on their originals"),
                    ));
                }
            }
            Ok(())
        }
        SpatialPatternKind::Circular { axes } => {
            for a in axes {
                if !a.angle.is_finite() {
                    return Err(said(
                        "a pattern's angle is not finite",
                        format!("{id}: an angle is not finite"),
                    ));
                }
                if a.count > 1 && a.angle.abs() <= 1e-9 {
                    return Err(said(
                        "a pattern's angle of nothing puts the copies on their originals",
                        format!("{id}: an angle of nothing puts the copies on their originals"),
                    ));
                }
                if a.angle.abs() > TAU + 1e-9 {
                    return Err(said(
                        "a pattern's total angle is at most a full turn",
                        format!("{id}: an angle is at most a full turn, got {} rad", a.angle),
                    ));
                }
            }
            Ok(())
        }
    }
}

impl<P> SpatialPattern<P> {
    /// Checks the record against its sketch: counts and directions, the
    /// originals (points, lines, arcs, circles and splines of the sketch,
    /// no copy of the same pattern) and the copies (instances of the
    /// pattern, of patterned entities, each a point or curve of the
    /// sketch of the same kind).
    pub fn check<Q>(&self, def: &SpatialSketchDef<Q>) -> Result<(), String> {
        let id = self.id;
        let counts = self.counts();
        let (most, what) = match &self.kind {
            SpatialPatternKind::Mirror { .. } => (1, "plane"),
            SpatialPatternKind::Rectangular { .. } => (3, "direction"),
            SpatialPatternKind::Circular { .. } => (2, "axis"),
        };
        if counts.is_empty() || counts.len() > most {
            return Err(said(
                format!("a pattern has one to {most} of its {what}s"),
                format!("{id}: one to {most} {what}s, got {}", counts.len()),
            ));
        }
        let mut total: u64 = 1;
        for (count, symmetric) in &counts {
            if *count == 0 {
                return Err(said(
                    "a pattern's quantity is at least 1",
                    format!("{id}: a quantity is at least 1"),
                ));
            }
            if *symmetric && count % 2 == 0 {
                return Err(said(
                    "a symmetric direction needs an odd quantity",
                    format!("{id}: a symmetric direction or axis needs an odd quantity"),
                ));
            }
            total = total.saturating_mul(u64::from(*count));
        }
        if total < 2 {
            return Err(said(
                "the quantities make no copies",
                format!("{id}: the quantities make no copies"),
            ));
        }
        if total > MAX_INSTANCES {
            return Err(said(
                format!("a pattern has at most {MAX_INSTANCES} instances"),
                format!("{id}: {total} instances; at most {MAX_INSTANCES}"),
            ));
        }
        if self.originals.is_empty() {
            return Err(said(
                "a pattern needs points or curves to copy",
                format!("{id}: no originals"),
            ));
        }
        let copies = self.copy_ids();
        for r in &self.originals {
            match r {
                Ref::Point(p) => {
                    if def.point(*p).is_none() {
                        return Err(said(
                            "a pattern names a point that does not exist",
                            format!("{id}: point {r} does not exist"),
                        ));
                    }
                }
                Ref::Curve(c) => match def.curve(*c) {
                    Some(curve) if copyable(curve) => {}
                    Some(_) => {
                        return Err(said(
                            "Mirror and the patterns copy points, lines, arcs, circles and \
                             splines",
                            // What is copied, without the curve's kind as
                            // a value (mitcad#5051).
                            format!(
                                "{id}: {r} is not a line, an arc, a circle or a spline; Mirror \
                                 and the patterns copy points, lines, arcs, circles and splines"
                            ),
                        ));
                    }
                    None => {
                        return Err(said(
                            "a pattern names a curve that does not exist",
                            format!("{id}: curve {r} does not exist"),
                        ));
                    }
                },
                Ref::Mid(_) | Ref::Tip(_) => {
                    return Err(said(
                        "a pattern copies points and curves, not a midpoint",
                        format!("{id}: {r} is a midpoint"),
                    ));
                }
            }
            if copies.contains(&r.uid()) {
                return Err(said(
                    "a pattern cannot copy its own copies",
                    format!("{id}: {r} is a copy of the same pattern"),
                ));
            }
        }
        let instances = self.instances();
        let (points, curves) = self.patterned(def);
        let mut seen = BTreeSet::new();
        for copy in &self.copies {
            if !instances.contains(&copy.index) || !seen.insert(copy.index) {
                return Err(said(
                    "a pattern's copy is no instance of it",
                    format!(
                        "{id}: the copy {:?} is no instance of the pattern",
                        copy.index
                    ),
                ));
            }
            for (from, to) in &copy.entities {
                let fits = match (from, to) {
                    (Ref::Point(a), Ref::Point(b)) => points.contains(a) && def.point(*b).is_some(),
                    (Ref::Curve(a), Ref::Curve(b)) => curves.contains(a) && def.curve(*b).is_some(),
                    _ => false,
                };
                if !fits || from.uid() == to.uid() {
                    return Err(said(
                        "a pattern's copy names what it does not copy",
                        format!("{id}: the copy {from} → {to} does not fit the pattern"),
                    ));
                }
            }
            // The copies deleted (mitcad#5038): of what it copies, not
            // also there.
            for from in &copy.deleted {
                let fits = match from {
                    Ref::Point(a) => points.contains(a),
                    Ref::Curve(a) => curves.contains(a),
                    Ref::Mid(_) | Ref::Tip(_) => false,
                };
                if !fits || copy.entities.contains_key(from) {
                    return Err(said(
                        "a pattern's copy names what it does not copy",
                        format!("{id}: the deleted copy of {from} does not fit the pattern"),
                    ));
                }
            }
        }
        for r in self.refs() {
            if let SpatialPatternRef::Reference(Value::Null) = r {
                return Err(said(
                    "a pattern's plane, direction or axis is missing",
                    format!("{id}: a reference is null"),
                ));
            }
        }
        Ok(())
    }
}

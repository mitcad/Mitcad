// SPDX-License-Identifier: MIT
//! Sketch patterns (circular and rectangular pattern constraints):
//! copies of points and curves bound to their originals.
//!
//! A pattern is a copy group in the sketch definition, one record per
//! pattern with its originals, its values and the copy of every original
//! point and curve per instance. The quantity is part of the record: a new
//! quantity regenerates the instances ([`SketchEdit::sync_patterns`]),
//! keeping the copies of the instances that stay. The places of the copies
//! are not stored constraints: every solve binds each copy point to its
//! original with the pattern's transform ([`SketchPattern::bindings`],
//! solver constraints `Translated`, `Rotated`, `TurnedDirection` and
//! `EqualSize`), so the copies follow every edit of the originals and the
//! angle and spacings (parameters) can change afterwards. A copy point that
//! its curve already keeps at a distance from the centre (an arc's end, the
//! ends of an elliptical arc) is bound by its direction only, so no binding
//! is redundant and the copies add no degrees of freedom. Each copy is
//! bound through its neighbour instance one step toward the originals
//! (mitcad#677), which keeps the solve about linear in the copies.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use super::edit::{PointInput, SketchEdit};
use super::geometry::{P2, add, cross, norm, perp, scale, sub, unit};
use super::{ConstraintUid, Entity, EntityIndex, EntityKind, Ref, point_serde};
use crate::ids::EntityUid;
use crate::parameters::ParamId;
use crate::values::ValueInput;
use mitcad_model_base::internal::values::resolve_value;

/// What a pattern does and its values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PatternKind<P> {
    /// `count` instances (the originals included) turned about `center`
    /// over `angle`: a full turn spreads them evenly, a smaller angle puts
    /// the last one at the angle. Counter-clockwise for a positive angle.
    Circular {
        #[serde(with = "point_serde")]
        center: EntityUid,
        count: u32,
        angle: P,
        /// The originals are the middle instance (an odd count), the others
        /// turned to both sides of them, over `angle` in all (mitcad#2693).
        #[serde(default, skip_serializing_if = "is_false")]
        symmetric: bool,
        /// Rows outward (mitcad#2693): `radial_count` instances along each
        /// turned direction (the turned instance included),
        /// `radial_spacing` apart, along the line from `center` through
        /// the middle of the originals' points. 1 (the default): one row.
        #[serde(default = "one_row", skip_serializing_if = "is_one_row")]
        radial_count: u32,
        /// The radial spacing (positive, outward); absent until a pattern
        /// has more than one radial row.
        #[serde(default = "Option::default", skip_serializing_if = "Option::is_none")]
        radial_spacing: Option<P>,
    },
    /// Rows and columns: `count[0]` along `direction` (a unit vector in
    /// sketch coordinates), `count[1]` along `direction2` or, without it, a
    /// quarter turn from the first, `spacing` apart; a negative spacing goes
    /// against its direction.
    Rectangular {
        direction: [f64; 2],
        /// The second direction (a unit vector, not parallel to the first;
        /// mitcad#1969); absent: a quarter turn from the first.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        direction2: Option<[f64; 2]>,
        count: [u32; 2],
        spacing: [P; 2],
        /// Per direction: the originals are the middle instance (an odd
        /// count), the others lie on both sides of them (a symmetric
        /// pattern).
        #[serde(default, skip_serializing_if = "not_symmetric")]
        symmetric: [bool; 2],
    },
}

/// Directions closer than this (the sine of the angle between them) are
/// parallel.
const PARALLEL: f64 = 1e-6;

/// A pattern's second direction, as a unit vector: refused when it is no
/// direction or parallel to the first.
fn second_direction(first: P2, second: P2) -> Result<P2, String> {
    let second = unit(second);
    if !(second.iter().all(|v| v.is_finite()) && norm(second) > 0.5) {
        return Err("the second direction is not a direction".to_owned());
    }
    if cross(first, second).abs() < PARALLEL {
        return Err("the second direction is parallel to the first".to_owned());
    }
    Ok(second)
}

fn not_symmetric(symmetric: &[bool; 2]) -> bool {
    !symmetric[0] && !symmetric[1]
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn one_row() -> u32 {
    1
}

fn is_one_row(count: &u32) -> bool {
    *count == 1
}

/// The place of the originals among the instances: the first, or the
/// middle one of a symmetric direction.
fn original_index(count: [u32; 2], symmetric: [bool; 2]) -> [u32; 2] {
    [0, 1].map(|k| if symmetric[k] { count[k] / 2 } else { 0 })
}

/// Checks a circular pattern's counts (mitcad#2693): 2 to 1000 instances
/// in all, at least one radial row, an odd angular count when symmetric,
/// and a radial spacing for more than one radial row.
fn check_circular_counts(
    count: u32,
    symmetric: bool,
    radial_count: u32,
    has_spacing: bool,
) -> Result<(), String> {
    let total = count as u64 * radial_count as u64;
    if count == 0 || radial_count == 0 || !(2..=1000).contains(&total) {
        return Err("a pattern has 2 to 1000 instances".to_owned());
    }
    if symmetric && count.is_multiple_of(2) {
        return Err("a symmetric direction has an odd count".to_owned());
    }
    if radial_count > 1 && !has_spacing {
        return Err("more than one radial row needs a radial spacing".to_owned());
    }
    Ok(())
}

/// One instance of a pattern: its place in the pattern (`[k, 0]` for the
/// k-th of a circular pattern, `[i, j]` for row i and column j) and the copy
/// of every original point and curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternCopy {
    pub index: [u32; 2],
    pub entities: BTreeMap<Ref, Ref>,
}

/// A pattern of a sketch, `k<n>` (constraints, dimensions and patterns
/// share the numbers).
#[derive(Debug, Clone, PartialEq)]
pub struct SketchPattern<P> {
    pub id: ConstraintUid,
    pub kind: PatternKind<P>,
    /// The patterned points and curves.
    pub entities: Vec<Ref>,
    pub copies: Vec<PatternCopy>,
    /// The instances left out (mitcad#2007): a copy deleted takes its
    /// instance out of the pattern, which then makes it no more. Sorted,
    /// each one of [`SketchPattern::instances`]; a new count keeps those
    /// that are still instances.
    pub skipped: Vec<[u32; 2]>,
}

#[derive(Serialize)]
struct PatternOut<'a, P> {
    id: ConstraintUid,
    #[serde(flatten)]
    kind: &'a PatternKind<P>,
    #[serde(with = "super::uids_serde")]
    entities: &'a [Ref],
    copies: &'a [PatternCopy],
    #[serde(skip_serializing_if = "none_skipped")]
    skipped: &'a [[u32; 2]],
}

/// No instance left out: `skipped` is not written (older files have none).
fn none_skipped(skipped: &&[[u32; 2]]) -> bool {
    skipped.is_empty()
}

impl<P: Serialize> Serialize for SketchPattern<P> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        PatternOut {
            id: self.id,
            kind: &self.kind,
            entities: &self.entities,
            copies: &self.copies,
            skipped: &self.skipped,
        }
        .serialize(serializer)
    }
}

impl<'de, P: Deserialize<'de>> Deserialize<'de> for SketchPattern<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut map = Map::<String, Value>::deserialize(deserializer)?;
        let id: ConstraintUid = match map.remove("id") {
            Some(Value::String(text)) => text.parse().map_err(D::Error::custom)?,
            _ => return Err(D::Error::missing_field("id")),
        };
        let entities: Vec<String> = match map.remove("entities") {
            Some(v) => serde_json::from_value(v).map_err(D::Error::custom)?,
            None => return Err(D::Error::missing_field("entities")),
        };
        let entities = entities
            .iter()
            .map(|e| e.parse::<Ref>().map_err(D::Error::custom))
            .collect::<Result<_, _>>()?;
        let copies = match map.remove("copies") {
            Some(v) => serde_json::from_value(v).map_err(D::Error::custom)?,
            None => Vec::new(),
        };
        let skipped = match map.remove("skipped") {
            Some(v) => serde_json::from_value(v).map_err(D::Error::custom)?,
            None => Vec::new(),
        };
        let kind = PatternKind::<P>::deserialize(Value::Object(map)).map_err(D::Error::custom)?;
        Ok(Self {
            id,
            kind,
            entities,
            copies,
            skipped,
        })
    }
}

impl<P> SketchPattern<P> {
    pub fn type_name(&self) -> &'static str {
        match self.kind {
            PatternKind::Circular { .. } => "circular_pattern",
            PatternKind::Rectangular { .. } => "rectangular_pattern",
        }
    }

    /// The slots of its values: `patterns[k5].angle` (and
    /// `patterns[k5].radial_spacing` when it has one, mitcad#2693), or
    /// `patterns[k5].spacing1` and `.spacing2`.
    pub fn slots(&self) -> Vec<String> {
        match &self.kind {
            PatternKind::Circular { radial_spacing, .. } => {
                let mut slots = vec![format!("patterns[{}].angle", self.id)];
                if radial_spacing.is_some() {
                    slots.push(format!("patterns[{}].radial_spacing", self.id));
                }
                slots
            }
            PatternKind::Rectangular { .. } => vec![
                format!("patterns[{}].spacing1", self.id),
                format!("patterns[{}].spacing2", self.id),
            ],
        }
    }

    pub fn map_value<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SketchPattern<Q>, E> {
        let slots = self.slots();
        let kind = match &self.kind {
            PatternKind::Circular {
                center,
                count,
                angle,
                symmetric,
                radial_count,
                radial_spacing,
            } => PatternKind::Circular {
                center: *center,
                count: *count,
                angle: f(&slots[0], angle)?,
                symmetric: *symmetric,
                radial_count: *radial_count,
                radial_spacing: match radial_spacing {
                    Some(s) => Some(f(&slots[1], s)?),
                    None => None,
                },
            },
            PatternKind::Rectangular {
                direction,
                direction2,
                count,
                spacing,
                symmetric,
            } => PatternKind::Rectangular {
                direction: *direction,
                direction2: *direction2,
                count: *count,
                spacing: [f(&slots[0], &spacing[0])?, f(&slots[1], &spacing[1])?],
                symmetric: *symmetric,
            },
        };
        Ok(SketchPattern {
            id: self.id,
            kind,
            entities: self.entities.clone(),
            copies: self.copies.clone(),
            skipped: self.skipped.clone(),
        })
    }

    /// The values in slot order.
    pub fn values(&self) -> Vec<&P> {
        match &self.kind {
            PatternKind::Circular {
                angle,
                radial_spacing,
                ..
            } => std::iter::once(angle).chain(radial_spacing).collect(),
            PatternKind::Rectangular { spacing, .. } => spacing.iter().collect(),
        }
    }

    /// The instance indices the pattern makes: its
    /// [`SketchPattern::instances`] without the skipped ones.
    pub fn indices(&self) -> Vec<[u32; 2]> {
        let mut all = self.instances();
        all.retain(|i| !self.skipped.contains(i));
        all
    }

    /// The instance indices the counts ask for, the originals' (`[0, 0]`,
    /// or a symmetric direction's middle) left out. A circular pattern's
    /// `[k, j]` is the k-th turn and the j-th radial row (mitcad#2693).
    pub fn instances(&self) -> Vec<[u32; 2]> {
        let (count, original) = self.grid();
        (0..count[0])
            .flat_map(|i| (0..count[1]).map(move |j| [i, j]))
            .filter(|ij| *ij != original)
            .collect()
    }

    /// The counts per direction (a circular pattern's turns and radial
    /// rows) and the instance index of the originals.
    fn grid(&self) -> ([u32; 2], [u32; 2]) {
        match self.kind {
            PatternKind::Circular {
                count,
                symmetric,
                radial_count,
                ..
            } => {
                let counts = [count, radial_count.max(1)];
                (counts, original_index(counts, [symmetric, false]))
            }
            PatternKind::Rectangular {
                count, symmetric, ..
            } => (count, original_index(count, symmetric)),
        }
    }

    /// Every copy's entity, as a set.
    pub fn copy_ids(&self) -> BTreeSet<EntityUid> {
        self.copies
            .iter()
            .flat_map(|c| c.entities.values().map(|r| r.uid()))
            .collect()
    }

    /// Checks the counts, the direction and that the entities exist.
    pub fn check(&self, index: &EntityIndex<'_>) -> Result<(), String> {
        let what = self.id.to_string();
        match &self.kind {
            PatternKind::Circular {
                center,
                count,
                symmetric,
                radial_count,
                radial_spacing,
                ..
            } => {
                check_circular_counts(*count, *symmetric, *radial_count, radial_spacing.is_some())
                    .map_err(|e| format!("{what}: {e}"))?;
                match index.get(*center) {
                    Some(e) if e.is_point() => {}
                    _ => return Err(format!("{what}: the center p{} is not a point", center.0)),
                }
            }
            PatternKind::Rectangular {
                direction,
                direction2,
                count,
                symmetric,
                ..
            } => {
                let total = count[0] as u64 * count[1] as u64;
                if count.contains(&0) || !(2..=1000).contains(&total) {
                    return Err(format!("{what}: a pattern has 2 to 1000 instances"));
                }
                if let Some(d2) = direction2 {
                    if !d2.iter().all(|v| v.is_finite()) || (norm(*d2) - 1.0).abs() > 1e-9 {
                        return Err(format!(
                            "{what}: the second direction must be a unit vector"
                        ));
                    }
                    if cross(*direction, *d2).abs() < PARALLEL {
                        return Err(format!(
                            "{what}: the second direction is parallel to the first"
                        ));
                    }
                }
                if (0..2).any(|k| symmetric[k] && count[k].is_multiple_of(2)) {
                    return Err(format!("{what}: a symmetric direction has an odd count"));
                }
                if !direction.iter().all(|v| v.is_finite()) || (norm(*direction) - 1.0).abs() > 1e-9
                {
                    return Err(format!("{what}: the direction must be a unit vector"));
                }
            }
        }
        if self.entities.is_empty() {
            return Err(format!("{what}: nothing to pattern"));
        }
        let instances = self.instances();
        for (k, s) in self.skipped.iter().enumerate() {
            if !instances.contains(s) || self.skipped[..k].contains(s) {
                return Err(format!(
                    "{what}: the skipped instance {s:?} is no instance or is listed twice"
                ));
            }
        }
        let mut seen = BTreeSet::new();
        for r in &self.entities {
            match index.get(r.uid()) {
                Some(e) if e.is_point() == r.is_point() => {}
                _ => return Err(format!("{what}: {r} does not exist")),
            }
            if !seen.insert(r.uid()) {
                return Err(format!("{what}: {r} is listed twice"));
            }
        }
        for copy in &self.copies {
            for (original, made) in &copy.entities {
                for r in [original, made] {
                    match index.get(r.uid()) {
                        Some(e) if e.is_point() == r.is_point() => {}
                        _ => return Err(format!("{what}: {r} does not exist")),
                    }
                }
            }
        }
        Ok(())
    }
}

/// What the solver takes besides the stored constraints: how a copy point is
/// bound to its original, or the tangency of two results of an offset at
/// the corner they share (`TangentAt`, [`crate::offset::tangent_corners`]),
/// or where an offset's helper line lies (`Midpoint`, `HorizontalPoints`,
/// [`crate::offset::independent`]).
#[derive(Debug, Clone, PartialEq)]
pub enum BindingKind {
    Translated {
        a: EntityUid,
        b: EntityUid,
        by: P2,
    },
    Rotated {
        center: EntityUid,
        a: EntityUid,
        b: EntityUid,
        angle: f64,
    },
    TurnedDirection {
        a_center: EntityUid,
        a: EntityUid,
        b_center: EntityUid,
        b: EntityUid,
        angle: f64,
    },
    EqualSize(EntityUid, EntityUid),
    /// Curves `a` and `b` touch at their shared point `at`.
    TangentAt {
        a: EntityUid,
        b: EntityUid,
        at: EntityUid,
    },
    /// The point is at the middle of the arc.
    Midpoint {
        point: EntityUid,
        curve: EntityUid,
    },
    /// The points lie on one horizontal line.
    HorizontalPoints {
        a: EntityUid,
        b: EntityUid,
    },
    // Block instances (mitcad#2110, `block.rs`): rigid copies of a block.
    /// The points are `value` apart.
    Distance {
        a: EntityUid,
        b: EntityUid,
        value: f64,
    },
    /// The circle's radius is `value`.
    Radius {
        curve: EntityUid,
        value: f64,
    },
    /// The ellipse's (or elliptical arc's) minor radius is `value`.
    MinorRadius {
        curve: EntityUid,
        value: f64,
    },
    // Radial rows of circular patterns (mitcad#2693).
    /// `b` is `a` turned by `angle` about `center` and moved `distance`
    /// outward along the line from `center` through the middle of
    /// `middle`'s points (solver `MovedOut`).
    MovedOut {
        center: EntityUid,
        a: EntityUid,
        b: EntityUid,
        angle: f64,
        distance: f64,
        middle: Vec<EntityUid>,
    },
    /// `b` lies next to `b0` as `a` next to `a0`, turned by `angle`
    /// (solver `TurnedVector`).
    TurnedVector {
        a0: EntityUid,
        a: EntityUid,
        b0: EntityUid,
        b: EntityUid,
        angle: f64,
    },
}

/// A binding with the pattern (or offset) it comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub owner: ConstraintUid,
    pub kind: BindingKind,
}

/// The transform of one instance: a turn about a point, then a move
/// `out` outward along the line from the point through the middle of the
/// turned originals (a circular pattern's radial row, mitcad#2693; 0 for
/// the first row), or a move.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Placement {
    Turn {
        center: EntityUid,
        angle: f64,
        out: f64,
    },
    Move(P2),
}

impl Placement {
    /// The placement that takes `from`'s instance to this one (both of
    /// one pattern: turns about the same centre). A circular pattern's
    /// neighbours ([`SketchPattern::neighbour`]) differ either in their
    /// turn (both on the first radial row) or in their radial row (on one
    /// turn), so the difference is a turn or a move outward.
    fn after(self, from: Placement) -> Placement {
        match (self, from) {
            (
                Placement::Turn { center, angle, out },
                Placement::Turn {
                    angle: a, out: o, ..
                },
            ) => Placement::Turn {
                center,
                angle: angle - a,
                out: out - o,
            },
            (Placement::Move(by), Placement::Move(b)) => Placement::Move(sub(by, b)),
            _ => self,
        }
    }

    /// The turn of the placement (none for a move).
    fn angle(self) -> f64 {
        match self {
            Placement::Turn { angle, .. } => angle,
            Placement::Move(_) => 0.0,
        }
    }
}

/// A circular pattern's step: a full turn spreads the instances evenly.
pub fn circular_step(count: u32, angle: f64) -> f64 {
    let full = (angle.abs() - TAU).abs() < 1e-9;
    if full {
        angle / count as f64
    } else {
        angle / (count.max(2) - 1) as f64
    }
}

/// The ends of curves that their curve keeps on its circle or ellipse
/// already, with the curve's centre: an arc's end, an elliptical arc's
/// start and end.
pub(crate) fn kept_ends(entities: &[&Entity]) -> BTreeMap<EntityUid, Vec<EntityUid>> {
    let mut kept: BTreeMap<EntityUid, Vec<EntityUid>> = BTreeMap::new();
    for e in entities {
        match e.kind {
            EntityKind::Arc { center, end, .. } => kept.entry(end).or_default().push(center),
            EntityKind::EllipticalArc {
                center, start, end, ..
            } => {
                kept.entry(start).or_default().push(center);
                kept.entry(end).or_default().push(center);
            }
            _ => {}
        }
    }
    kept
}

impl SketchPattern<ParamId> {
    /// The solver bindings of every copy with the pattern's values (angle,
    /// or the two spacings, in slot order).
    ///
    /// Each copy is bound to its neighbour one step toward the originals
    /// ([`SketchPattern::neighbour`]), not to the originals themselves
    /// (mitcad#677): the bindings of a copy and of its neighbour then share
    /// unknowns only along the chain, so the solver's Gram matrix stays
    /// sparse (about linear in the copies), where binding every copy to the
    /// originals made it dense in the originals' unknowns (about cubic).
    /// The chain is a difference of the bindings to the originals, so the
    /// copies' places, the degrees of freedom and the dependent sets stay
    /// the same. A neighbour without the counterpart of an original (or a
    /// missing neighbour instance) binds the copy to the original.
    pub fn bindings(&self, values: &[f64], index: &EntityIndex<'_>) -> Vec<Binding> {
        let mut out = Vec::new();
        let originals: Vec<&Entity> = self
            .entities
            .iter()
            .filter_map(|r| index.get(r.uid()))
            .collect();
        let kept = kept_ends(&originals);
        let instances: BTreeMap<[u32; 2], &PatternCopy> =
            self.copies.iter().map(|c| (c.index, c)).collect();
        let lookup = |copy: &PatternCopy, u: EntityUid| -> Option<EntityUid> {
            copy.entities
                .get(&Ref::Point(u))
                .or_else(|| copy.entities.get(&Ref::Curve(u)))
                .map(|r| r.uid())
        };
        let origin = self.origin_index();
        for copy in &self.copies {
            let placement = self.placement(copy.index, values);
            let map = |u: EntityUid| lookup(copy, u);
            // The instance the copy is bound to: its neighbour, or the
            // originals (`None`).
            let near = Some(self.neighbour(copy.index))
                .filter(|n| *n != origin && *n != copy.index)
                .and_then(|n| instances.get(&n).copied());
            let step = match near {
                Some(n) => placement.after(self.placement(n.index, values)),
                None => placement,
            };
            // An outer radial row of a circular pattern (mitcad#2693).
            if let Placement::Turn { out: away, .. } = step
                && away != 0.0
            {
                self.radial_bindings(copy, near, step, placement, &kept, index, &mut out);
                continue;
            }
            // An original's counterpart in that instance, with the
            // placement from it; the original with the whole placement when
            // the instance has none.
            let source = |u: EntityUid| -> (EntityUid, Placement) {
                match near {
                    None => (u, placement),
                    Some(n) => lookup(n, u).map_or((u, placement), |s| (s, step)),
                }
            };
            for (original, made) in &copy.entities {
                let (a, b) = (original.uid(), made.uid());
                if a == b {
                    continue;
                }
                let bind = |kind| Binding {
                    owner: self.id,
                    kind,
                };
                match original {
                    Ref::Point(_) => match kept.get(&a).map(Vec::as_slice) {
                        None | Some([]) => {
                            let (s, how) = source(a);
                            out.push(bind(match how {
                                Placement::Turn { center, angle, .. } => BindingKind::Rotated {
                                    center,
                                    a: s,
                                    b,
                                    angle,
                                },
                                Placement::Move(by) => BindingKind::Translated { a: s, b, by },
                            }));
                        }
                        Some([center]) => {
                            if let Some(copy_center) = map(*center) {
                                // The point and its centre from the same
                                // instance.
                                let ((s, sc), how) = near
                                    .and_then(|n| Some((lookup(n, a)?, lookup(n, *center)?)))
                                    .map_or(((a, *center), placement), |pair| (pair, step));
                                out.push(bind(BindingKind::TurnedDirection {
                                    a_center: sc,
                                    a: s,
                                    b_center: copy_center,
                                    b,
                                    angle: how.angle(),
                                }));
                            }
                        }
                        // On two curves: their intersection fixes it.
                        Some(_) => {}
                    },
                    Ref::Curve(_) | Ref::Mid(_) => {
                        if let Some(e) = index.get(a)
                            && matches!(
                                e.kind,
                                EntityKind::Circle { .. }
                                    | EntityKind::Ellipse { .. }
                                    | EntityKind::EllipticalArc { .. }
                            )
                        {
                            out.push(bind(BindingKind::EqualSize(source(a).0, b)));
                        }
                    }
                }
            }
        }
        out
    }

    /// The bindings of a copy on an outer radial row of a circular pattern
    /// (mitcad#2693): its first point that no curve keeps at a distance
    /// (the pivot) turned and moved outward along the line from the centre
    /// through the middle of the source's points (`MovedOut`), its other
    /// points next to the pivot as the source's are (`TurnedVector`), the
    /// ends its curves keep by their direction from their centre, and its
    /// circles' and ellipses' size equal to the source's. The source is
    /// the neighbour instance when it has the counterpart of every original
    /// point, else the originals with the whole placement. The rows move
    /// outward along the line through the middle, so the copies keep the
    /// originals' shape and size at every radius.
    #[allow(clippy::too_many_arguments)]
    fn radial_bindings(
        &self,
        copy: &PatternCopy,
        near: Option<&PatternCopy>,
        step: Placement,
        placement: Placement,
        kept: &BTreeMap<EntityUid, Vec<EntityUid>>,
        index: &EntityIndex<'_>,
        out: &mut Vec<Binding>,
    ) {
        let lookup = |c: &PatternCopy, u: EntityUid| -> Option<EntityUid> {
            c.entities
                .get(&Ref::Point(u))
                .or_else(|| c.entities.get(&Ref::Curve(u)))
                .map(|r| r.uid())
        };
        let points = self.original_points(index);
        let near = near.filter(|n| points.iter().all(|u| lookup(n, *u).is_some()));
        let how = if near.is_some() { step } else { placement };
        let Placement::Turn {
            center,
            angle,
            out: distance,
        } = how
        else {
            return;
        };
        let source = |u: EntityUid| near.map_or(Some(u), |n| lookup(n, u));
        let middle: Vec<EntityUid> = points.iter().filter_map(|u| source(*u)).collect();
        let free = |u: &EntityUid| matches!(kept.get(u).map(Vec::as_slice), None | Some([]));
        let Some(pivot) = points
            .iter()
            .copied()
            .find(|u| free(u) && lookup(copy, *u).is_some())
        else {
            return;
        };
        let (Some(pivot_source), Some(pivot_copy)) = (source(pivot), lookup(copy, pivot)) else {
            return;
        };
        let bind = |kind| Binding {
            owner: self.id,
            kind,
        };
        for (original, made) in &copy.entities {
            let (a, b) = (original.uid(), made.uid());
            if a == b {
                continue;
            }
            match original {
                Ref::Point(_) => {
                    let Some(s) = source(a) else {
                        continue;
                    };
                    match kept.get(&a).map(Vec::as_slice) {
                        None | Some([]) if a == pivot => out.push(bind(BindingKind::MovedOut {
                            center,
                            a: s,
                            b,
                            angle,
                            distance,
                            middle: middle.clone(),
                        })),
                        None | Some([]) => out.push(bind(BindingKind::TurnedVector {
                            a0: pivot_source,
                            a: s,
                            b0: pivot_copy,
                            b,
                            angle,
                        })),
                        Some([c]) => {
                            if let (Some(sc), Some(cc)) = (source(*c), lookup(copy, *c)) {
                                out.push(bind(BindingKind::TurnedDirection {
                                    a_center: sc,
                                    a: s,
                                    b_center: cc,
                                    b,
                                    angle,
                                }));
                            }
                        }
                        // On two curves: their intersection fixes it.
                        Some(_) => {}
                    }
                }
                Ref::Curve(_) | Ref::Mid(_) => {
                    if let Some(e) = index.get(a)
                        && matches!(
                            e.kind,
                            EntityKind::Circle { .. }
                                | EntityKind::Ellipse { .. }
                                | EntityKind::EllipticalArc { .. }
                        )
                    {
                        out.push(bind(BindingKind::EqualSize(source(a).unwrap_or(a), b)));
                    }
                }
            }
        }
    }

    /// The originals' points: the patterned points and the points of the
    /// patterned curves, each once, in the pattern's order.
    fn original_points(&self, index: &EntityIndex<'_>) -> Vec<EntityUid> {
        let mut points = Vec::new();
        for r in &self.entities {
            let own = match r {
                Ref::Point(u) => vec![*u],
                Ref::Curve(u) | Ref::Mid(u) => {
                    index.get(*u).map(|e| e.kind.points()).unwrap_or_default()
                }
            };
            for p in own {
                if !points.contains(&p) {
                    points.push(p);
                }
            }
        }
        points
    }

    /// The instance index of the originals.
    fn origin_index(&self) -> [u32; 2] {
        self.grid().1
    }

    /// The instance a copy is bound to (mitcad#677): one step toward the
    /// originals, first along the second direction to the originals' row,
    /// then along it. In the order of [`SketchPattern::indices`] every
    /// instance's bindings follow its neighbour's, so the bindings form
    /// chains (a tree over the instances) whose Gram matrix the solver
    /// factors with little fill, also in the analysis's creation order.
    fn neighbour(&self, index: [u32; 2]) -> [u32; 2] {
        let at = self.origin_index();
        let toward = |i: u32, a: u32| if i > a { i - 1 } else { i + 1 };
        if index[1] != at[1] {
            [index[0], toward(index[1], at[1])]
        } else if index[0] != at[0] {
            [toward(index[0], at[0]), index[1]]
        } else {
            index
        }
    }

    fn placement(&self, index: [u32; 2], values: &[f64]) -> Placement {
        match &self.kind {
            PatternKind::Circular { center, count, .. } => {
                // A symmetric pattern turns from its middle instance to
                // both sides (mitcad#2693); radial rows move outward by
                // the radial spacing (the second value) per row.
                let at = self.origin_index();
                Placement::Turn {
                    center: *center,
                    angle: circular_step(*count, values[0]) * (index[0] as f64 - at[0] as f64),
                    out: values.get(1).copied().unwrap_or(0.0) * index[1] as f64,
                }
            }
            PatternKind::Rectangular {
                direction,
                direction2,
                count,
                symmetric,
                ..
            } => {
                let d1 = *direction;
                let d2 = direction2.unwrap_or_else(|| perp(d1));
                let at = original_index(*count, *symmetric);
                let from = |k: usize| index[k] as f64 - at[k] as f64;
                Placement::Move(add(
                    scale(d1, values[0] * from(0)),
                    scale(d2, values[1] * from(1)),
                ))
            }
        }
    }
}

/// Checks a pattern value: an angle not zero and at most a turn, a
/// spacing not zero (negative: against the direction, mitcad#447).
pub fn check_value(slot: &str, v: f64) -> Result<(), String> {
    if slot.ends_with(".angle") {
        if v.is_finite() && v != 0.0 && v.abs() <= TAU + 1e-9 {
            Ok(())
        } else {
            Err(format!(
                "must be between -360 and 360 degrees and not zero, got {}°",
                v.to_degrees()
            ))
        }
    } else if slot.ends_with(".radial_spacing") {
        // Radial rows go outward (mitcad#2693).
        if v.is_finite() && v > 0.0 {
            Ok(())
        } else {
            Err(format!("must be greater than zero, got {v}"))
        }
    } else if v.is_finite() && v != 0.0 {
        Ok(())
    } else {
        Err(format!("must not be zero, got {v}"))
    }
}

/// A change of a pattern (`sketch.edit_pattern`); what is left out stays.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PatternChange {
    pub count: Option<[u32; 2]>,
    pub angle: Option<ValueInput>,
    pub spacing: Option<[ValueInput; 2]>,
    pub direction: Option<P2>,
    /// The second direction: `Some(None)` takes it away (a quarter turn
    /// from the first again).
    pub direction2: Option<Option<P2>>,
    pub center: Option<PointInput>,
    pub entities: Option<Vec<Ref>>,
    /// Per direction, the originals in the middle (an odd count); a
    /// circular pattern takes the first (mitcad#2693).
    pub symmetric: Option<[bool; 2]>,
    /// A circular pattern's radial rows and their spacing (mitcad#2693).
    pub radial_count: Option<u32>,
    pub radial_spacing: Option<ValueInput>,
}

/// A circular pattern's options besides its centre, count and angle
/// (mitcad#2693): the originals in the middle, and radial rows.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CircularOptions<'a> {
    pub symmetric: bool,
    /// The radial rows (1 or 0: one row) and their spacing.
    pub radial_count: u32,
    pub radial_spacing: Option<&'a ValueInput>,
}

impl SketchEdit<'_> {
    fn pattern_index(&self, id: ConstraintUid) -> Result<usize, String> {
        self.def
            .patterns
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| {
                crate::said(
                    "the pattern does not exist",
                    format!("pattern {id} does not exist"),
                )
            })
    }

    /// The parameter of a pattern value: a number or an expression sets
    /// the pattern's own parameter, a name uses that parameter.
    fn pattern_value(
        &mut self,
        slot: &str,
        value: &ValueInput,
        old: Option<ParamId>,
    ) -> Result<ParamId, String> {
        let label = slot.rsplit('.').next().unwrap_or(slot).replace('_', " ");
        let comment = format!("{} pattern {label}", self.owner_name());
        let owner = self.owner();
        let (param, created) =
            resolve_value(self.params, slot, value, owner, &comment, old.as_ref())
                .map_err(|e| e.to_string())?;
        self.report.parameters.extend(created);
        Ok(param)
    }

    fn check_originals(&self, entities: &[Ref]) -> Result<(), String> {
        if entities.is_empty() {
            return Err("nothing to pattern".to_owned());
        }
        let copies: BTreeSet<EntityUid> = self
            .def
            .patterns
            .iter()
            .flat_map(|p| p.copy_ids())
            .collect();
        for r in entities {
            let e = self
                .def
                .entity(r.uid())
                .ok_or_else(|| format!("{r} does not exist"))?;
            if e.is_point() != r.is_point() {
                return Err(format!("{r} is a {}", e.kind.type_name()));
            }
            if copies.contains(&r.uid()) {
                return Err(format!(
                    "{r} is a copy of a pattern; pattern its original or edit that pattern"
                ));
            }
        }
        Ok(())
    }

    /// Copies entities around a centre (sketch Circular Pattern):
    /// `count` instances (the originals included) over `angle` (a full turn
    /// spreads them evenly). The copies follow the originals, and the
    /// angle is a parameter.
    pub fn circular_pattern(
        &mut self,
        entities: &[Ref],
        center: PointInput,
        count: u32,
        angle: &ValueInput,
    ) -> Result<ConstraintUid, String> {
        self.circular_pattern_with(entities, center, count, angle, CircularOptions::default())
    }

    /// [`SketchEdit::circular_pattern`] with the originals in the middle of
    /// an odd count, turned to both sides, and with radial rows outward
    /// along the line from the centre through the middle of the originals
    /// (mitcad#2693).
    pub fn circular_pattern_with(
        &mut self,
        entities: &[Ref],
        center: PointInput,
        count: u32,
        angle: &ValueInput,
        options: CircularOptions<'_>,
    ) -> Result<ConstraintUid, String> {
        self.check_originals(entities)?;
        let radial_count = options.radial_count.max(1);
        check_circular_counts(
            count,
            options.symmetric,
            radial_count,
            options.radial_spacing.is_some(),
        )?;
        // A centre given by its position stays there.
        let new = matches!(center, PointInput::At(_));
        let center = self.point(center)?;
        if new {
            self.def.entity_mut(center).expect("made").fixed = true;
        }
        if entities.iter().any(|r| r.uid() == center) {
            return Err("the center of a pattern cannot be patterned".to_owned());
        }
        let id = self.constraint_id();
        let angle = self.pattern_value(&format!("patterns[{id}].angle"), angle, None)?;
        let radial_spacing = match options.radial_spacing {
            Some(v) => {
                Some(self.pattern_value(&format!("patterns[{id}].radial_spacing"), v, None)?)
            }
            None => None,
        };
        self.def.patterns.push(SketchPattern {
            id,
            kind: PatternKind::Circular {
                center,
                count,
                angle,
                symmetric: options.symmetric,
                radial_count,
                radial_spacing,
            },
            entities: entities.to_vec(),
            copies: Vec::new(),
            skipped: Vec::new(),
        });
        self.report.constraints.push(id);
        self.sync_patterns()?;
        Ok(id)
    }

    /// Copies entities in rows and columns along `direction` and
    /// `direction2` or, without it, a quarter turn from the first (sketch
    /// Rectangular Pattern), `spacing` apart.
    pub fn rectangular_pattern(
        &mut self,
        entities: &[Ref],
        direction: P2,
        direction2: Option<P2>,
        count: [u32; 2],
        spacing: [&ValueInput; 2],
        symmetric: [bool; 2],
    ) -> Result<ConstraintUid, String> {
        self.check_originals(entities)?;
        let total = count[0] as u64 * count[1] as u64;
        if count.contains(&0) || !(2..=1000).contains(&total) {
            return Err("a pattern has 2 to 1000 instances".to_owned());
        }
        if (0..2).any(|k| symmetric[k] && count[k].is_multiple_of(2)) {
            return Err("a symmetric direction has an odd count".to_owned());
        }
        let direction = unit(direction);
        if !(direction.iter().all(|v| v.is_finite()) && norm(direction) > 0.5) {
            return Err("the pattern needs a direction".to_owned());
        }
        let direction2 = direction2
            .map(|d| second_direction(direction, d))
            .transpose()?;
        let id = self.constraint_id();
        let s1 = self.pattern_value(&format!("patterns[{id}].spacing1"), spacing[0], None)?;
        let s2 = self.pattern_value(&format!("patterns[{id}].spacing2"), spacing[1], None)?;
        self.def.patterns.push(SketchPattern {
            id,
            kind: PatternKind::Rectangular {
                direction,
                direction2,
                count,
                spacing: [s1, s2],
                symmetric,
            },
            entities: entities.to_vec(),
            copies: Vec::new(),
            skipped: Vec::new(),
        });
        self.report.constraints.push(id);
        self.sync_patterns()?;
        Ok(id)
    }

    /// Changes a pattern's quantity, values, direction, centre or entities
    /// and regenerates its instances.
    pub fn edit_pattern(
        &mut self,
        id: ConstraintUid,
        change: &PatternChange,
    ) -> Result<(), String> {
        let i = self.pattern_index(id)?;
        if let Some(entities) = &change.entities {
            // The pattern's own copies are not originals.
            let own = self.def.patterns[i].copy_ids();
            if entities.iter().any(|r| own.contains(&r.uid())) {
                return Err("a copy of the pattern cannot be one of its originals".to_owned());
            }
            let others: Vec<SketchPattern<ParamId>> = self
                .def
                .patterns
                .iter()
                .filter(|p| p.id != id)
                .cloned()
                .collect();
            let saved = std::mem::replace(&mut self.def.patterns, others);
            let checked = self.check_originals(entities);
            self.def.patterns = saved;
            checked?;
            self.def.patterns[i].entities = entities.clone();
        }
        let center = match change.center {
            Some(c) => {
                let p = self.point(c)?;
                if matches!(c, PointInput::At(_)) {
                    self.def.entity_mut(p).expect("made").fixed = true;
                }
                Some(p)
            }
            None => None,
        };
        let pattern = self.def.patterns[i].clone();
        let slots = pattern.slots();
        let kind = match pattern.kind {
            PatternKind::Circular {
                center: old_center,
                count,
                angle,
                symmetric,
                radial_count,
                radial_spacing,
            } => {
                if change.spacing.is_some()
                    || change.direction.is_some()
                    || change.direction2.is_some()
                {
                    return Err(format!(
                        "{id} is a circular pattern: no spacing or direction"
                    ));
                }
                let angle = match &change.angle {
                    Some(v) => self.pattern_value(&slots[0], v, Some(angle))?,
                    None => angle,
                };
                let count = match change.count {
                    Some([n, 1] | [n, 0]) => n,
                    Some(other) => {
                        return Err(format!("a circular pattern has one count, got {other:?}"));
                    }
                    None => count,
                };
                // The originals in the middle and radial rows
                // (mitcad#2693); a spacing kept when the rows go back to
                // one, so that more rows later find it.
                let symmetric = change.symmetric.map_or(symmetric, |s| s[0]);
                let radial_count = change.radial_count.map_or(radial_count, |n| n.max(1));
                let radial_spacing = match &change.radial_spacing {
                    Some(v) => Some(self.pattern_value(
                        &format!("patterns[{id}].radial_spacing"),
                        v,
                        radial_spacing,
                    )?),
                    None => radial_spacing,
                };
                check_circular_counts(count, symmetric, radial_count, radial_spacing.is_some())?;
                PatternKind::Circular {
                    center: center.unwrap_or(old_center),
                    count,
                    angle,
                    symmetric,
                    radial_count,
                    radial_spacing,
                }
            }
            PatternKind::Rectangular {
                direction,
                direction2,
                count,
                spacing,
                symmetric,
            } => {
                if change.angle.is_some() || change.center.is_some() {
                    return Err(crate::said(
                        "a rectangular pattern has no angle or center",
                        format!("{id} is a rectangular pattern: no angle or center"),
                    ));
                }
                if change.radial_count.is_some() || change.radial_spacing.is_some() {
                    return Err(crate::said(
                        "a rectangular pattern has no radial rows",
                        format!("{id} is a rectangular pattern: no radial rows"),
                    ));
                }
                let spacing = match &change.spacing {
                    Some([a, b]) => [
                        self.pattern_value(&slots[0], a, Some(spacing[0]))?,
                        self.pattern_value(&slots[1], b, Some(spacing[1]))?,
                    ],
                    None => spacing,
                };
                let symmetric = change.symmetric.unwrap_or(symmetric);
                let count = change.count.unwrap_or(count);
                let total = count[0] as u64 * count[1] as u64;
                if count.contains(&0) || !(2..=1000).contains(&total) {
                    return Err("a pattern has 2 to 1000 instances".to_owned());
                }
                if (0..2).any(|k| symmetric[k] && count[k].is_multiple_of(2)) {
                    return Err("a symmetric direction has an odd count".to_owned());
                }
                let direction = match change.direction {
                    Some(d) => {
                        let d = unit(d);
                        if !(d.iter().all(|v| v.is_finite()) && norm(d) > 0.5) {
                            return Err("the pattern needs a direction".to_owned());
                        }
                        d
                    }
                    None => direction,
                };
                let direction2 = match change.direction2 {
                    Some(Some(d)) => Some(second_direction(direction, d)?),
                    Some(None) => None,
                    None => match direction2 {
                        Some(d) => Some(second_direction(direction, d)?),
                        None => None,
                    },
                };
                PatternKind::Rectangular {
                    direction,
                    direction2,
                    count,
                    spacing,
                    symmetric,
                }
            }
        };
        self.def.patterns[i].kind = kind;
        self.sync_patterns()
    }

    /// The value of a pattern's slot with the current parameters.
    fn pattern_values(&self, pattern: &SketchPattern<ParamId>) -> Result<Vec<f64>, String> {
        pattern
            .values()
            .into_iter()
            .map(|id| {
                self.params
                    .value(*id)
                    .ok_or_else(|| format!("parameter {} does not exist", self.params.name(*id)))
            })
            .collect()
    }

    /// Brings every pattern's copies in line with its originals and counts:
    /// instances that are no longer asked for go, missing ones are made,
    /// originals that are gone take their copies with them, and a copy
    /// whose original changed kind or points is made again. New copies are
    /// placed where the pattern puts them, so that the solve starts there.
    pub fn sync_patterns(&mut self) -> Result<(), String> {
        // A pattern whose every copy was deleted goes (mitcad#2058).
        self.drop_emptied_patterns();
        let mut doomed: BTreeSet<EntityUid> = BTreeSet::new();
        for i in 0..self.def.patterns.len() {
            let mut pattern = self.def.patterns[i].clone();
            pattern
                .entities
                .retain(|r| self.def.entity(r.uid()).is_some());
            if pattern.entities.is_empty() {
                doomed.extend(pattern.copy_ids());
                self.def.patterns.remove(i);
                return self.finish_sync(doomed, true);
            }
            // Skips of instances a new count no longer asks for go
            // (mitcad#2007).
            let instances = pattern.instances();
            pattern.skipped.retain(|s| instances.contains(s));
            pattern.skipped.sort_unstable();
            pattern.skipped.dedup();
            let wanted: BTreeSet<[u32; 2]> = pattern.indices().into_iter().collect();
            // Instances no longer asked for.
            for copy in &pattern.copies {
                if !wanted.contains(&copy.index) {
                    doomed.extend(copy.entities.values().map(|r| r.uid()));
                }
            }
            pattern.copies.retain(|c| wanted.contains(&c.index));
            // The originals with the points of their curves.
            let mut originals: Vec<Ref> = Vec::new();
            for r in &pattern.entities {
                let e = self.def.entity(r.uid()).expect("kept above");
                for p in e.kind.points() {
                    if !originals.contains(&Ref::Point(p)) {
                        originals.push(Ref::Point(p));
                    }
                }
                if !originals.contains(r) {
                    originals.push(*r);
                }
            }
            let values = self.pattern_values(&pattern)?;
            let mut copies = Vec::new();
            for index in pattern.indices() {
                let mut copy = pattern
                    .copies
                    .iter()
                    .find(|c| c.index == index)
                    .cloned()
                    .unwrap_or(PatternCopy {
                        index,
                        entities: BTreeMap::new(),
                    });
                // Copies of originals that left, or that are gone.
                let stale: Vec<Ref> = copy
                    .entities
                    .iter()
                    .filter(|(o, c)| !originals.contains(o) || self.def.entity(c.uid()).is_none())
                    .map(|(o, _)| *o)
                    .collect();
                for o in stale {
                    if let Some(c) = copy.entities.remove(&o) {
                        doomed.insert(c.uid());
                    }
                }
                self.fill_copy(&pattern, &originals, &mut copy, &values, &mut doomed)?;
                copies.push(copy);
            }
            pattern.copies = copies;
            self.def.patterns[i] = pattern;
        }
        self.finish_sync(doomed, false)
    }

    /// Removes the entities of dropped copies, then syncs again if a
    /// pattern went.
    fn finish_sync(&mut self, doomed: BTreeSet<EntityUid>, again: bool) -> Result<(), String> {
        let live: BTreeSet<EntityUid> = doomed
            .into_iter()
            .filter(|u| self.def.entity(*u).is_some())
            .collect();
        if !live.is_empty() {
            self.drop_entities(&live);
        }
        if again { self.sync_patterns() } else { Ok(()) }
    }

    /// Makes the missing copies of one instance: points first, then curves
    /// on the copied points; a curve whose copy has another kind or other
    /// points is made again.
    fn fill_copy(
        &mut self,
        pattern: &SketchPattern<ParamId>,
        originals: &[Ref],
        copy: &mut PatternCopy,
        values: &[f64],
        doomed: &mut BTreeSet<EntityUid>,
    ) -> Result<(), String> {
        // A radial row's move outward (mitcad#2693): along the line from
        // the centre through the middle of the originals' points, before
        // the turn.
        let outward = match pattern.placement(copy.index, values) {
            Placement::Turn { center, out, .. } if out != 0.0 => {
                let c = self.at(center)?;
                let mut sum = [0.0, 0.0];
                let mut n = 0.0;
                for o in originals.iter().filter(|r| r.is_point()) {
                    sum = add(sum, self.at(o.uid())?);
                    n += 1.0;
                }
                let from = sub(scale(sum, 1.0 / f64::max(n, 1.0)), c);
                if norm(from) <= 1e-9 {
                    return Err(crate::said(
                        "radial rows need the patterned objects away from the center",
                        format!(
                            "{}: the middle of the originals is at the center",
                            pattern.id
                        ),
                    ));
                }
                scale(unit(from), out)
            }
            _ => [0.0, 0.0],
        };
        let place = |edit: &SketchEdit<'_>, p: P2| -> Result<P2, String> {
            Ok(match pattern.placement(copy.index, values) {
                Placement::Turn { center, angle, .. } => {
                    let c = edit.at(center)?;
                    let (s, k) = angle.sin_cos();
                    let r = add(sub(p, c), outward);
                    add(c, [k * r[0] - s * r[1], s * r[0] + k * r[1]])
                }
                Placement::Move(by) => add(p, by),
            })
        };
        // The turn of the copy, for the own tangents of fit point splines
        // (mitcad#2627).
        let turn = match pattern.placement(copy.index, values) {
            Placement::Turn { angle, .. } => {
                let (s, k) = angle.sin_cos();
                [[k, -s], [s, k]]
            }
            Placement::Move(_) => [[1.0, 0.0], [0.0, 1.0]],
        };
        // Curves whose copy no longer matches: made again.
        for o in originals.iter().filter(|r| !r.is_point()) {
            let Some(made) = copy.entities.get(o).copied() else {
                continue;
            };
            let original = self.def.entity(o.uid()).expect("an original").kind.clone();
            let current = self.def.entity(made.uid()).map(|e| e.kind.clone());
            let mut expected = original.clone();
            for p in original.points() {
                if let Some(Ref::Point(c)) = copy.entities.get(&Ref::Point(p)) {
                    expected.replace_point(p, *c);
                }
            }
            crate::spline_tangents::map_tangents(&mut expected, turn);
            let same = current.as_ref().is_some_and(|k| {
                std::mem::discriminant(k) == std::mem::discriminant(&expected)
                    && k.points() == expected.points()
            });
            if !same {
                copy.entities.remove(o);
                doomed.insert(made.uid());
            } else if let EntityKind::FittedSpline { tangents: want, .. } = &expected
                && let Some(EntityKind::FittedSpline { tangents, .. }) =
                    self.def.entity_mut(made.uid()).map(|e| &mut e.kind)
            {
                // A kept copy takes its original's own tangents, turned.
                tangents.clone_from(want);
            }
        }
        // Curves take their ids first, as the drawing tools number them.
        let missing: Vec<Ref> = originals
            .iter()
            .filter(|r| !r.is_point() && !copy.entities.contains_key(r))
            .copied()
            .collect();
        let mut curve_ids = self.ids(missing.len()).into_iter();
        for o in originals.iter().filter(|r| r.is_point()) {
            let at = place(self, self.at(o.uid())?)?;
            if let Some(made) = copy.entities.get(o) {
                // A kept copy starts where the pattern puts it now, so that
                // a new direction or spacing moves the copies and not the
                // originals (mitcad#1969: a free original stays put).
                if let Some(e) = self.def.entity_mut(made.uid())
                    && let EntityKind::Point { at: p } = &mut e.kind
                {
                    *p = at;
                }
                continue;
            }
            let id = self.add_point(at);
            copy.entities.insert(*o, Ref::Point(id));
        }
        for o in &missing {
            let original = self.def.entity(o.uid()).expect("an original").clone();
            let mut kind = original.kind.clone();
            for p in original.kind.points() {
                if let Some(Ref::Point(c)) = copy.entities.get(&Ref::Point(p)) {
                    kind.replace_point(p, *c);
                }
            }
            crate::spline_tangents::map_tangents(&mut kind, turn);
            let id = curve_ids.next().expect("one id per missing curve");
            let mut made = Entity::new(id, kind);
            made.construction = original.construction;
            self.push(made);
            copy.entities.insert(*o, Ref::Curve(id));
        }
        Ok(())
    }
}

// Copies deleted and patterns freed by edits of their curves (mitcad#2007).
impl SketchEdit<'_> {
    /// Takes the instances out of their patterns whose copies `deleting`
    /// holds while their originals stay (`sketch.remove`, before the
    /// entities go): each such instance is listed in its pattern's
    /// `skipped`, so that the pattern does not make it again, and its
    /// record goes, so that the copies not deleted with it stay as plain
    /// sketch geometry where they are. A copy whose original goes too goes
    /// with its original, as before.
    pub(crate) fn skip_deleted_copies(&mut self, deleting: &BTreeSet<EntityUid>) {
        for pattern in &mut self.def.patterns {
            let hit: Vec<[u32; 2]> = pattern
                .copies
                .iter()
                .filter(|c| {
                    c.entities.iter().any(|(original, made)| {
                        deleting.contains(&made.uid()) && !deleting.contains(&original.uid())
                    })
                })
                .map(|c| c.index)
                .collect();
            if hit.is_empty() {
                continue;
            }
            pattern.copies.retain(|c| !hit.contains(&c.index));
            pattern.skipped.extend(hit);
            pattern.skipped.sort_unstable();
            pattern.skipped.dedup();
        }
    }

    /// Removes the patterns that make no copy any more, every instance
    /// skipped while an original stays (mitcad#2058): the last copy
    /// deleted takes its pattern, as Free Pattern (`sketch.remove` of the
    /// pattern) does, in the same edit, so that the edit's parameter
    /// release frees the pattern's spacing or angle parameters. A design
    /// saved with such a record (0.66.0) loses it on the next edit of its
    /// sketch; the record made nothing, so no curve moves. The originals
    /// stay as plain sketch geometry. Says so in a note per pattern.
    fn drop_emptied_patterns(&mut self) {
        let emptied: BTreeSet<ConstraintUid> = self
            .def
            .patterns
            .iter()
            .filter(|p| {
                p.indices().is_empty()
                    && p.entities
                        .iter()
                        .any(|r| self.def.entity(r.uid()).is_some())
            })
            .map(|p| p.id)
            .collect();
        if emptied.is_empty() {
            return;
        }
        self.drop_constraints(&emptied);
        for id in &emptied {
            self.report.notes.push(crate::said(
                "the pattern was removed with its last copy",
                format!("pattern {id} was removed with its last copy"),
            ));
        }
    }

    /// The patterns that `curves` belong to, as originals or copies, in
    /// the definition's order.
    pub(crate) fn patterns_making(&self, curves: &[EntityUid]) -> Vec<ConstraintUid> {
        self.def
            .patterns
            .iter()
            .filter(|p| {
                curves
                    .iter()
                    .any(|c| p.entities.iter().any(|r| r.uid() == *c) || p.copy_ids().contains(c))
            })
            .map(|p| p.id)
            .collect()
    }

    /// Frees the patterns that `curves` belong to into plain sketch
    /// geometry, as `sketch.remove` of the pattern does, and says so in a
    /// note: Trim, Extend, Sketch Fillet and Chamfer change the shape of a
    /// pattern's curve this way, which the pattern would otherwise make
    /// again from its original (a copy) or copy anew (an original). The
    /// record goes; nothing else does: the solve bound the copies to their
    /// originals without stored constraints, so the curves keep their ids,
    /// places, shared points and the user's constraints. The patterns
    /// freed.
    pub(crate) fn free_patterns_of(&mut self, curves: &[EntityUid]) -> Vec<ConstraintUid> {
        let ids = self.patterns_making(curves);
        if ids.is_empty() {
            return ids;
        }
        self.drop_constraints(&ids.iter().copied().collect());
        for id in &ids {
            self.report.notes.push(crate::said(
                "the pattern's copies are now plain sketch geometry",
                format!("pattern {id}'s copies are now plain sketch geometry"),
            ));
        }
        ids
    }
}

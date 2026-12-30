// SPDX-License-Identifier: MIT
//! The ends of a sketch's profile curves that touch a curve without being
//! attached to it (mitcad#7657, GitHub mitcad/Mitcad#2050): the regions take
//! such an end as joined ([`Layout::end_joins`]), so it is no open end, yet
//! nothing keeps it there and a drag pulls it off. Sketch mode's Open Ends
//! draws a circle round each.
//!
//! An end is attached to a curve it meets when
//! - the curve has the same point: its end, a fit point;
//! - an active Coincident, Midpoint or their forms on a control polygon's
//!   segment holds the end on the curve, or on a point or a midpoint that is
//!   the curve's, also through further points held together;
//! - both ends are linked projections of one point of their source (the
//!   sketch's [`OffsetPointAliases`]), which moves them together.
//!
//! Nothing is intersected here: where the ends are and what they meet comes
//! with the regions.

use std::collections::{BTreeMap, BTreeSet};

use crate::geometry::P2;
use crate::ids::EntityUid;
use crate::regions::Layout;
use crate::topo::CurveId;
use crate::{Constraint, ConstraintKind, Entity, EntityIndex, OffsetPointAliases, Ref};

/// An end that touches a curve but is not attached.
#[derive(Debug, Clone, PartialEq)]
pub struct TouchingEnd {
    /// The curve that ends there.
    pub curve: EntityUid,
    /// Its end point.
    pub end: EntityUid,
    /// The first of the curves it touches; `curve` itself when only its
    /// other end is there.
    pub touches: CurveId,
    /// Where (sketch coordinates).
    pub point: P2,
}

/// The points and midpoints that are held together, as groups.
#[derive(Default)]
struct Groups {
    parent: BTreeMap<Ref, Ref>,
}

impl Groups {
    fn root(&self, mut at: Ref) -> Ref {
        while let Some(&next) = self.parent.get(&at) {
            at = next;
        }
        at
    }

    fn join(&mut self, a: Ref, b: Ref) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            // The lower one stays the root.
            self.parent.insert(a.max(b), a.min(b));
        }
    }
}

/// The ends of the profile curves that touch a curve but are not attached
/// to any they meet there, in the order of the layout's joins. `entities`
/// and `constraints` are the sketch's that `layout` was found for,
/// `aliases` its linked projection ends that share a source point.
pub fn touching_ends(
    entities: &[Entity],
    constraints: &[Constraint],
    aliases: &OffsetPointAliases,
    layout: &Layout,
) -> Vec<TouchingEnd> {
    if layout.end_joins().is_empty() {
        return Vec::new();
    }
    let mut groups = Groups::default();
    for (a, b) in aliases {
        groups.join(Ref::Point(*a), Ref::Point(*b));
    }
    // What the constraints hold on a curve.
    let mut held: Vec<(Ref, EntityUid)> = Vec::new();
    for constraint in constraints.iter().filter(|c| c.active) {
        match &constraint.kind {
            ConstraintKind::Coincident { point, entity } => match (*point, *entity) {
                (at, Ref::Curve(curve)) | (Ref::Curve(curve), at) => held.push((at, curve)),
                (a, b) => {
                    // A midpoint lies on its own curve.
                    for at in [a, b] {
                        if let Ref::Mid(curve) = at {
                            held.push((at, curve));
                        }
                    }
                    groups.join(a, b);
                }
            },
            ConstraintKind::Midpoint { point, curve } => held.push((Ref::Point(*point), *curve)),
            ConstraintKind::SegmentCoincident { point, segment } => {
                held.push((*point, segment.curve));
            }
            ConstraintKind::SegmentMidpoint { point, segment } => {
                held.push((Ref::Point(*point), segment.curve));
            }
            _ => {}
        }
    }
    // The curves each group is on.
    let mut on: BTreeMap<Ref, BTreeSet<EntityUid>> = BTreeMap::new();
    for entity in entities {
        for point in entity.kind.points() {
            on.entry(groups.root(Ref::Point(point)))
                .or_default()
                .insert(entity.id);
        }
    }
    for (at, curve) in held {
        on.entry(groups.root(at)).or_default().insert(curve);
    }

    let index = EntityIndex::new(entities);
    let mut found = Vec::new();
    for join in layout.end_joins() {
        for end in &join.ends {
            let Some((start, last)) = index.get(end.curve).and_then(|e| e.kind.ends()) else {
                continue;
            };
            let (point, other) = if end.start {
                (start, last)
            } else {
                (last, start)
            };
            let group = groups.root(Ref::Point(point));
            let attached = on.get(&group).is_some_and(|curves| {
                curves.iter().any(|&c| {
                    c != end.curve && join.curves.binary_search(&CurveId::Curve(c)).is_ok()
                })
            });
            if attached {
                continue;
            }
            // The curve's own other end, when that is there too.
            let closes = join
                .ends
                .iter()
                .any(|e| e.curve == end.curve && e.start != end.start);
            if closes && groups.root(Ref::Point(other)) == group {
                continue;
            }
            let own = CurveId::Curve(end.curve);
            let touches = match join.curves.iter().find(|c| **c != own) {
                Some(other) => other.clone(),
                None if closes => own,
                None => continue,
            };
            found.push(TouchingEnd {
                curve: end.curve,
                end: point,
                touches,
                point: join.point,
            });
        }
    }
    found
}

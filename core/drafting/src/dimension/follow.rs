// SPDX-License-Identifier: MIT
//! Associative dimensions (mitcad#4745): a dimension whose points are tied
//! to entities ([`DimLink`]: a line's end or middle, a circle's center or
//! a point on it, a polyline's vertex or a segment's middle, its arc
//! segment's center or a point on it, a point's own point) follows them
//! when they are edited (moved, stretched, their grips dragged).
//!
//! The link both ways is as an associative hatch's
//! ([`crate::hatch::follow`]): each entity a dimension is tied to names
//! it among its reactors ([`link_sources`]). After an edit, the entities
//! it changed are found by chunk (a chunk of the same token is not looked
//! into), their reactors name the dimensions to follow ([`follow`]); the
//! transforms and the grips know the entities they changed and call
//! [`follow_edited`]. A dimension moved together with what it measures is
//! moved by the transform and not found again.
//!
//! Following, a tied point goes where its place on its entity now is; the
//! dimension's line or arc, and its text where it was moved to, go along
//! by the mean of its tied points' moves (an ordinate's leader only
//! along what it measures), so that a dimension moved with its entities
//! keeps its offset and one stretched keeps its line. A tie whose entity
//! is erased, or no longer has the place, is let go: the point stays.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use super::style::{dimension_of, dimension_of_mut};
use super::{point, refresh};
use crate::entity::{DimKind, DimLink, Entity, EntityKind, LinkAt};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::store::Store;

fn polar(center: P2, radius: f64, angle: f64) -> P2 {
    [
        center[0] + radius * angle.cos(),
        center[1] + radius * angle.sin(),
    ]
}

fn dist(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// Where a place on an entity is; None when the entity has no such place.
pub fn anchor_point(kind: &EntityKind, at: LinkAt) -> Option<P2> {
    match (kind, at) {
        (EntityKind::Line(l), LinkAt::Start) => Some(l.start),
        (EntityKind::Line(l), LinkAt::End) => Some(l.end),
        (EntityKind::Line(l), LinkAt::Middle) => {
            Some([(l.start[0] + l.end[0]) / 2.0, (l.start[1] + l.end[1]) / 2.0])
        }
        (EntityKind::Arc(a), LinkAt::Start) => Some(polar(a.center, a.radius, a.start_angle)),
        (EntityKind::Arc(a), LinkAt::End) => Some(polar(a.center, a.radius, a.end_angle)),
        (EntityKind::Arc(a), LinkAt::Middle) => {
            let sweep = (a.end_angle - a.start_angle).rem_euclid(std::f64::consts::TAU);
            Some(polar(a.center, a.radius, a.start_angle + sweep / 2.0))
        }
        (EntityKind::Arc(a), LinkAt::Center) => Some(a.center),
        (EntityKind::Arc(a), LinkAt::OnCurve(t)) => Some(polar(a.center, a.radius, t)),
        (EntityKind::Circle(c), LinkAt::Center) => Some(c.center),
        (EntityKind::Circle(c), LinkAt::OnCurve(t)) => Some(polar(c.center, c.radius, t)),
        (EntityKind::Polyline(p), LinkAt::Vertex(i)) => {
            p.vertices.get(usize::try_from(i).ok()?).map(|v| v.at)
        }
        (EntityKind::Polyline(p), LinkAt::SegmentMiddle(i)) => {
            crate::pedit::segment_middle(p, usize::try_from(i).ok()?)
        }
        (EntityKind::Polyline(p), LinkAt::SegmentCenter(i)) => {
            crate::pedit::segment_arc(p, usize::try_from(i).ok()?).map(|(c, ..)| c)
        }
        (EntityKind::Polyline(p), LinkAt::SegmentOnCurve(i, t)) => {
            crate::pedit::segment_arc(p, usize::try_from(i).ok()?).map(|(c, r, ..)| polar(c, r, t))
        }
        (EntityKind::Polyline(p), LinkAt::Start) => p.vertices.first().map(|v| v.at),
        (EntityKind::Polyline(p), LinkAt::End) => p.vertices.last().map(|v| v.at),
        (EntityKind::Point(p), LinkAt::Insertion) => Some(p.at),
        (EntityKind::Insert(i), LinkAt::Insertion) => Some(i.at),
        (EntityKind::Text(t), LinkAt::Insertion) => Some(t.at),
        _ => None,
    }
}

/// The places of an entity a point can be tied to, in the order a point
/// on several is tied to the first.
fn places(kind: &EntityKind) -> Vec<LinkAt> {
    match kind {
        EntityKind::Line(_) => vec![LinkAt::Start, LinkAt::End, LinkAt::Middle],
        EntityKind::Arc(_) => vec![LinkAt::Start, LinkAt::End, LinkAt::Center, LinkAt::Middle],
        EntityKind::Circle(_) => vec![LinkAt::Center],
        // Its vertices, then its segments' middles (mitcad#5346: a box
        // drawn as a polyline dimensioned from a side's middle), then its
        // arc segments' centers (mitcad#5350).
        EntityKind::Polyline(p) => {
            let segments = match p.vertices.len() {
                0 | 1 => 0,
                n if p.closed => n,
                n => n - 1,
            };
            (0..p.vertices.len())
                .filter_map(|i| u32::try_from(i).ok())
                .map(LinkAt::Vertex)
                .chain(
                    (0..segments)
                        .filter_map(|i| u32::try_from(i).ok())
                        .map(LinkAt::SegmentMiddle),
                )
                .chain(
                    (0..segments)
                        .filter(|i| crate::pedit::segment_arc(p, *i).is_some())
                        .filter_map(|i| u32::try_from(i).ok())
                        .map(LinkAt::SegmentCenter),
                )
                .collect()
        }
        EntityKind::Point(_) | EntityKind::Insert(_) | EntityKind::Text(_) => {
            vec![LinkAt::Insertion]
        }
        _ => Vec::new(),
    }
}

/// How near a point must be to a place to be tied to it: a point snapped
/// to it, or typed as its coordinates.
fn near(p: P2) -> f64 {
    1e-9 * (1.0 + p[0].abs().max(p[1].abs()))
}

/// The entity of a space and its place a point lies on (an end, a middle,
/// a center, a vertex, a point's point), found through the spatial index;
/// None when it lies on none.
pub fn tie(drafting: &Drafting, space: &SpaceId, p: P2) -> Option<(Handle, LinkAt)> {
    let store = drafting.space(space)?;
    let tolerance = near(p);
    for pick in store.pick_all(p, tolerance) {
        let Some(e) = store.get(pick.handle) else {
            continue;
        };
        for at in places(&e.kind) {
            if anchor_point(&e.kind, at).is_some_and(|q| dist(p, q) <= tolerance) {
                return Some((pick.handle, at));
            }
        }
    }
    None
}

/// The tie of a point on a circle or an arc at its angle from the center.
pub fn on_curve(handle: Handle, kind: &EntityKind, p: P2) -> Option<(Handle, LinkAt)> {
    let center = match kind {
        EntityKind::Circle(c) => c.center,
        EntityKind::Arc(a) => a.center,
        _ => return None,
    };
    Some((
        handle,
        LinkAt::OnCurve((p[1] - center[1]).atan2(p[0] - center[0])),
    ))
}

/// The tie of a point on a polyline's arc segment `seg` at its angle from
/// the arc's center (mitcad#5350); None for a straight segment.
pub fn on_segment_curve(
    handle: Handle,
    kind: &EntityKind,
    seg: u32,
    p: P2,
) -> Option<(Handle, LinkAt)> {
    let EntityKind::Polyline(pl) = kind else {
        return None;
    };
    let (center, ..) = crate::pedit::segment_arc(pl, usize::try_from(seg).ok()?)?;
    Some((
        handle,
        LinkAt::SegmentOnCurve(seg, (p[1] - center[1]).atan2(p[0] - center[0])),
    ))
}

/// Ties a dimension's points (by DXF group) to the places of entities
/// given, and names it among those entities' reactors.
pub fn tie_points(
    drafting: &mut Drafting,
    space: &SpaceId,
    dimension: Handle,
    ties: &[(u8, Handle, LinkAt)],
) {
    if ties.is_empty() {
        return;
    }
    let Some(store) = drafting.space_mut(space) else {
        return;
    };
    store.modify(dimension, |e| {
        if let Some(d) = dimension_of_mut(&mut e.kind) {
            for (code, entity, at) in ties {
                d.links.retain(|l| l.point != *code);
                d.links.push(DimLink {
                    point: *code,
                    entity: *entity,
                    at: *at,
                });
            }
        }
    });
    link_sources(drafting, space, dimension);
}

/// Names a dimension among the reactors of the entities it is tied to.
pub fn link_sources(drafting: &mut Drafting, space: &SpaceId, dimension: Handle) {
    let Some(store) = drafting.space_mut(space) else {
        return;
    };
    let Some(d) = store.get(dimension).and_then(|e| dimension_of(&e.kind)) else {
        return;
    };
    let mut wanted: Vec<Handle> = Vec::new();
    for link in &d.links {
        let unlinked = store
            .get(link.entity)
            .is_some_and(|e| !e.common.attached.reactors.contains(&dimension));
        if unlinked && !wanted.contains(&link.entity) {
            wanted.push(link.entity);
        }
    }
    store.modify_many(&wanted, |e| e.common.attached.reactors.push(dimension));
}

/// Ties a dimension taken elsewhere (copied, pasted, moved without what
/// it measures, taken into a block) to what it is to follow there
/// (mitcad#4745): each tie's entity given by `keep` (its copy, or itself
/// where it comes along); a tie `keep` gives none for is let go, its point
/// staying where it is. Nothing for another kind of entity.
pub fn relink(kind: &mut EntityKind, keep: impl Fn(Handle) -> Option<Handle>) {
    if let Some(d) = dimension_of_mut(kind) {
        d.links = d
            .links
            .iter()
            .filter_map(|l| {
                keep(l.entity).map(|entity| DimLink {
                    entity,
                    point: l.point,
                    at: l.at,
                })
            })
            .collect();
    }
}

/// Lets go every tie of a space's dimensions to the entities `gone` (no
/// longer in the space: taken into a block), and those entities' reactors
/// naming them.
pub fn let_go(drafting: &mut Drafting, space: &SpaceId, gone: &HashSet<Handle>) {
    let Some(store) = drafting.space_mut(space) else {
        return;
    };
    let tied: Vec<Handle> = store
        .iter()
        .filter(|e| {
            dimension_of(&e.kind).is_some_and(|d| d.links.iter().any(|l| gone.contains(&l.entity)))
        })
        .map(|e| e.handle)
        .collect();
    store.modify_many(&tied, |e| {
        relink(&mut e.kind, |h| (!gone.contains(&h)).then_some(h))
    });
}

/// The dimensions an edit from `before` to `after` makes follow the
/// entities they are tied to, each with its space, as they are to be;
/// none when no tied entity changed. A dimension the edit changed itself
/// keeps what the edit made of it.
pub fn follow(before: &Drafting, after: &Drafting) -> Vec<(SpaceId, Entity)> {
    let mut spaces = vec![SpaceId::Model];
    spaces.extend(after.papers.keys().map(|k| SpaceId::Paper(k.clone())));
    let mut out = Vec::new();
    for id in spaces {
        let (Some(old), Some(new)) = (before.space(&id), after.space(&id)) else {
            continue;
        };
        for h in crate::hatch::follow::touched(old, new) {
            let Some(e) = new.get(h) else {
                continue;
            };
            if dimension_of(&e.kind).is_none_or(|d| d.links.is_empty()) {
                continue;
            }
            if old
                .get(h)
                .is_some_and(|b| !Arc::ptr_eq(b, e) && b.kind != e.kind)
            {
                continue;
            }
            if let Some(updated) = refit(e, new) {
                out.push((id.clone(), updated));
            }
        }
    }
    out
}

/// Makes the dimensions tied to `edited` (the entities of `space` an edit
/// has just changed) follow them, but those in `skip` (moved with them by
/// the same transform).
pub fn follow_edited(drafting: &mut Drafting, space: &SpaceId, edited: &[Handle], skip: &[Handle]) {
    let Some(store) = drafting.space(space) else {
        return;
    };
    let skip: HashSet<Handle> = skip.iter().copied().collect();
    let mut dims = BTreeSet::new();
    for h in edited {
        if let Some(e) = store.get(*h) {
            dims.extend(
                e.common
                    .attached
                    .reactors
                    .iter()
                    .copied()
                    .filter(|r| !skip.contains(r)),
            );
        }
    }
    let mut updates = Vec::new();
    for h in dims {
        let Some(e) = store.get(h) else {
            continue;
        };
        if let Some(updated) = refit(e, store) {
            updates.push((space.clone(), updated));
        }
    }
    crate::hatch::follow::apply(drafting, updates);
}

/// A dimension with its tied points where their places are now; None when
/// nothing changes.
pub fn refit(entity: &Entity, store: &Store<Entity>) -> Option<Entity> {
    let d = dimension_of(&entity.kind)?;
    if d.links.is_empty() {
        return None;
    }
    let mut moves: Vec<(u8, P2, P2)> = Vec::new();
    let mut kept: Vec<DimLink> = Vec::new();
    let mut tied = 0usize;
    for link in &d.links {
        let place = store
            .get(link.entity)
            .and_then(|e| anchor_point(&e.kind, link.at));
        let (Some(now), Some(was)) = (place, point(d, link.point)) else {
            continue;
        };
        kept.push(*link);
        tied += 1;
        if dist(now, was) > 0.0 {
            moves.push((link.point, was, now));
        }
    }
    if moves.is_empty() && kept.len() == d.links.len() {
        return None;
    }
    let mut out = entity.clone();
    let kind = d.kind;
    let arc = matches!(entity.kind, EntityKind::ArcDimension(_));
    let mean = if tied == 0 {
        [0.0, 0.0]
    } else {
        let sum = moves.iter().fold([0.0, 0.0], |s, (_, a, b)| {
            [s[0] + b[0] - a[0], s[1] + b[1] - a[1]]
        });
        [sum[0] / tied as f64, sum[1] / tied as f64]
    };
    let od = dimension_of_mut(&mut out.kind)?;
    od.links = kept;
    for (code, _, now) in &moves {
        super::put(od, *code, *now);
    }
    let shift = |p: &mut P2, by: P2| {
        p[0] += by[0];
        p[1] += by[1];
    };
    let moved = |code: u8| {
        moves
            .iter()
            .find(|(c, ..)| *c == code)
            .map_or([0.0, 0.0], |(_, a, b)| [b[0] - a[0], b[1] - a[1]])
    };
    if arc {
        // Its dimension arc and text with the arc's center.
        let by = moved(15);
        shift(&mut od.definition, by);
        if od.text_moved {
            shift(&mut od.text_at, by);
        }
    } else {
        match kind {
            DimKind::Linear | DimKind::Aligned => {
                if !moves.iter().any(|(c, ..)| *c == 10) {
                    shift(&mut od.definition, mean);
                }
                shift(&mut od.text_at, mean);
            }
            DimKind::Angular => {
                if let Some(p) = od.p16.as_mut() {
                    shift(p, mean);
                }
                shift(&mut od.text_at, mean);
            }
            DimKind::Angular3Point => {
                let by = moved(15);
                if !moves.iter().any(|(c, ..)| *c == 10) {
                    shift(&mut od.definition, by);
                }
                shift(&mut od.text_at, by);
            }
            DimKind::Radius => {
                let by = moved(10);
                shift(&mut od.text_at, by);
            }
            DimKind::Diameter => {
                let by = [mean[0], mean[1]];
                shift(&mut od.text_at, by);
            }
            DimKind::Ordinate => {
                let by = moved(13);
                let along = if od.ordinate_x {
                    [by[0], 0.0]
                } else {
                    [0.0, by[1]]
                };
                if let Some(p) = od.p14.as_mut() {
                    shift(p, along);
                }
                shift(&mut od.text_at, along);
            }
        }
    }
    if let EntityKind::ArcDimension(a) = &mut out.kind
        && let (Some(c), Some(p), Some(q)) = (a.dimension.p15, a.dimension.p13, a.dimension.p14)
    {
        a.start_angle = (p[1] - c[1])
            .atan2(p[0] - c[0])
            .rem_euclid(std::f64::consts::TAU);
        a.end_angle = (q[1] - c[1])
            .atan2(q[0] - c[0])
            .rem_euclid(std::f64::consts::TAU);
    }
    refresh(&mut out.kind);
    Some(out)
}

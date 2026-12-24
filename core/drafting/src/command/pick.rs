// SPDX-License-Identifier: MIT
//! The entity pick prompt (mitcad#4742): a step that needs exactly one
//! entity, and where it was picked, asks for it with
//! [`Ask::Entity`](super::Ask::Entity). A click on an entity in the view
//! gives [`Value::Pick`], typed coordinates a [`Value::Point`] that picks
//! the entity nearest to them; either takes only what mitcad#4739's
//! selection can take ([`crate::select::selectable`]: drawn, on a layer
//! that is not locked), found as a click finds it
//! ([`crate::select::picked`]). A step that takes entities of some types
//! only (a line, an arc, a polyline's segment; mitcad#5351) names them
//! ([`super::Request::types`]) and takes the nearest of those
//! ([`picked_of`]), not a dimension over them. Steps that take several
//! entities ask for a selection ([`super::select`]).
//!
//! A point step may take an object too (mitcad#5562, a dimension's first
//! extension line origin: [`super::Request::or_entity`]): a click on an
//! object of its types away from any object snap point near the pointer
//! takes the object ([`object_at`]), and the object under the pointer is
//! highlighted before the click as an entity step's is
//! ([`picked_outline`]).

use mitcad_geom2d::bulge::is_arc;
use mitcad_geom2d::geometry::P2;

use super::Value;
use crate::entity::{EntityKind, Polyline};
use crate::handle::Handle;
use crate::select::{self, selectable};
use crate::snap::{SnapKind, Snapped};
use crate::space::{Drafting, SpaceId};

/// An entity picked and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picked {
    pub handle: Handle,
    pub at: P2,
}

/// How near to a typed point an entity is picked: a thousandth of the
/// space's extent (a click in the view picks within some pixels in the
/// app, which sends the entity it found).
pub fn typed_tolerance(drafting: &Drafting, space: &SpaceId) -> f64 {
    let size = drafting
        .space(space)
        .and_then(|s| s.bounds())
        .map_or(0.0, |b| b.size());
    (size * 1e-3).max(1e-6)
}

/// The entity a value of an entity step picks: None for Enter (the end of
/// a repeating step). Refused in words when nothing is there or the value
/// is no pick.
pub fn picked(
    value: &Value,
    drafting: &Drafting,
    space: &SpaceId,
) -> Result<Option<Picked>, String> {
    picked_of(value, drafting, space, &[])
}

/// As [`picked`], for a step that takes only entities of `types` (DXF
/// type names, [`super::Request::types`]; mitcad#5351): typed coordinates
/// pick the nearest entity of those, and a pick given on an entity of
/// another type (a dimension over the side meant) takes the nearest one
/// of those at the same place when there is one there; without one the
/// entity given stays, for the command to refuse in words.
pub fn picked_of(
    value: &Value,
    drafting: &Drafting,
    space: &SpaceId,
    types: &[&str],
) -> Result<Option<Picked>, String> {
    let store = drafting
        .space(space)
        .ok_or("The space of the command is gone.")?;
    let tolerance = typed_tolerance(drafting, space);
    match value {
        Value::Enter => Ok(None),
        Value::Pick { handle, at } => match store.get(*handle) {
            Some(e) if selectable(e, &drafting.tables) => {
                let handle = if select::of_types(e, types) {
                    *handle
                } else {
                    select::under_of(drafting, space, *at, tolerance, types)
                        .first()
                        .copied()
                        .unwrap_or(*handle)
                };
                Ok(Some(Picked { handle, at: *at }))
            }
            Some(_) => Err("The picked object is hidden or on a locked layer.".to_string()),
            None => Err("The picked object is not in this space.".to_string()),
        },
        // Of another type only: that one, for the command to refuse in
        // words.
        Value::Point(p) => select::under_of(drafting, space, *p, tolerance, types)
            .first()
            .copied()
            .or_else(|| select::picked(drafting, space, *p, tolerance, 0))
            .map(|handle| Some(Picked { handle, at: *p }))
            .ok_or_else(|| "No object is there: pick one.".to_string()),
        _ => Err("Pick an object.".to_string()),
    }
}

/// The segment of a polyline nearest to `at` (where it was picked): its
/// start's and its end's vertex indices, and whether it is straight; None
/// for a polyline without segments.
pub(crate) fn polyline_segment(p: &Polyline, at: P2) -> Option<(usize, usize, bool)> {
    let path = crate::pedit::path_of_vertices(&p.vertices, p.closed);
    let segments = path.segments();
    if segments == 0 {
        return None;
    }
    let (u, _) = path.closest(at);
    // The parameter's whole part is its segment; its end is the last's.
    let i = (u.max(0.0).floor() as usize).min(segments - 1);
    let j = (i + 1) % p.vertices.len();
    Some((i, j, !is_arc(p.vertices[i].bulge)))
}

/// Whether an object snap is a point of its own on an entity (an end, a
/// middle, a centre, a node, a quadrant, a crossing, an insertion point)
/// or the origin,
/// which a click near it means; not a point found along a curve (nearest,
/// extension, perpendicular, tangent, parallel).
fn fixed_point(kind: SnapKind) -> bool {
    matches!(
        kind,
        SnapKind::Endpoint
            | SnapKind::Midpoint
            | SnapKind::Center
            | SnapKind::Node
            | SnapKind::Quadrant
            | SnapKind::Intersection
            | SnapKind::ApparentIntersection
            | SnapKind::Insertion
            | SnapKind::Origin
    )
}

/// At a point step that takes an object too (mitcad#5562,
/// [`super::Request::or_entity`]): the object of `types` a click at
/// `cursor` takes instead of the point the snap gives (`snapped`): the
/// nearest one within half the `aperture` (a pick's reach), when no object
/// snap point holds within the aperture of the pointer (a centre found from
/// an arc's curve is no point near it). None with the object snaps off
/// (`object_snaps`: false, or an override typed for the point): the click
/// gives the point.
pub fn object_at(
    drafting: &Drafting,
    space: &SpaceId,
    snapped: &Snapped,
    cursor: P2,
    aperture: f64,
    types: &[&str],
    object_snaps: bool,
) -> Option<Handle> {
    if types.is_empty() || !object_snaps || !aperture.is_finite() || aperture <= 0.0 {
        return None;
    }
    let near = |p: P2| (p[0] - cursor[0]).hypot(p[1] - cursor[1]) <= aperture;
    if snapped.snap.is_some_and(fixed_point) && near(snapped.point) {
        return None;
    }
    select::under_of(drafting, space, cursor, aperture / 2.0, types)
        .first()
        .copied()
}

/// What a pick of `handle` at `at` takes at a step that takes entities of
/// `types` (mitcad#5562), to highlight under the pointer before the click:
/// a drawing (a copy sharing the drawing's chunks) holding it under its
/// handle, a polyline's picked segment alone where a polyline's segment is
/// what the step takes. None for nothing to pick there.
pub fn picked_outline(
    drafting: &Drafting,
    space: &SpaceId,
    handle: Handle,
    at: P2,
    types: &[&str],
) -> Option<(Handle, Drafting)> {
    let picked = picked_of(&Value::Pick { handle, at }, drafting, space, types)
        .ok()
        .flatten()?;
    let entity = drafting.space(space)?.get(picked.handle)?;
    let mut copy = drafting.clone();
    if let EntityKind::Polyline(pl) = &entity.kind {
        let (i, j, _) = polyline_segment(pl, picked.at)?;
        let mut first = pl.vertices[i].clone();
        let mut last = pl.vertices[j].clone();
        last.bulge = 0.0;
        if first.at == last.at {
            first.bulge = 0.0;
        }
        let segment = Polyline {
            vertices: vec![first, last],
            closed: false,
            width: pl.width,
            linetype_gen: pl.linetype_gen,
            curve: None,
        };
        copy.space_mut(space)?.modify(picked.handle, |e| {
            e.kind = EntityKind::Polyline(segment);
        });
    }
    Some((picked.handle, copy))
}

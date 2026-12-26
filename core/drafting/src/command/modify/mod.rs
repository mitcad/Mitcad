// SPDX-License-Identifier: MIT
//! The modify commands of the geometry group (mitcad#4742): Offset, Trim,
//! Extend, Fillet, Chamfer, Break, Break at Point, Join, Explode and
//! Lengthen. The geometry is `mitcad-geom2d`'s: intersections, offsets,
//! where two curves meet, corner fillets and polylines by bulges
//! ([`mitcad_geom2d::bulge`]). The sketch's trim, extend, fillet and break
//! rules (`core/sketch/src/modify.rs`) are their specification: Trim takes
//! away the piece around the pick between the nearest cuts, Extend moves
//! the end nearest the pick to the nearest edge ahead of it.
//!
//! What a command looks at near an entity comes from the space's spatial
//! index ([`crate::Store::crossing`]), never from a walk over every
//! entity.

mod brk;
mod explode;
mod fillet;
mod join;
mod lengthen;
mod offset;
mod trim;

#[cfg(test)]
mod tests;

pub use brk::{make_break, make_break_at_point};
pub use explode::{ExplodeCommand, make_explode};
pub use fillet::{make_chamfer, make_fillet};
pub use join::make_join;
pub use lengthen::make_lengthen;
pub use offset::make_offset;
pub use trim::{make_extend, make_trim};

use std::f64::consts::TAU;

use mitcad_geom2d::bulge::{BulgePath, BulgeVertex};
use mitcad_geom2d::geometry::{Curve2, P2, add, dot, scale, sub, unit};
use mitcad_geom2d::intersect::intersections;

use super::Context;
use crate::entity::{
    Arc as ArcEntity, Circle as CircleEntity, Ellipse as EllipseEntity, Entity, EntityKind,
    Line as LineEntity, Polyline, Spline, Vertex,
};
use crate::handle::Handle;
use crate::header::HeaderVar;
use crate::outline::{Outline, spline_curve};
use crate::raw::RawGroup;
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};

/// The refusal when the command's space is gone.
const NO_SPACE: &str = "The space of the command is gone.";
/// The refusal when a picked entity is gone.
const GONE: &str = "The object is gone.";

/// An entity's geometry as the modify commands work on it: one curve (a
/// line, an arc, a circle, an ellipse or an elliptical arc, a spline), or
/// a polyline's path with its constant width and whether its line type's
/// pattern runs on over the vertices.
#[derive(Clone, Debug)]
pub(crate) enum Shape {
    Curve(Curve2),
    Path {
        path: BulgePath,
        width: f64,
        linetype_gen: bool,
    },
}

impl Shape {
    /// The shape of an entity; None for what the modify commands do not
    /// cut (text, hatches, block references, …).
    pub(crate) fn of(kind: &EntityKind) -> Option<Shape> {
        match kind {
            EntityKind::Polyline(p) if p.vertices.len() >= 2 => Some(Shape::Path {
                path: path_of(p),
                width: p.width,
                linetype_gen: p.linetype_gen,
            }),
            EntityKind::Line(_)
            | EntityKind::Circle(_)
            | EntityKind::Arc(_)
            | EntityKind::Ellipse(_) => match kind.outline() {
                Outline::Curves { mut curves, .. } if curves.len() == 1 => {
                    curves.pop().map(Shape::Curve)
                }
                _ => None,
            },
            EntityKind::Spline(s) => {
                spline_curve(s.degree, &s.knots, &s.control, &s.weights).map(Shape::Curve)
            }
            _ => None,
        }
    }

    pub(crate) fn domain(&self) -> (f64, f64) {
        match self {
            Shape::Curve(c) => c.domain(),
            Shape::Path { path, .. } => path.domain(),
        }
    }

    pub(crate) fn closed(&self) -> bool {
        match self {
            Shape::Curve(c) => c.is_closed(),
            Shape::Path { path, .. } => path.closed,
        }
    }

    pub(crate) fn point(&self, u: f64) -> P2 {
        match self {
            Shape::Curve(c) => c.point(u),
            Shape::Path { path, .. } => path.point(u),
        }
    }

    /// The unit direction of travel at a parameter.
    pub(crate) fn direction(&self, u: f64) -> P2 {
        match self {
            Shape::Curve(c) => unit(c.eval(u)[1]),
            Shape::Path { path, .. } => path.direction(u),
        }
    }

    /// The parameter of the point nearest to `p` and its distance.
    pub(crate) fn closest(&self, p: P2) -> (f64, f64) {
        match self {
            Shape::Curve(c) => c.closest(p),
            Shape::Path { path, .. } => path.closest(p),
        }
    }

    /// Its curves.
    pub(crate) fn curves(&self) -> Vec<Curve2> {
        match self {
            Shape::Curve(c) => vec![c.clone()],
            Shape::Path { path, .. } => path.curves(),
        }
    }

    /// The parameters where it meets a curve within `tol`, in order.
    pub(crate) fn hits(&self, edge: &Curve2, tol: f64) -> Vec<f64> {
        let mut out: Vec<f64> = match self {
            Shape::Curve(c) => intersections(c, edge, tol)
                .into_iter()
                .map(|h| c.wrap(h.ta))
                .collect(),
            Shape::Path { path, .. } => path.hits(edge, tol).into_iter().map(|h| h.0).collect(),
        };
        out.sort_by(f64::total_cmp);
        out
    }

    /// The rectangle its curves take.
    pub(crate) fn bounds(&self) -> Option<Rect> {
        curves_bounds(&self.curves())
    }

    /// A parameter of a closed shape wrapped into its domain.
    pub(crate) fn wrap(&self, u: f64) -> f64 {
        let (lo, hi) = self.domain();
        if self.closed() && hi > lo {
            lo + (u - lo).rem_euclid(hi - lo)
        } else {
            u
        }
    }

    /// The open piece from `u0` to `u1` (`u0 < u1`; a closed shape's `u1`
    /// may pass its end and wrap round) as an entity: a circle's or an
    /// arc's piece an arc, an ellipse's an elliptical arc, a spline's a
    /// spline, a polyline's a polyline with its widths. None for an empty
    /// piece.
    pub(crate) fn piece(&self, u0: f64, u1: f64) -> Option<EntityKind> {
        let span = self.domain().1 - self.domain().0;
        if u1 - u0 <= 1e-12 * span.abs().max(1.0) || !u0.is_finite() || !u1.is_finite() {
            return None;
        }
        match self {
            Shape::Curve(c) => curve_piece(c, u0, u1).map(|c| kind_of(&c)),
            Shape::Path {
                path,
                width,
                linetype_gen,
            } => {
                let piece = path.piece(u0, u1);
                (piece.segments() > 0).then(|| polyline_of(&piece, *width, *linetype_gen))
            }
        }
    }

    /// The pieces left when the stretch from `u0` to `u1` (in its
    /// direction; a closed shape's across its start when `u1 < u0`) is
    /// taken away; none of a closed shape when it is the whole.
    pub(crate) fn without(&self, u0: f64, u1: f64) -> Vec<EntityKind> {
        let (lo, hi) = self.domain();
        if self.closed() {
            let (a, mut b) = (self.wrap(u1), self.wrap(u0));
            if b <= a {
                b += hi - lo;
            }
            return self.piece(a, b).into_iter().collect();
        }
        let (a, b) = if u0 <= u1 { (u0, u1) } else { (u1, u0) };
        self.piece(lo, a)
            .into_iter()
            .chain(self.piece(b, hi))
            .collect()
    }
}

/// The piece of a curve from `u0` to `u1`.
fn curve_piece(c: &Curve2, u0: f64, u1: f64) -> Option<Curve2> {
    if u1 <= u0 {
        return None;
    }
    match c {
        Curve2::Line { .. } => Some(Curve2::Line {
            a: c.point(u0),
            b: c.point(u1),
        }),
        Curve2::Circle { center, radius, .. } | Curve2::Arc { center, radius, .. } => {
            Some(Curve2::Arc {
                center: *center,
                radius: *radius,
                start: u0,
                end: u1,
            })
        }
        Curve2::Ellipse {
            center,
            major,
            minor,
            rotation,
        }
        | Curve2::EllipticalArc {
            center,
            major,
            minor,
            rotation,
            ..
        } => Some(Curve2::EllipticalArc {
            center: *center,
            major: *major,
            minor: *minor,
            rotation: *rotation,
            start: u0,
            end: u1,
        }),
        Curve2::Nurbs(n) => {
            let (lo, hi) = n.domain();
            let piece = if c.is_closed() && u1 > hi {
                n.piece_around(u0, u1 - (hi - lo))
            } else {
                n.piece(u0, u1)
            };
            piece.map(Curve2::Nurbs)
        }
    }
}

/// The entity of a curve: a line, a circle, an arc, an ellipse or a
/// spline.
pub(crate) fn kind_of(c: &Curve2) -> EntityKind {
    let ellipse = |center: P2, major: f64, minor: f64, rotation: f64, start: f64, end: f64| {
        EntityKind::Ellipse(EllipseEntity {
            center,
            major_axis: [major * rotation.cos(), major * rotation.sin()],
            ratio: if major > 0.0 { minor / major } else { 1.0 },
            start,
            end,
        })
    };
    match c {
        Curve2::Line { a, b } => EntityKind::Line(LineEntity { start: *a, end: *b }),
        Curve2::Circle { center, radius, .. } => EntityKind::Circle(CircleEntity {
            center: *center,
            radius: *radius,
        }),
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => EntityKind::Arc(ArcEntity {
            center: *center,
            radius: *radius,
            start_angle: start.rem_euclid(TAU),
            end_angle: end.rem_euclid(TAU),
        }),
        Curve2::Ellipse {
            center,
            major,
            minor,
            rotation,
        } => ellipse(*center, *major, *minor, *rotation, 0.0, TAU),
        Curve2::EllipticalArc {
            center,
            major,
            minor,
            rotation,
            start,
            end,
        } => ellipse(
            *center,
            *major,
            *minor,
            *rotation,
            start.rem_euclid(TAU),
            end.rem_euclid(TAU),
        ),
        Curve2::Nurbs(n) => EntityKind::Spline(Spline {
            degree: n.degree as u32,
            knots: n.knots.clone(),
            control: n.control.clone(),
            weights: n.weights.clone(),
            fit: Vec::new(),
            closed: false,
            periodic: false,
            ..Default::default()
        }),
    }
}

/// A polyline's path: its vertices with their bulges and widths.
pub(crate) fn path_of(p: &Polyline) -> BulgePath {
    BulgePath::new(
        p.vertices
            .iter()
            .map(|v| BulgeVertex {
                at: v.at,
                bulge: v.bulge,
                widths: [v.start_width, v.end_width],
            })
            .collect(),
        p.closed,
    )
}

/// The polyline of a path with a constant width, its line type's pattern
/// running on over the vertices or not.
pub(crate) fn polyline_of(path: &BulgePath, width: f64, linetype_gen: bool) -> EntityKind {
    EntityKind::Polyline(Polyline {
        vertices: path
            .vertices
            .iter()
            .map(|v| Vertex {
                at: v.at,
                bulge: v.bulge,
                start_width: v.widths[0],
                end_width: v.widths[1],
            })
            .collect(),
        closed: path.closed,
        width,
        linetype_gen,
        curve: None,
    })
}

/// The rectangle some curves take.
pub(crate) fn curves_bounds(curves: &[Curve2]) -> Option<Rect> {
    Rect::of_points(curves.iter().flat_map(|c| {
        let (a, b) = c.bounds();
        [a, b]
    }))
    .filter(Rect::is_finite)
}

/// A length tolerance for geometry within a rectangle: a millionth of a
/// unit for a drawing about a thousand units across.
pub(crate) fn tolerance(r: &Rect) -> f64 {
    let far = r
        .min
        .iter()
        .chain(r.max.iter())
        .fold(r.size(), |m, v| m.max(v.abs()));
    1e-9 * far.max(1000.0)
}

/// The curves an entity cuts or bounds with: its outline's curves, an
/// infinite line's or a ray's stretch across `near`.
pub(crate) fn edge_curves(kind: &EntityKind, near: &Rect) -> Vec<Curve2> {
    match kind.outline() {
        Outline::Curves { curves, .. } => curves,
        Outline::Infinite {
            base,
            direction,
            ray,
        } => {
            let d = unit(direction);
            let s = dot(sub(near.center(), base), d);
            let r = near.size() * 2.0 + 1.0;
            let from = if ray { (s - r).max(0.0) } else { s - r };
            let to = s + r;
            if to <= from {
                return Vec::new();
            }
            vec![Curve2::Line {
                a: add(base, scale(d, from)),
                b: add(base, scale(d, to)),
            }]
        }
        _ => Vec::new(),
    }
}

/// The edges a command cuts or bounds with: every entity, or those
/// picked.
#[derive(Clone, Debug)]
pub(crate) enum Edges {
    All,
    Picked(Vec<Handle>),
}

/// The edge curves touching `near`, the entity `except` left out: from
/// the space's index for every entity, else the picked ones.
pub(crate) fn edges_near(
    drafting: &Drafting,
    space: &SpaceId,
    edges: &Edges,
    near: &Rect,
    except: Handle,
) -> Vec<Curve2> {
    let Some(store) = drafting.space(space) else {
        return Vec::new();
    };
    let handles = match edges {
        Edges::All => store.crossing(near),
        Edges::Picked(picked) => picked.clone(),
    };
    handles
        .into_iter()
        .filter(|h| *h != except)
        .filter_map(|h| store.get(h))
        .flat_map(|e| edge_curves(&e.kind, near))
        .collect()
}

/// The entity of a handle in the command's space.
pub(crate) fn entity(cx: &Context<'_>, handle: Handle) -> Result<Entity, String> {
    let store = cx.drafting.space(cx.space).ok_or(NO_SPACE)?;
    store
        .get(handle)
        .map(|e| (**e).clone())
        .ok_or_else(|| GONE.to_string())
}

/// Gives an entity another geometry, keeping its handle, its properties
/// and its place in the draw order.
pub(crate) fn set_kind(
    cx: &mut Context<'_>,
    handle: Handle,
    kind: EntityKind,
) -> Result<(), String> {
    let mut e = entity(cx, handle)?;
    e.kind = kind;
    cx.drafting.place(&mut e);
    let store = cx.drafting.space_mut(cx.space).ok_or(NO_SPACE)?;
    if store.replace(e) {
        Ok(())
    } else {
        Err(GONE.to_string())
    }
}

/// Puts `kinds` in place of an entity: the first keeps its handle,
/// properties and place, each other comes with its properties directly
/// above the one before; none erases it.
pub(crate) fn replace_with(
    cx: &mut Context<'_>,
    handle: Handle,
    kinds: Vec<EntityKind>,
) -> Result<(), String> {
    let original = entity(cx, handle)?;
    let mut kinds = kinds.into_iter();
    let Some(first) = kinds.next() else {
        cx.drafting
            .space_mut(cx.space)
            .ok_or(NO_SPACE)?
            .remove(handle);
        return Ok(());
    };
    set_kind(cx, handle, first)?;
    let mut anchor = handle;
    for kind in kinds {
        let added = add_above(cx, original.common.clone(), kind, anchor)?;
        anchor = added;
    }
    Ok(())
}

/// Adds an entity directly above `anchor` in the draw order.
pub(crate) fn add_above(
    cx: &mut Context<'_>,
    common: crate::entity::Common,
    kind: EntityKind,
    anchor: Handle,
) -> Result<Handle, String> {
    let added = cx.drafting.add(cx.space, common, kind).ok_or(NO_SPACE)?;
    cx.drafting
        .space_mut(cx.space)
        .ok_or(NO_SPACE)?
        .move_next_to(added, anchor, true);
    Ok(added)
}

/// A setting the drawing keeps in its header (`$FILLETRAD`, `$CHAMFERA`,
/// `$CHAMFERB`, `$OFFSETDIST`: DXF's, so that a file keeps them).
pub(crate) fn setting(drafting: &Drafting, name: &str) -> Option<f64> {
    drafting
        .header
        .other(name)?
        .groups
        .iter()
        .find(|g| g.0 == 40)?
        .1
        .trim()
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite())
}

/// Keeps a setting in the drawing's header.
pub(crate) fn set_setting(drafting: &mut Drafting, name: &str, value: f64) {
    let groups = vec![RawGroup::new(40, format!("{value}"))];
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

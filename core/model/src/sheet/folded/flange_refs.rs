// SPDX-License-Identifier: MIT
//! A flange's sizes taken from picked geometry (mitcad#3125; reference/sheet-metal.md,
//! "Flange sizes from picked geometry").
//!
//! The picks are read as the flange is evaluated, in the frame of its
//! (first) edge as the input sheet has it, and turned into the sizes the
//! flange is built from: the angle from a face or plane, the length To a
//! vertex, an edge or a plane, the width Between two picks along the edge.
//! The flange is then built as one with those sizes typed, so a pick that
//! moves moves the wall with it on the next recompute.
//!
//! - Angle from a face or plane (`angle_from`): the plane must run along
//!   the edge. Its normal `v` (a face's outward normal) takes the panel's
//!   front normal `n`'s part: the wall's direction at angle 0 is `v x e`
//!   (`e` the edge's canonical direction), turned towards `v` by the
//!   angle; the panel's own front face gives the angle measured from the
//!   panel.
//! - Length To (`length.to`): the wall ends where the end of its outer
//!   surface (its inner surface for the length mode `inner`) reaches the
//!   pick: a point's plane square to the wall, an edge square to the
//!   wall's direction, or a plane the wall runs into. The length the mode
//!   measures follows from that end.
//! - Width Between (`width.between`): each pick crosses the edge's line at
//!   one place (a point square to the edge, the place an edge comes
//!   nearest to it, the place a plane cuts it); the wall runs between the
//!   two, as a width from the middle of the edge gives it.
//!
//! A derived part's mount frame is read as a point, its origin; a joint
//! origin as its plane, or as a point where the flange says so
//! (`length.to_point`, the width's `from_point` and `to_point`,
//! mitcad#6945): Convert to Features puts a joint origin in a frame's
//! place, and the flange keeps its size.

use std::f64::consts::{PI, TAU};

use mitcad_vec3::{add, cross, dot, scale, sub, unit};

use super::bends::{
    BendMetrics, PortFrame, collinear_run, construction, port_frame, port_frame_between,
};
use super::*;
use crate::datum::{CurveGeometry, Datum, DatumKind};
use crate::features::geom_ref::GeomRef;
use crate::features::sheet_folded::*;

type V3 = [f64; 3];

/// How far from square or parallel a pick may lie (as a cosine).
const SQUARE: f64 = 1e-6;

/// A pick read as a point, a line or a plane.
#[derive(Debug, Clone, Copy)]
enum Picked {
    Point(V3),
    Line { origin: V3, direction: V3 },
    Plane { origin: V3, normal: V3 },
}

/// The pick `r`; with `as_point` a joint origin is a point, its origin.
fn picked<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    r: &GeomRef,
    as_point: bool,
) -> Result<Picked, String> {
    let as_plane = |ctx: &mut EvalContext<'_, K>| -> Result<Picked, String> {
        let p = ctx.plane(r)?;
        Ok(Picked::Plane {
            origin: p.origin,
            normal: p.normal(),
        })
    };
    let as_line = |ctx: &mut EvalContext<'_, K>| -> Result<Picked, String> {
        let a = ctx.axis(r)?;
        Ok(Picked::Line {
            origin: a.origin,
            direction: a.direction,
        })
    };
    match r {
        GeomRef::Origin(origin) => match origin.kind() {
            DatumKind::Plane => as_plane(ctx),
            DatumKind::Axis => as_line(ctx),
            DatumKind::Point => Ok(Picked::Point(ctx.point(r)?)),
        },
        GeomRef::Datum(uid) => Ok(match ctx.datum(*uid)? {
            Datum::Plane(p) if as_point => Picked::Point(p.origin),
            Datum::Plane(p) => Picked::Plane {
                origin: p.origin,
                normal: p.normal(),
            },
            Datum::Axis(a) => Picked::Line {
                origin: a.origin,
                direction: a.direction,
            },
            Datum::Point(p) => Picked::Point(p.point),
        }),
        GeomRef::Face { .. } | GeomRef::FixedPlane { .. } => as_plane(ctx),
        GeomRef::Edge { .. } => match ctx.curve(r)? {
            CurveGeometry::Line { start, end } => Ok(Picked::Line {
                origin: start,
                direction: sub(end, start),
            }),
            // A circle's centre, as points of edges are read.
            _ => Ok(Picked::Point(ctx.point(r)?)),
        },
        GeomRef::SketchCurves { .. } | GeomRef::FixedAxis { .. } => as_line(ctx),
        _ => Ok(Picked::Point(ctx.point(r)?)),
    }
}

/// The flange `d` with the sizes its picked geometry gives, its picks
/// left out; none when it picks nothing.
pub(super) fn resolved<K: Kernel>(
    d: &SheetFlangeDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<Option<SheetFlangeDef<f64>>, String> {
    let between = match &d.width {
        Some(SheetFlangeWidth::Between {
            from,
            to,
            from_point,
            to_point,
            root,
        }) => Some(((from.clone(), *from_point), (to.clone(), *to_point), *root)),
        _ => None,
    };
    if d.length.to.is_none() && d.angle_from.is_none() && between.is_none() {
        return Ok(None);
    }
    if d.profile.is_some() || d.hem.is_some() || d.corner.is_some() {
        return Err(
            "A flange with a profile sketch, a hem or a corner joint takes its sizes from them, \
             not from picked geometry; type its length, angle and width instead."
                .into(),
        );
    }
    if between.is_some() && d.offsets.is_some() {
        return Err("a sheet flange takes offsets or a width, not both".into());
    }
    let (state, rules) = match super::lofted::flange_base(ctx, d)? {
        Some((base, rules)) => (base.proxy, rules),
        None => read(ctx, d.body)?,
    };
    let rules = rules.with_fold_allowance(d.allowance.as_ref());
    let frame = if d.run {
        let (_, first, last) = collinear_run(&state, &d.boundary)?;
        port_frame_between(&state, &d.boundary, first, last)?
    } else {
        port_frame(&state, &d.boundary)?
    };
    let mut out = d.clone();
    if let Some(reference) = &d.angle_from {
        let plane = ctx.plane(reference)?;
        out.angle = angle_from(plane.normal(), &frame, d.angle)?;
        out.angle_from = None;
    }
    if let Some(reference) = &d.length.to {
        let pick = picked(ctx, reference, d.length.to_point)?;
        out.length.value = length_to(&pick, &frame, &out, &rules)?;
        out.length.to = None;
        out.length.to_point = false;
    }
    if let Some(((from, from_point), (to, to_point), root)) = between {
        let a = along_edge(&picked(ctx, &from, from_point)?, &frame)?;
        let b = along_edge(&picked(ctx, &to, to_point)?, &frame)?;
        out.width = Some(between_width(a, b, frame.width, root)?);
    }
    Ok(Some(out))
}

/// The width from the middle of an edge `edge` long of a wall between the
/// places `a` and `b` along it.
fn between_width(
    a: f64,
    b: f64,
    edge: f64,
    root: Option<f64>,
) -> Result<SheetFlangeWidth<f64>, String> {
    let (lo, hi) = (a.min(b), a.max(b));
    if hi - lo <= TOLERANCE {
        return Err(
            "The two picks the flange's width runs between cross its edge at one place; pick two \
             that lie apart along the edge."
                .into(),
        );
    }
    let half = edge / 2.0;
    Ok(SheetFlangeWidth::Middle {
        before: half - lo,
        after: hi - half,
        root,
    })
}

/// The flange's angle from the panel for `angle` measured from the plane
/// of normal `normal` (see the module notes), in `(-180, 180]` degrees.
fn angle_from(normal: V3, frame: &PortFrame, angle: f64) -> Result<f64, String> {
    let v = unit(normal)
        .ok_or("The face or plane the flange's angle is measured from has no normal.")?;
    if dot(v, frame.e).abs() > SQUARE {
        return Err(
            "The face or plane the flange's angle is measured from does not run along the \
             flange's edge; pick one parallel to the edge."
                .into(),
        );
    }
    // The wall's direction at angle 0: in the plane, square to the edge.
    let flat = cross(v, frame.e);
    let from = dot(flat, frame.n).atan2(dot(flat, frame.m));
    let mut theta = (from + angle + PI).rem_euclid(TAU) - PI;
    if theta <= -PI + 1e-12 {
        theta += TAU;
    }
    if theta.abs() <= 1e-9 {
        return Err(
            "At this angle from the picked face or plane the wall would lie flat in the panel's \
             plane; change the angle."
                .into(),
        );
    }
    Ok(theta)
}

/// The length `d`'s mode measures for a wall that ends on `pick` (see the
/// module notes); `d.angle` is the angle from the panel.
fn length_to(
    pick: &Picked,
    frame: &PortFrame,
    d: &SheetFlangeDef<f64>,
    rules: &crate::features::sheet::SheetRulesDef<f64>,
) -> Result<f64, String> {
    let metrics = BendMetrics::past_half_turn(d.angle, d.radius, rules)?;
    let tangent = metrics.offset(d.position)?;
    let built = construction(frame, tangent, 0.0, &metrics);
    let SheetEmbedding::Plane { front_frame, .. } = &built.moving else {
        return Err("a flange's wall is not planar".into());
    };
    let w = front_frame.x_axis;
    let centre = built.cylinder.centre;
    let radial = unit(sub(front_frame.origin, centre)).ok_or("a flange's bend has no radius")?;
    // The root of the surface whose end lies on the pick.
    let surface = if d.length.mode == SheetLengthMode::Inner {
        metrics.radius
    } else {
        metrics.radius + metrics.thickness
    };
    let root = add(centre, scale(radial, surface));
    let wall = match *pick {
        Picked::Point(p) => dot(sub(p, root), w),
        Picked::Line { origin, direction } => {
            let u = unit(direction).ok_or("The edge the flange's length runs to has no length.")?;
            if dot(u, w).abs() > SQUARE {
                return Err(
                    "The edge the flange's length runs to slants along the wall; pick an edge \
                     parallel to the flange's edge, a vertex or a plane."
                        .into(),
                );
            }
            dot(sub(origin, root), w)
        }
        Picked::Plane { origin, normal } => {
            let n = unit(normal).ok_or("The plane the flange's length runs to has no normal.")?;
            let s = dot(w, n);
            if s.abs() <= SQUARE {
                return Err(
                    "The wall runs parallel to the plane its length runs to and never reaches it; \
                     pick another plane, a vertex or an edge."
                        .into(),
                );
            }
            dot(sub(origin, root), n) / s
        }
    };
    if !wall.is_finite() || wall <= TOLERANCE {
        return Err(
            "The geometry the flange's length runs to lies at the bend or behind it; pick \
             geometry beyond the bend, on the side the wall goes to."
                .into(),
        );
    }
    let setback = match d.length.mode {
        SheetLengthMode::Tangent => 0.0,
        SheetLengthMode::Inner => metrics.setback(metrics.inner, "inner")?,
        SheetLengthMode::Outer => metrics.setback(metrics.outer, "outer")?,
        SheetLengthMode::OuterTangent => metrics.extent,
    };
    Ok(wall + setback)
}

/// Where `pick` crosses the line of the edge of `frame`, along its axial
/// direction from its origin (see the module notes).
fn along_edge(pick: &Picked, frame: &PortFrame) -> Result<f64, String> {
    let e = frame.e;
    match *pick {
        Picked::Point(p) => Ok(dot(sub(p, frame.origin), e)),
        Picked::Line { origin, direction } => {
            let u = unit(direction).ok_or("An edge the flange's width runs to has no length.")?;
            let b = dot(e, u);
            let across = 1.0 - b * b;
            if across <= SQUARE {
                return Err(
                    "An edge the flange's width runs to runs along the flange's edge and crosses \
                     it nowhere; pick an edge across it, a vertex or a plane."
                        .into(),
                );
            }
            // The place on the edge's line nearest to the picked line.
            let w0 = sub(frame.origin, origin);
            Ok((b * dot(u, w0) - dot(e, w0)) / across)
        }
        Picked::Plane { origin, normal } => {
            let n = unit(normal).ok_or("A plane the flange's width runs to has no normal.")?;
            let s = dot(e, n);
            if s.abs() <= SQUARE {
                return Err(
                    "A plane the flange's width runs to runs along the flange's edge and crosses \
                     it nowhere; pick a plane across the edge, a vertex or an edge."
                        .into(),
                );
            }
            Ok(dot(sub(origin, frame.origin), n) / s)
        }
    }
}

#[cfg(test)]
#[path = "flange_refs_tests.rs"]
mod tests;

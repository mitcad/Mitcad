// SPDX-License-Identifier: MIT
//! Punch (mitcad#3121): forms of the built-in library placed at sketch
//! points of one flat panel of a sheet, built on the sheet and kept in its
//! state (`sheet/punch.rs` has the forms' plane geometry).
//!
//! The sketch must lie on a panel's front or back surface; its points,
//! mapped into the panel's chart, must all lie on that panel's material,
//! the first one deciding the panel. Each form's footprint must lie on the
//! panel's material (clear of its outline, holes and cutouts), clear of
//! the panel's bends (the edges where it meets the rest of the sheet) by
//! the punch's clearance, and clear of the other forms and beads on the
//! panel.
//!
//! **The solid.** At each point, in the form's frame (`u` along, `v`
//! across, `w` out of the side it stands out of), two tools are built in
//! the panel's current place: the region between the standing surface's
//! plane and its curve (joined) and the region between the other surface's
//! plane and its curve, a thickness below (cut), each reaching half a
//! thickness past its plane on the side away from `w`. A louver or a lance
//! is the common part of its section across swept along the length and
//! its section along swept across; a dimple's half section and a flanged
//! hole's collar and hole are turned a full turn about `w`; a knockout's
//! slots are cut through. The tools of all the points are united, the
//! joined tool joined and the cut tool cut: the material left lies
//! between the two curves, a thickness apart.
//!
//! The faces are named by the feature and section curve: the form at the
//! `k`-th point (from 1) has its curves keyed from `10000 k`: a louver's
//! or a lance's section across from `c<10000k+1>`, its other surface's
//! from `+101`, its section along from `+201` and its other surface's from
//! `+301`; a dimple's half section from `+1`, its other surface's from
//! `+501`; a flanged hole's collar from `+1`, its hole from `+501`; a
//! knockout's `j`-th slot (from 0) from `+100 j + 1`.
//!
//! The punch is a [`SheetOverlayKind::Punch`] of the sheet, made again on
//! every rebuilt solid where its panel lies then ([`remade`]): Unfold and
//! Refold move it with the panel and the Flat Pattern draws it (`flat.rs`).
//! A Fold whose line leaves all of a punch's forms on its moving side
//! gives the punch to the moving panel ([`folded_punches`]). A rebuild
//! that brings a bend near a form, or changes another volume than the
//! punch did, is refused in words.

use std::f64::consts::TAU;

use super::bead::{edge_points, in_material, joined, loops, region, single};
use super::*;
use crate::features::hole::SketchPoint;
use crate::features::sheet_punch::{PunchDirection, SheetPunchDef};
use crate::kernel::{Axis, BooleanOp, ExtrudeSpec, RevolveSpec};
use crate::profile::ProfileRegion;
use crate::sheet::bead::{Piece, left2, scale2, segment_distance, segments, unit2};
use crate::sheet::punch::{PunchShape, PunchSide, SheetPunch, knockout_slots};
use crate::sketch::geometry::Curve2;
use mitcad_vec3::{add, cross, dot, scale, sub};

const NOT_ON_FACE: &str = "a punch's sketch must lie on a flat face of the sheet, with its \
                           points on that face";

const OFF_FACE: &str = "a punched form runs off its face: keep every form on the face's \
                        material, clear of its edges, holes and cutouts";

const NEAR_BEND: &str = "a punched form is too near a bend of its face: keep every form clear \
                         of the bends by the punch's clearance";

const OVERLAP: &str = "punched forms overlap: keep the forms on a face apart by their sizes, \
                       and clear of the face's beads";

const IN_THE_WAY: &str = "other material of the sheet lies in the way of a punched form: keep \
                          cuts, flanges and other parts of the sheet clear of the forms";

const GONE: &str = "a punch's flat face is no longer a face of the sheet";

/// How near a free edge may come to a form's footprint.
const EDGE_BAND: f64 = 0.01;

/// The punch feature: the forms built on the sheet's current body and kept
/// in its state.
pub(crate) fn punch<K: Kernel>(
    d: &SheetPunchDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (mut state, rules) = read(ctx, d.body)?;
    let t = rules.thickness;
    let shape = d.shape(t, rules.bend_radius);
    shape.check(t)?;
    let sketch = ctx.sketch(d.sketch)?;
    let mut points = Vec::with_capacity(d.points.len());
    for point in &d.points {
        points.push(match point {
            SketchPoint::At(uv) => *uv,
            SketchPoint::Center(curve) => match sketch.solved.curves.get(curve) {
                Some(
                    Curve2::Circle { center, .. }
                    | Curve2::Arc { center, .. }
                    | Curve2::Ellipse { center, .. }
                    | Curve2::EllipticalArc { center, .. },
                ) => *center,
                _ => return Err("a point of the punch is no longer in its sketch".into()),
            },
            SketchPoint::Point(p) => *sketch
                .solved
                .points
                .get(p)
                .ok_or("a point of the punch is no longer in its sketch")?,
        });
    }
    let (panel, sketch_side, map) = on_panel(&state, &sketch.frame, t, &points)?;
    let patch = chart(&state, panel)?;
    let (frame, parity) = plane(patch)?;
    // The side the forms stand out of: the sketch's for `out`.
    let side = match (d.direction, sketch_side) {
        (PunchDirection::Out, s) => s,
        (PunchDirection::In, SheetReferenceSide::Front) => SheetReferenceSide::Back,
        (PunchDirection::In, SheetReferenceSide::Back) => SheetReferenceSide::Front,
    };
    let angle = d.angle.unwrap_or(0.0);
    let along = [angle.cos(), angle.sin()];
    let u_axis = unit2([
        map.x_axis[0] * along[0] + map.y_axis[0] * along[1],
        map.x_axis[1] * along[0] + map.y_axis[1] * along[1],
    ]);
    // `v` a quarter turn counter-clockwise from `u` seen from the standing
    // side: `w x u` in 3D.
    let w = out_of(frame, parity, side);
    let in_3d = |a: [f64; 2]| add(scale(frame.x_axis, a[0]), scale(frame.y_axis, a[1]));
    let left = left2(u_axis);
    let v_axis = if dot(in_3d(left), cross(w, in_3d(u_axis))) >= 0.0 {
        left
    } else {
        scale2(left, -1.0)
    };
    let clearance = d.clearance.unwrap_or(2.0 * t + rules.bend_radius);
    let punch = SheetPunch {
        panel,
        side,
        points: points.iter().map(|p| map.point(*p)).collect(),
        u_axis,
        v_axis,
        shape,
        flat: d.flat,
        clearance,
        thickness: t,
    };
    check_clear(&state, &punch, None)?;
    let before = ctx.body(d.body)?;
    let press = pressed(ctx, &state, &punch, ctx.uid, before)?;
    state.overlays.push(SheetOverlay {
        feature: ctx.uid,
        kind: SheetOverlayKind::Punch(punch),
        removed: press.change,
    });
    let mut output = FeatureOutput::default();
    finish(&mut output, state, &rules, press.shape)?;
    Ok(output)
}

/// The panel whose front or back surface holds the sketch and whose
/// material holds the first point: the panel, the surface and the map from
/// the sketch to the panel's chart. Every point must lie on that panel.
fn on_panel(
    state: &SheetState,
    sketch: &SketchFrame,
    thickness: f64,
    points: &[[f64; 2]],
) -> Result<(PanelId, SheetReferenceSide, Isometry2), String> {
    let first = points.first().ok_or(NOT_ON_FACE)?;
    for patch in &state.charts {
        let SheetDomainRef::Panel(panel) = patch.domain else {
            continue;
        };
        let Ok((frame, parity)) = plane(patch) else {
            continue;
        };
        let Some(map) = super::cut::sketch_surface_map(*sketch, frame, parity, thickness) else {
            continue;
        };
        let polygons = loops(&patch.regions)?;
        if !in_material(&polygons, map.point(*first)) {
            continue;
        }
        if points
            .iter()
            .any(|p| !in_material(&polygons, map.point(*p)))
        {
            return Err(OFF_FACE.into());
        }
        let offset = dot(sub(sketch.origin, frame.origin), frame.normal()) * parity.sign();
        let side = if offset.abs() <= 1e-6 {
            SheetReferenceSide::Front
        } else {
            SheetReferenceSide::Back
        };
        return Ok((panel, side, map));
    }
    Err(NOT_ON_FACE.into())
}

/// The direction out of a panel's surface `side`, away from its material.
fn out_of(frame: SketchFrame, parity: MaterialParity, side: SheetReferenceSide) -> [f64; 3] {
    // From the front towards the back.
    let material = scale(frame.normal(), parity.sign());
    match side {
        SheetReferenceSide::Front => scale(material, -1.0),
        SheetReferenceSide::Back => material,
    }
}

/// Whether two closed polylines lie apart: no segments closer than
/// `apart`, neither inside the other.
fn apart(a: &[[f64; 2]], b: &[[f64; 2]], gap: f64) -> bool {
    let closed = |p: &[[f64; 2]]| {
        let mut v = p.to_vec();
        if let Some(first) = p.first() {
            v.push(*first);
        }
        v
    };
    let (ca, cb) = (closed(a), closed(b));
    let near = segments(&ca)
        .any(|(a0, a1)| segments(&cb).any(|(b0, b1)| segment_distance(a0, a1, b0, b1) <= gap));
    let inside = |outer: &[[f64; 2]], inner: &[[f64; 2]]| {
        inner
            .first()
            .is_some_and(|p| crate::sketch::geometry::polygon_contains(outer, *p))
    };
    !near && !inside(a, b) && !inside(b, a)
}

/// The forms must lie on their panel's material, clear of its free edges,
/// of its bends by the clearance, of each other and of the panel's other
/// forms and beads (`except`: the punch itself, when it is made again).
fn check_clear(
    state: &SheetState,
    punch: &SheetPunch,
    except: Option<FeatureUid>,
) -> Result<(), String> {
    let patch = chart(state, punch.panel).map_err(|_| GONE.to_owned())?;
    let polygons = loops(&patch.regions)?;
    if punch.points.iter().any(|p| !in_material(&polygons, *p)) {
        return Err(OFF_FACE.into());
    }
    let footprints = punch.footprints()?;
    let closed: Vec<Vec<[f64; 2]>> = footprints
        .iter()
        .map(|f| {
            let mut v = f.clone();
            v.extend(f.first().copied());
            v
        })
        .collect();
    for edge in patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
    {
        let points = edge_points(edge)?;
        let bend = joined(state, patch.domain, edge);
        for (footprint, outline) in footprints.iter().zip(&closed) {
            let mut nearest = f64::INFINITY;
            for (a, b) in segments(&points) {
                for (c, e) in segments(outline) {
                    nearest = nearest.min(segment_distance(a, b, c, e));
                }
            }
            // An edge inside the footprint (a hole under the form).
            let within = points
                .first()
                .is_some_and(|p| crate::sketch::geometry::polygon_contains(footprint, *p));
            if bend {
                if within || nearest < punch.clearance.max(EDGE_BAND) - 1e-6 {
                    return Err(NEAR_BEND.into());
                }
            } else if within || nearest <= EDGE_BAND {
                return Err(OFF_FACE.into());
            }
        }
    }
    for (i, a) in footprints.iter().enumerate() {
        for b in &footprints[i + 1..] {
            if !apart(a, b, EDGE_BAND) {
                return Err(OVERLAP.into());
            }
        }
    }
    for overlay in &state.overlays {
        if Some(overlay.feature) == except {
            continue;
        }
        match &overlay.kind {
            SheetOverlayKind::Punch(other) if other.panel == punch.panel => {
                for b in &other.footprints()? {
                    if footprints.iter().any(|a| !apart(a, b, EDGE_BAND)) {
                        return Err(OVERLAP.into());
                    }
                }
            }
            SheetOverlayKind::Bead(bead) if bead.panel == punch.panel => {
                let Ok(section) = bead.section.section() else {
                    continue;
                };
                let reach = section.reach();
                let step = (reach / 4.0).clamp(0.05, 1.0);
                for path in bead.polylines(step) {
                    for outline in &closed {
                        let near = segments(&path).any(|(a, b)| {
                            segments(outline).any(|(c, e)| segment_distance(a, b, c, e) < reach)
                        });
                        let inside = path.first().is_some_and(|p| {
                            crate::sketch::geometry::polygon_contains(outline, *p)
                        });
                        if near || inside {
                            return Err(OVERLAP.into());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// A form's frame in 3D at a point of its panel's chart: the point on the
/// standing surface and the `u`, `v`, `w` axes.
#[derive(Debug, Clone, Copy)]
struct Local {
    origin: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    w: [f64; 3],
}

fn local(patch: &SheetPatch, punch: &SheetPunch, point: [f64; 2]) -> Result<Local, String> {
    let (frame, parity) = plane(patch)?;
    let w = out_of(frame, parity, punch.side);
    // The back surface lies a thickness from the chart's front plane.
    let lift = match punch.side {
        SheetReferenceSide::Front => [0.0; 3],
        SheetReferenceSide::Back => scale(w, punch.thickness),
    };
    let in_3d = |a: [f64; 2]| add(scale(frame.x_axis, a[0]), scale(frame.y_axis, a[1]));
    Ok(Local {
        origin: add(frame.point(point), lift),
        u: in_3d(punch.u_axis),
        v: in_3d(punch.v_axis),
        w,
    })
}

/// The common part of two tools.
fn common<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    a: &K::Shape,
    b: &K::Shape,
) -> Result<K::Shape, String> {
    let result = ctx
        .kernel
        .boolean(BooleanOp::Intersect, &[a], b)
        .map_err(|e| e.to_string())?;
    single(result, crate::sheet::punch::UNMADE)
}

/// The tools of a punch in its panel's current place: the one joined (none
/// for knockouts) and the one cut.
fn tools<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    patch: &SheetPatch,
    punch: &SheetPunch,
    feature: FeatureUid,
) -> Result<(Option<K::Shape>, K::Shape), String> {
    let k = ctx.kernel;
    let kernel = |e: crate::kernel::KernelError| e.to_string();
    let t = punch.thickness;
    let e = t / 2.0;
    let extrude = |frame: SketchFrame,
                   region: &ProfileRegion,
                   direction: [f64; 3],
                   start: f64,
                   end: f64|
     -> Result<K::Shape, String> {
        k.extrude(&ExtrudeSpec {
            feature,
            frame,
            regions: std::slice::from_ref(region),
            direction,
            start,
            end,
        })
        .map_err(kernel)
    };
    let turned = |l: &Local, region: &ProfileRegion| -> Result<K::Shape, String> {
        k.revolve(&RevolveSpec {
            feature,
            frame: SketchFrame {
                origin: l.origin,
                x_axis: l.u,
                y_axis: l.w,
            },
            regions: std::slice::from_ref(region),
            axis: Axis {
                origin: l.origin,
                direction: l.w,
            },
            angle1: TAU,
            angle2: None,
            target: None,
        })
        .map_err(kernel)
    };
    let mut joins = Vec::new();
    let mut cuts = Vec::new();
    for (i, point) in punch.points.iter().enumerate() {
        let l = local(patch, punch, *point)?;
        let base = 10_000 * (i as u32 + 1);
        match punch.shape {
            PunchShape::Louver { length, width, .. } | PunchShape::Lance { length, width, .. } => {
                let hood = punch.shape.hood(t)?;
                // A louver open on its right has its section across turned.
                let across_axis = match punch.shape {
                    PunchShape::Louver {
                        open_side: PunchSide::Right,
                        ..
                    } => scale(l.v, -1.0),
                    _ => l.v,
                };
                let (lh, wh) = (length / 2.0, width / 2.0);
                let first = |pieces: &[Piece]| pieces.first().map(Piece::start).ok_or(UNMADE);
                let last = |pieces: &[Piece]| pieces.last().map(Piece::end).ok_or(UNMADE);
                let other_from = first(&hood.across_other)?[0];
                let across = [
                    region(&hood.across, &[[wh, -e], [-wh, -e]], base)?,
                    region(
                        &hood.across_other,
                        &[[wh, -t - e], [other_from, -t - e]],
                        base + 100,
                    )?,
                ];
                let (from, to) = (first(&hood.along_other)?[0], last(&hood.along_other)?[0]);
                let along = [
                    region(&hood.along, &[[lh, -e], [-lh, -e]], base + 200)?,
                    region(
                        &hood.along_other,
                        &[[to, -t - e], [from, -t - e]],
                        base + 300,
                    )?,
                ];
                let reach_u = lh + t + 1.0;
                let reach_v = wh + t + 1.0;
                let mut made = Vec::new();
                for (across, along) in across.iter().zip(&along) {
                    let swept = extrude(
                        SketchFrame {
                            origin: l.origin,
                            x_axis: across_axis,
                            y_axis: l.w,
                        },
                        across,
                        l.u,
                        -reach_u,
                        reach_u,
                    )?;
                    let ends = extrude(
                        SketchFrame {
                            origin: l.origin,
                            x_axis: l.u,
                            y_axis: l.w,
                        },
                        along,
                        across_axis,
                        -reach_v,
                        reach_v,
                    )?;
                    made.push(common(ctx, &swept, &ends)?);
                }
                cuts.push(made.pop().ok_or(UNMADE)?);
                joins.push(made.pop().ok_or(UNMADE)?);
            }
            PunchShape::Dimple { .. } => {
                let section = punch.shape.dimple(t)?;
                let half = section.half;
                let face = region(&section.face_half, &[[half, -e], [0.0, -e]], base)?;
                let other = region(
                    &section.other_half,
                    &[[half, -t - e], [0.0, -t - e]],
                    base + 500,
                )?;
                joins.push(turned(&l, &face)?);
                cuts.push(turned(&l, &other)?);
            }
            PunchShape::FlangedHole { .. } => {
                let c = punch.shape.collar(t)?;
                let h = c.height;
                let wall = region(
                    &[Piece::Line {
                        a: [c.inner(h), h],
                        b: [c.inner(-e), -e],
                    }],
                    &[[c.inner(-e) + c.wall, -e], [c.inner(h) + c.wall, h]],
                    base,
                )?;
                let hole = region(
                    &[Piece::Line {
                        a: [c.inner(h + e), h + e],
                        b: [c.inner(-t - e), -t - e],
                    }],
                    &[[0.0, -t - e], [0.0, h + e]],
                    base + 500,
                )?;
                joins.push(turned(&l, &wall)?);
                cuts.push(turned(&l, &hole)?);
            }
            PunchShape::Knockout { .. } => {
                for (j, slot) in knockout_slots(&punch.shape)?.iter().enumerate() {
                    // Its last line closes the loop.
                    let pieces = &slot[..slot.len().saturating_sub(1)];
                    let slot_region = region(pieces, &[], base + 100 * j as u32)?;
                    cuts.push(extrude(
                        SketchFrame {
                            origin: l.origin,
                            x_axis: l.u,
                            y_axis: l.v,
                        },
                        &slot_region,
                        l.w,
                        -t - e,
                        e,
                    )?);
                }
            }
        }
    }
    let unite = |tools: &[K::Shape]| -> Result<K::Shape, String> {
        let refs: Vec<&K::Shape> = tools.iter().collect();
        k.unite(&refs).map_err(kernel)
    };
    let join = if joins.is_empty() {
        None
    } else {
        Some(unite(&joins)?)
    };
    Ok((join, unite(&cuts)?))
}

const UNMADE: &str = crate::sheet::punch::UNMADE;

/// A punch pressed into a sheet ([`pressed`]).
struct Press<S> {
    shape: S,
    /// The volume it removed less the volume it added.
    change: f64,
    /// The volume of the sheet before it.
    before: f64,
}

/// Whether two changes of volume are the same: the volumes are integrals
/// of the whole body, so within a millionth of it.
fn same_change(change: f64, expected: f64, before: f64) -> bool {
    let scale = before.abs().max(expected.abs()).max(1.0);
    (change - expected).abs() <= 1e-6 * scale
}

/// The punch's forms pressed into `shape` (the sheet in its current
/// place).
fn pressed<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    state: &SheetState,
    punch: &SheetPunch,
    feature: FeatureUid,
    shape: K::Shape,
) -> Result<Press<K::Shape>, String> {
    let patch = chart(state, punch.panel).map_err(|_| GONE.to_owned())?;
    let (join, cut) = tools(ctx, patch, punch, feature)?;
    let volume = |s: &K::Shape| -> Result<f64, String> {
        Ok(ctx
            .kernel
            .mass_properties(s)
            .map_err(|e| e.to_string())?
            .volume)
    };
    let before = volume(&shape)?;
    let mut result = shape;
    if let Some(join) = join {
        result = single(
            ctx.kernel
                .boolean(BooleanOp::Join, &[&result], &join)
                .map_err(|e| e.to_string())?,
            "the punched form does not meet its face: the sheet is not where its sketch is",
        )?;
    }
    let result = single(
        ctx.kernel
            .boolean(BooleanOp::Cut, &[&result], &cut)
            .map_err(|e| e.to_string())?,
        "the punch would cut the sheet apart",
    )?;
    let change = before - volume(&result)?;
    Ok(Press {
        shape: result,
        change,
        before,
    })
}

/// A punch of the sheet made again on a rebuilt solid (the sheet's
/// [`super::cut::with_overlays`]): in its panel's place now, still clear of
/// its face's bends and edges, changing the volume it changed when it was
/// made.
pub(crate) fn remade<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    state: &SheetState,
    overlay: &SheetOverlay,
    punch: &SheetPunch,
    shape: K::Shape,
) -> Result<K::Shape, String> {
    check_clear(state, punch, Some(overlay.feature))?;
    let press = pressed(ctx, state, punch, overlay.feature, shape)?;
    if !same_change(press.change, overlay.removed, press.before) {
        return Err(IN_THE_WAY.into());
    }
    Ok(press.shape)
}

/// A Fold of `panel` along a line: its punches whose forms all lie on the
/// moving side go to the moving panel `moving`, whose chart keeps the
/// panel's coordinates, so they fold with it; those on the stationary side
/// or beside the line's extent stay ([`super::bead::folded_beads`] for the
/// frame). A punch the bend strip runs through, or whose forms lie on both
/// sides, is refused in words.
pub(crate) fn folded_punches(
    state: &mut SheetState,
    panel: PanelId,
    moving: PanelId,
    to_operation: Isometry2,
    tangent: f64,
    far_tangent: f64,
    extent: [f64; 2],
) -> Result<(), String> {
    for overlay in &mut state.overlays {
        let SheetOverlayKind::Punch(punch) = &mut overlay.kind else {
            continue;
        };
        if punch.panel != panel {
            continue;
        }
        let mut stays = 0;
        let mut moves = 0;
        for footprint in punch.footprints()? {
            let points: Vec<[f64; 2]> = footprint.iter().map(|p| to_operation.point(*p)).collect();
            let low = |k: usize| points.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
            let high = |k: usize| {
                points
                    .iter()
                    .map(|p| p[k])
                    .fold(f64::NEG_INFINITY, f64::max)
            };
            let beside = high(1) <= extent[0] + TOLERANCE || low(1) >= extent[1] - TOLERANCE;
            if beside || high(0) <= tangent + TOLERANCE {
                stays += 1;
            } else if low(0) >= far_tangent - TOLERANCE {
                moves += 1;
            } else {
                return Err(
                    "the fold's bend runs through a punched form: fold clear of the forms".into(),
                );
            }
        }
        if moves > 0 && stays > 0 {
            return Err(
                "the fold's line runs between the forms of one punch: the forms of a punch stay \
                 on one face"
                    .into(),
            );
        }
        if moves > 0 {
            punch.panel = moving;
        }
    }
    Ok(())
}

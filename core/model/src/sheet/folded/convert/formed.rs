// SPDX-License-Identifier: MIT
//! Formed bends (mitcad#2962): a body whose flat faces are joined by
//! cylindrical faces, as a sheet bent when it was made has them (an
//! imported sheet-metal part, or a solid with concentric rounds on the
//! two sides of a corner), converts without Bend Edges.
//!
//! From the picked face, every cylindrical face tangent to a panel along a
//! straight edge of its axis' direction that leads on, tangent along
//! another such edge, to one flat face is a bend, and that face the next
//! panel (on the sheet's front, the material behind it). The bend keeps
//! the body's geometry:
//!
//! - its wall is the distance between its front cylinder and the cylinder
//!   about the same axis on its other side, and must be the rules'
//!   thickness;
//! - its inside radius is the body's (the front's radius where the front
//!   is the bend's inside, less the thickness where it is the outside);
//!   an own bend radius must be that radius, and the rules must bend with
//!   it;
//! - the face after it is built where the bend puts it (a flange's
//!   construction from the tangent line, setback 0), so it must lie in
//!   the plane of the body's face, and both faces must run the whole bend.
//!
//! The bends are developed at the rules' neutral surface (their K-factor
//! or allowance), with the holes and cut-outs of the faces' outlines. The
//! sheet must then be the body: its volume and centre of mass, as a plate
//! is checked.

use super::*;
use crate::features::sheet::SheetRulesDef;
use crate::sheet::folded::bends::coverage;

/// Lengths (mm) within this agree: the body's faces are read exactly.
const NEAR: f64 = 1e-5;
/// Directions within this (the sine of the angle between them) agree.
const PARALLEL: f64 = 1e-8;

/// A formed bend: the front's cylindrical face between the flat faces
/// `from` and `to`, tangent to both.
pub(super) struct Formed {
    face: FaceName,
    axis_point: V3,
    axis: V3,
    /// The front cylinder's radius.
    radius: f64,
    from: usize,
    to: usize,
    /// The straight edges where it meets the face before it and the face
    /// after it.
    from_edge: (EdgeName, V3, V3),
    to_edge: (EdgeName, V3, V3),
}

/// The panels' faces (the picked one first) and the formed bends between
/// them, in the order they are reached.
pub(super) struct Reached {
    faces: Vec<Face>,
    bends: Vec<Formed>,
}

/// The distance of `p` from the axis through `origin` along `axis`.
fn off_axis(p: V3, origin: V3, axis: V3) -> f64 {
    let d = sub(p, origin);
    norm(sub(d, scale(axis, dot(d, axis))))
}

/// Whether the cylinder (`origin`, unit `axis`, `radius`) touches the flat
/// `face` along the straight edge `start`..`end`.
fn tangent(face: &Face, (origin, axis, radius): (V3, V3, f64), start: V3, end: V3) -> bool {
    let Ok(along) = unit(sub(end, start)) else {
        return false;
    };
    norm(cross(along, axis)) <= PARALLEL
        && dot(axis, face.normal).abs() <= PARALLEL
        && (dot(sub(origin, face.origin), face.normal).abs() - radius).abs() <= NEAR
        && (off_axis(start, origin, axis) - radius).abs() <= NEAR
        && (off_axis(end, origin, axis) - radius).abs() <= NEAR
}

/// The formed bends reached from the picked face `fixed`, or none when no
/// cylindrical face beside it leads on to a flat face.
pub(super) fn reach<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    fixed: Face,
) -> Result<Option<Reached>, String> {
    // The body's straight edges.
    let mut lines: Vec<(EdgeName, V3, V3)> = Vec::new();
    for info in ctx.kernel.edges(shape).map_err(kernel_error)? {
        let Some(name) = info.name else { continue };
        let Ok(TopoName::Edge(edge)) = name.parse::<TopoName>() else {
            continue;
        };
        if let Ok(CurveGeometry::Line { start, end }) = ctx.kernel.edge_geometry(shape, &edge) {
            lines.push((edge, start, end));
        }
    }
    let beside = |face: &FaceName, edge: &EdgeName| -> Option<FaceName> {
        let [a, b] = edge.faces();
        if a == face {
            Some(b.clone())
        } else if b == face {
            Some(a.clone())
        } else {
            None
        }
    };
    let mut faces = vec![fixed];
    let mut bends: Vec<Formed> = Vec::new();
    let mut next = 0;
    while next < faces.len() {
        let i = next;
        next += 1;
        let mut found: Vec<(Formed, Face)> = Vec::new();
        for (edge, start, end) in &lines {
            let Some(round) = beside(&faces[i].name, edge) else {
                continue;
            };
            if bends
                .iter()
                .chain(found.iter().map(|(b, _)| b))
                .any(|b| b.face == round)
                || faces.iter().any(|f| f.name == round)
            {
                continue;
            }
            let Ok(SurfaceGeometry::Cylinder {
                origin,
                axis,
                radius,
            }) = ctx.kernel.face_geometry(shape, &round)
            else {
                continue;
            };
            let axis = unit(axis)?;
            let cylinder = (origin, axis, radius);
            if !tangent(&faces[i], cylinder, *start, *end) {
                continue;
            }
            // Its far side: one flat face tangent to it along another
            // straight edge.
            let mut far: Vec<((EdgeName, V3, V3), Face)> = Vec::new();
            for (other, s, e) in &lines {
                let Some(name) = beside(&round, other) else {
                    continue;
                };
                if name == faces[i].name || far.iter().any(|(_, f)| f.name == name) {
                    continue;
                }
                let Ok(SurfaceGeometry::Plane { .. }) = ctx.kernel.face_geometry(shape, &name)
                else {
                    continue;
                };
                let flat = face(ctx, shape, &name)?;
                if tangent(&flat, cylinder, *s, *e) {
                    far.push(((other.clone(), *s, *e), flat));
                }
            }
            if far.len() > 1 {
                return Err(placed_at(
                    vec![NoticePlace::face(round.to_string())],
                    "a formed bend (a cylindrical face between flat faces) meets more than one \
                     flat face on its far side: it is no bend between two flanges",
                    format!(
                        "formed bend {round} meets more than one flat face on its far side: it is \
                         no bend between two flanges"
                    ),
                ));
            }
            let Some((to_edge, flat)) = far.pop() else {
                continue;
            };
            let reached_before = faces.iter().any(|f| f.name == flat.name)
                || found.iter().any(|(_, f)| f.name == flat.name);
            if reached_before {
                return Err(placed_at(
                    vec![
                        NoticePlace::face(round.to_string()),
                        NoticePlace::face(flat.name.to_string()),
                    ],
                    "the formed bends of the body close a loop: a flat sheet cannot fold into it",
                    format!(
                        "formed bend {round} closes a loop of bends at face {}: a flat sheet \
                         cannot fold into it",
                        flat.name
                    ),
                ));
            }
            found.push((
                Formed {
                    face: round,
                    axis_point: origin,
                    axis,
                    radius,
                    from: i,
                    to: 0,
                    from_edge: (edge.clone(), *start, *end),
                    to_edge,
                },
                flat,
            ));
        }
        for (mut bend, flat) in found {
            bend.to = faces.len();
            faces.push(flat);
            bends.push(bend);
        }
    }
    if bends.is_empty() {
        return Ok(None);
    }
    Ok(Some(Reached { faces, bends }))
}

/// The wall of a formed bend: the distance from its front cylinder to the
/// nearest cylinder about the same axis on the material's side, or none.
fn wall<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    bend: &Formed,
    outside: bool,
) -> Result<Option<f64>, String> {
    let mut best: Option<f64> = None;
    for (_, surface) in ctx.kernel.face_geometries(shape).map_err(kernel_error)? {
        let SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        } = surface
        else {
            continue;
        };
        let Ok(axis) = unit(axis) else { continue };
        if norm(cross(axis, bend.axis)) > PARALLEL
            || off_axis(origin, bend.axis_point, bend.axis) > NEAR
        {
            continue;
        }
        // The material lies inside an outside front, outside an inside one.
        let depth = if outside {
            bend.radius - radius
        } else {
            radius - bend.radius
        };
        if depth > NEAR && best.is_none_or(|b| depth < b) {
            best = Some(depth);
        }
    }
    Ok(best)
}

/// A bend placed from its faces, before the bends are made.
struct Placed {
    from: PanelId,
    to: PanelId,
    from_piece: CurvePieceRef,
    port: PortFrame,
    metrics: BendMetrics,
    cylinder: CylinderEmbedding,
}

/// The piece of the panel's boundary along the line `a`..`b`.
fn piece_along(
    state: &SheetState,
    panel: PanelId,
    (a, b): (V3, V3),
    bend: &Formed,
) -> Result<CurvePieceRef, String> {
    let boundary = edge_on(state, panel, a, b).map_err(|e| {
        placed_at(
            vec![NoticePlace::face(bend.face.to_string())],
            "a formed bend: a flat face beside it does not end in one whole straight edge along \
             it",
            format!("formed bend {}: {e}", bend.face),
        )
    })?;
    Ok(CurvePieceRef {
        curve: boundary.curve,
        piece: boundary.piece.unwrap_or(0),
    })
}

/// The sheet of the faces reached across formed bends: the panels placed
/// from the picked face's chart in `state` (its curves `slot` on), the
/// bends between them, checked against the body.
pub(super) fn convert<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    (d, shape): (&SheetConvertDef<f64>, &K::Shape),
    mut state: SheetState,
    rules: &SheetRulesDef<f64>,
    reached: Reached,
    mut slot: u32,
) -> Result<FeatureOutput<K::Shape>, String> {
    if let Some(rip) = d.rips.first() {
        return Err(placed_at(
            vec![NoticePlace::edge(rip.to_string())],
            "rip edges are not taken with the bends the body has formed; leave Rip Edges empty",
            format!(
                "rip edge {rip} is not taken with the bends the body has formed; leave the rips \
                 empty"
            ),
        ));
    }
    let uid = ctx.uid;
    let t = rules.thickness;
    let Reached { faces, bends } = reached;
    let mut placed: Vec<Placed> = Vec::new();
    for bend in &bends {
        let places = vec![NoticePlace::face(bend.face.to_string())];
        let from = &faces[bend.from];
        let to = &faces[bend.to];
        // The axis behind the front: the front is the bend's outside.
        let outside = dot(sub(bend.axis_point, from.origin), from.normal) < 0.0;
        let Some(depth) = wall(ctx, shape, bend, outside)? else {
            return Err(placed_at(
                places,
                "a formed bend has no cylindrical face about the same axis on its other side: \
                 the body is not a sheet of even thickness there",
                format!(
                    "formed bend {} has no cylindrical face about the same axis on its other \
                     side: the body is not a sheet of even thickness there",
                    bend.face
                ),
            ));
        };
        if (depth - t).abs() > NEAR {
            return Err(placed_at(
                places,
                format!(
                    "a formed bend's wall is {depth:.4} mm thick between its two cylindrical \
                     faces, but the rules' thickness is {t} mm: choose rules of the body's \
                     thickness"
                ),
                format!(
                    "formed bend {}: its wall is {depth:.4} mm thick between its two cylindrical \
                     faces, but the rules' thickness is {t} mm: choose rules of the body's \
                     thickness",
                    bend.face
                ),
            ));
        }
        let radius = if outside {
            bend.radius - t
        } else {
            bend.radius
        };
        if let Some(own) = d.radius
            && (own - radius).abs() > NEAR
        {
            return Err(placed_at(
                places,
                format!(
                    "a formed bend has an inside radius of {radius:.4} mm, which the sheet keeps: \
                     turn Own Bend Radius off or give it that radius"
                ),
                format!(
                    "formed bend {} has an inside radius of {radius:.4} mm, which the sheet \
                     keeps: turn the own bend radius off or give it that radius",
                    bend.face
                ),
            ));
        }
        let from_id = PanelId {
            feature: uid,
            slot: bend.from as u32,
        };
        let to_id = PanelId {
            feature: uid,
            slot: bend.to as u32,
        };
        let from_piece = piece_along(&state, from_id, (bend.from_edge.1, bend.from_edge.2), bend)?;
        let boundary = BoundaryRef {
            panel: from_id,
            curve: from_piece.curve.clone(),
            piece: Some(from_piece.piece),
            range: None,
            at: None,
        };
        let port = port_frame(&state, &boundary)?;
        // Which way the face after the bend runs from it.
        let away = into_face(to, bend.to_edge.1, bend.to_edge.2, uid)?.ok_or_else(|| {
            placed_at(
                places.clone(),
                "a formed bend: the flat face after it does not run from it",
                format!(
                    "formed bend {}: face {} does not run from it",
                    bend.face, to.name
                ),
            )
        })?;
        let angle = dot(away, port.n).atan2(dot(away, port.m));
        if angle.abs() <= 1e-6
            || angle.abs() >= std::f64::consts::PI - 1e-6
            || (angle > 0.0) != outside
        {
            return Err(placed_at(
                places,
                "a formed bend does not turn between its flat faces by an angle between 0 and \
                 180 degrees",
                format!(
                    "formed bend {} does not turn between its flat faces by an angle between 0 \
                     and 180 degrees",
                    bend.face
                ),
            ));
        }
        let metrics = BendMetrics::new(angle, Some(radius), rules)?;
        if (metrics.radius - radius).abs() > NEAR {
            return Err(placed_at(
                places,
                format!(
                    "the rules bend with an inside radius of {:.4} mm, but the formed bend has \
                     {radius:.4} mm: choose rules that bend with the body's radius",
                    metrics.radius
                ),
                format!(
                    "the rules bend with an inside radius of {:.4} mm, but formed bend {} has \
                     {radius:.4} mm: choose rules that bend with the body's radius",
                    metrics.radius, bend.face
                ),
            ));
        }
        let constructed = construction(&port, 0.0, 0.0, &metrics);
        if off_axis(constructed.cylinder.centre, bend.axis_point, bend.axis) > NEAR {
            return Err(placed_at(
                places,
                "a formed bend is not where its flat faces put it: they do not touch it along \
                 its tangent lines",
                format!(
                    "formed bend {} is not where its flat faces put it: they do not touch it \
                     along its tangent lines",
                    bend.face
                ),
            ));
        }
        let SheetEmbedding::Plane { front_frame, .. } = &constructed.moving else {
            return Err("a bend's moving panel is not planar".into());
        };
        let region = outline(to, front_frame, uid, &mut slot)?;
        state.charts.push(SheetPatch {
            domain: SheetDomainRef::Panel(to_id),
            regions: vec![region],
            embedding: constructed.moving.clone(),
        });
        placed.push(Placed {
            from: from_id,
            to: to_id,
            from_piece,
            port,
            metrics,
            cylinder: constructed.cylinder,
        });
    }
    // The bends between the panels, each the whole length of its faces'
    // tangent lines.
    for (n, (bend, p)) in bends.iter().zip(placed).enumerate() {
        let places = vec![NoticePlace::face(bend.face.to_string())];
        let width = p.port.width;
        let stationary = side(chart(&state, p.from)?, &p.from_piece, p.port.to_operation)?;
        let to_piece = piece_along(&state, p.to, (bend.to_edge.1, bend.to_edge.2), bend)?;
        let moving = side(chart(&state, p.to)?, &to_piece, Isometry2::IDENTITY)?;
        let whole = |c: [f64; 2]| c[0].abs() <= NEAR && (c[1] - width).abs() <= NEAR;
        if !whole(coverage(&stationary)) || !whole(coverage(&moving)) {
            return Err(placed_at(
                places,
                "the flat faces on the two sides of a formed bend do not both run its whole \
                 length",
                format!(
                    "the flat faces on the two sides of formed bend {} do not both run its whole \
                     length",
                    bend.face
                ),
            ));
        }
        add_bend_strip(
            ctx,
            &mut state,
            &p.metrics,
            p.cylinder,
            vec![stationary],
            vec![moving],
            width,
            None,
            n as u32,
        )?;
    }
    let body = ctx.kernel.mass_properties(shape).map_err(kernel_error)?;
    let output = publish(ctx, state, rules, None)?;
    let Some(crate::features::BodyChange::Set(_, sheet)) = output.changes.first() else {
        return Err("the converted sheet has no shape".into());
    };
    let rebuilt = ctx.kernel.mass_properties(sheet).map_err(kernel_error)?;
    let size = body.volume.abs().cbrt().max(1.0);
    if (rebuilt.volume - body.volume).abs() > 1e-6 * body.volume.abs().max(1.0)
        || (0..3).any(|i| (rebuilt.center[i] - body.center[i]).abs() > 1e-6 * size)
    {
        let (sheet, body) = (rebuilt.volume, body.volume);
        return Err(placed_at(
            vec![NoticePlace::face(d.face.to_string())],
            format!(
                "the body is not a sheet of even thickness across its formed bends: the sheet of \
                 its flat faces and bends has a volume of {sheet:.3} mm³, the body {body:.3} mm³ \
                 (or their centres of mass differ); faces or walls that are not normal to the \
                 sheet keep it from converting"
            ),
            format!(
                "the body is not a sheet of even thickness behind face {} across its formed \
                 bends: the sheet of its flat faces and bends has a volume of {sheet:.3} mm³, the \
                 body {body:.3} mm³ (or their centres of mass differ)",
                d.face
            ),
        ));
    }
    Ok(output)
}

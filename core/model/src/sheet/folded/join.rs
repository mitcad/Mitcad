// SPDX-License-Identifier: MIT
//! A face joined to a sheet in the plane of one of its panels (mitcad#242):
//! the face's regions, on the panel's front or back surface, are added to
//! that panel's material through its thickness. The added material keeps
//! the face's sketch curves as boundary identities (the trim's lineage); it
//! has no panel identity of its own, since a coplanar join leaves no seam.
//!
//! A face whose sketch is in no panel's plane is joined by Bend Edges
//! (mitcad#3128, [`bend_face`]): its regions become panels of the sheet and
//! a bend of the rules' radius joins it to the sheet's edge it lies on.

use mitcad_vec3::{cross, scale, sub, unit};

use super::bends::{BendMetrics, add_face_bend, construction, port_frame_between};
use super::*;
use crate::features::sheet::{SheetFaceDef, SplitProfile, sheet_profile_regions};
use mitcad_vec3::dot;

pub(crate) fn join_face<K: Kernel>(
    d: &SheetFaceDef,
    body: BodyUid,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (mut state, rules) = read(ctx, body)?;
    if d.rules != state.rules {
        return Err(format!(
            "a face joined to sheet {body} uses that sheet's rules {}",
            state.rules
        ));
    }
    let thickness = rules.thickness;
    let sketch_uid = d.profiles.first().ok_or("no profiles selected")?.sketch;
    if d.profiles.iter().any(|p| p.sketch != sketch_uid) {
        return Err("a joined face's regions lie in one sketch".into());
    }
    let sketch = ctx.sketch(sketch_uid)?;
    let s = sketch.frame;
    // The planar panels whose front or back surface holds the sketch.
    let mut candidates = Vec::new();
    for patch in &state.charts {
        let SheetDomainRef::Panel(panel) = patch.domain else {
            continue;
        };
        let Ok((frame, parity)) = plane(patch) else {
            continue;
        };
        let f = frame.normal().map(|v| v * parity.sign());
        let offset = dot(sub(s.origin, frame.origin), f);
        if dot(s.normal(), frame.normal()).abs() < 1.0 - 1e-9
            || (offset.abs() > 1e-6 && (offset - thickness).abs() > 1e-6)
        {
            continue;
        }
        let o = sub(s.origin, frame.origin);
        let to_chart = Isometry2 {
            origin: [dot(o, frame.x_axis), dot(o, frame.y_axis)],
            x_axis: [dot(s.x_axis, frame.x_axis), dot(s.x_axis, frame.y_axis)],
            y_axis: [dot(s.y_axis, frame.x_axis), dot(s.y_axis, frame.y_axis)],
        };
        candidates.push((panel, to_chart));
    }
    if candidates.is_empty() {
        // Not in a panel's plane: Bend Edges join it by a bend (mitcad#3128).
        if d.bend_edges {
            return bend_face(d, ctx, state, rules);
        }
        return Err(format!(
            "the joined face's sketch {sketch_uid} is not on a surface of a panel of sheet {body}"
        ));
    }
    // In a panel's plane the material is the panel's, through its thickness.
    if !d.thickness_side.is_default() {
        return Err(
            "a face joined in the plane of a panel takes the panel's thickness; leave its \
             thickness side at the default"
                .into(),
        );
    }
    // The regions found as a base Face finds them (mitcad#1444); the pieces
    // of a region a sketch change split are all added, as the material has
    // no panel identity of its own.
    let (_, found) = sheet_profile_regions(ctx, &d.profiles, SplitProfile::Pieces)?;
    let mut regions = Vec::new();
    for (_, region) in &found {
        regions.push(MaterialRegion::from_legacy(&SheetRegion {
            loops: region
                .loops
                .iter()
                .map(|l| SheetLoop {
                    segments: l
                        .segments
                        .iter()
                        .map(|seg| SheetSegment {
                            id: SheetCurveId::Sketch {
                                sketch: sketch_uid,
                                segment: seg.key.clone(),
                            },
                            geometry: seg.geometry.clone(),
                        })
                        .collect(),
                })
                .collect(),
        })?);
    }
    // The panel the regions touch: their union with its material is one
    // region. Several coplanar panels touched would leave the owner of the
    // added material ambiguous.
    let mut joined = None;
    for (panel, to_chart) in candidates {
        let tools = mapped_regions(&regions, to_chart);
        let mut trial = state.clone();
        let before = chart(&trial, panel)?.regions.len();
        trim_with_lineage(
            ctx,
            &mut trial,
            &[SheetDomainRef::Panel(panel)],
            SheetTrimOperation::Union,
            &tools,
            &[Isometry2::IDENTITY],
            Some(SheetDomainRef::Panel(panel)),
        )?;
        if chart(&trial, panel)?.regions.len() <= before {
            if joined.is_some() {
                return Err(format!(
                    "the joined face touches several panels of sheet {body}; join it to one"
                ));
            }
            joined = Some(trial);
        }
    }
    state = joined.ok_or_else(|| {
        format!("the joined face does not touch the material of a panel of sheet {body}")
    })?;
    publish(ctx, state, &rules, None)
}

/// How far (mm) the face's edge and the sheet's may be from where the bend
/// needs them: rounding of the values they were drawn with, far below the
/// modelling sizes (as a double bend's placements, mitcad#280).
const NEAR: f64 = 1e-6;

/// The boundary edges of a chart.
fn edges_of(patch: &SheetPatch) -> impl Iterator<Item = &MaterialEdge> {
    patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
}

/// Whether a boundary edge of a domain is joined to another domain already.
fn is_joined(state: &SheetState, domain: SheetDomainRef, edge: &MaterialEdge) -> bool {
    state.joins.iter().any(|p| {
        [&p.first, &p.second]
            .iter()
            .any(|s| s.boundary.domain == domain && s.boundary.piece == edge.piece)
    })
}

/// A margin around a chart's material in operation coordinates: larger
/// than the distance of any of its points from a point of its boundary.
fn margin(patch: &SheetPatch) -> Result<f64, String> {
    let (min, max) = bounds(patch)?;
    Ok(1.0 + 10.0 * ((max[0] - min[0]).abs() + (max[1] - min[1]).abs()))
}

/// A Face joined by Bend Edges (mitcad#3128): its sketch is in no panel's
/// plane, and one straight edge of its regions runs along a straight free
/// edge of a planar panel of the sheet, on that edge's end face or within
/// the sheet's thickness of it. The face's regions become panels of the
/// sheet (each with its settled slot, as a new body's), on the side of the
/// sketch plane its thickness side says, and a bend of the rules' radius
/// joins the face to that edge as Bend joins two placed sheets: both keep
/// their planes, the panel is cut back to the bend's tangent line on it and
/// the face to the bend's tangent line on the face. Refused in words: no
/// such edge, several, a face across the edge's line, a face beyond the
/// bend's reach, a panel or face shorter than the bend needs, and a face
/// edge at the bend not as long as the sheet's edge.
fn bend_face<K: Kernel>(
    d: &SheetFaceDef,
    ctx: &mut EvalContext<'_, K>,
    mut state: SheetState,
    rules: SheetRulesDef<f64>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let t = rules.thickness;
    let panels = d.panels(ctx)?;
    let s = panels.first().ok_or("no profiles selected")?.frame;
    let normal = s.normal();
    // The face's straight edges in space: (panel, start, end).
    let mut face_edges = Vec::new();
    for (i, p) in panels.iter().enumerate() {
        for seg in p.region.loops.iter().flat_map(|l| &l.segments) {
            if let SegmentGeometry::Line { start, end } = seg.geometry {
                face_edges.push((i, s.point(start), s.point(end)));
            }
        }
    }
    // The free straight edges of the sheet's planar panels along a straight
    // edge of the face: (panel, its edge, the face's panel, a point of the
    // face's edge).
    let mut found = Vec::new();
    for patch in &state.charts {
        let SheetDomainRef::Panel(panel) = patch.domain else {
            continue;
        };
        let Ok((frame, _)) = plane(patch) else {
            continue;
        };
        if dot(frame.normal(), normal).abs() > 1.0 - 1e-9 {
            continue;
        }
        for edge in edges_of(patch) {
            let Ok((a, b)) = line(edge) else {
                continue;
            };
            if is_joined(&state, patch.domain, edge) {
                continue;
            }
            let reference = BoundaryRef {
                panel,
                curve: edge.piece.curve.clone(),
                piece: Some(edge.piece.piece),
                range: None,
            };
            let port = port_frame_between(&state, &reference, a, b)?;
            if dot(port.e, normal).abs() > 1e-9 {
                continue;
            }
            for &(i, fa, fb) in &face_edges {
                let along = sub(fb, fa);
                let length = dot(along, along).sqrt();
                if length <= NEAR || dot(along, port.e).abs() < (1.0 - 1e-9) * length {
                    continue;
                }
                // The face's edge from the edge's end face, across the
                // thickness (n from the front surface to the back).
                let at = sub(fa, port.origin);
                let (m, n) = (dot(at, port.m), dot(at, port.n));
                let outside = if n < 0.0 {
                    -n
                } else if n > t {
                    n - t
                } else {
                    0.0
                };
                if (m * m + outside * outside).sqrt() > t + NEAR {
                    continue;
                }
                let (ea, eb) = (dot(at, port.e), dot(sub(fb, port.origin), port.e));
                if ea.max(eb).min(port.width) - ea.min(eb).max(0.0) <= NEAR {
                    continue;
                }
                found.push((panel, edge.clone(), i, fa));
            }
        }
    }
    let (panel, edge, i, fa) = match found.len() {
        0 => {
            return Err(
                "the face has no straight edge on or near a free straight edge of \
                        the sheet, where Bend Edges would join it"
                    .into(),
            );
        }
        1 => found.pop().expect("one"),
        _ => {
            return Err(
                "the face lies along several edges of the sheet; Bend Edges join it at one".into(),
            );
        }
    };
    let (a, b) = line(&edge)?;
    let reference = BoundaryRef {
        panel,
        curve: edge.piece.curve.clone(),
        piece: Some(edge.piece.piece),
        range: None,
    };
    let port = port_frame_between(&state, &reference, a, b)?;
    // The direction the face runs from the edge, in its plane.
    let u = unit(cross(normal, port.e)).ok_or("the face's plane holds no direction")?;
    let (mut ahead, mut behind) = (0.0f64, 0.0f64);
    for l in &MaterialRegion::from_legacy(&panels[i].region)?.loops {
        for e in &l.edges {
            for p in e.curve.orientation_samples()? {
                let v = dot(sub(s.point(p), fa), u);
                ahead = ahead.max(v);
                behind = behind.min(v);
            }
        }
    }
    if ahead > NEAR && behind < -NEAR {
        return Err(
            "the face crosses the line of the sheet's edge it bends from; Bend Edges \
                    need it on one side of that edge"
                .into(),
        );
    }
    let direction = if ahead >= -behind { u } else { scale(u, -1.0) };
    let angle = dot(direction, port.n).atan2(dot(direction, port.m));
    let metrics = BendMetrics::new(angle, None, &rules)?;
    // Where along the panel the bend starts so that its far side is the
    // face's material: the bend built from the edge itself, moved along the
    // panel until its far panel's surfaces are the face's.
    let (low, _) = d.thickness_side.offsets(t, rules.reference_side);
    let lowest = |port: &super::bends::PortFrame| {
        let probe = construction(port, 0.0, 0.0, &metrics);
        let SheetEmbedding::Plane {
            front_frame: far, ..
        } = probe.moving
        else {
            unreachable!()
        };
        let front = dot(sub(far.origin, s.origin), normal);
        let back = front - t * dot(far.normal(), normal);
        (far, front.min(back))
    };
    let (_, start_low) = lowest(&port);
    let tangent = (low - start_low) / dot(port.m, normal);
    if !tangent.is_finite() || tangent > NEAR {
        return Err(
            "the face lies too far from the sheet's edge for a bend of the rules' \
                    radius; draw it from the edge"
                .into(),
        );
    }
    // The panel cut back to the bend's tangent line.
    let fixed_domain = SheetDomainRef::Panel(panel);
    let (fixed, port) = if tangent < -NEAR {
        let pad = margin(chart(&state, panel)?)?;
        trim(
            ctx,
            &mut state,
            &[fixed_domain],
            SheetTrimOperation::Difference,
            &[rectangle(
                ctx.uid,
                10,
                [tangent, -pad],
                [pad, port.width + pad],
            )?],
            &[port.to_operation],
        )?;
        let cut: Vec<MaterialEdge> = edges_of(chart(&state, panel)?)
            .filter(|e| {
                line(e).is_ok_and(|(p, q)| {
                    [p, q]
                        .iter()
                        .all(|x| (port.to_operation.point(*x)[0] - tangent).abs() <= NEAR)
                })
            })
            .cloned()
            .collect();
        let [fixed] = cut.as_slice() else {
            return Err(
                "the sheet's face does not reach back to where the bend starts in \
                        one straight edge; Bend Edges cut it back by the bend's setback"
                    .into(),
            );
        };
        let (a, b) = line(fixed)?;
        let reference = BoundaryRef {
            panel,
            curve: fixed.piece.curve.clone(),
            piece: Some(fixed.piece.piece),
            range: None,
        };
        let cut_port = port_frame_between(&state, &reference, a, b)?;
        if dot(cut_port.m, port.m) < 1.0 - 1e-9 {
            return Err("the sheet's face does not reach back to where the bend starts".into());
        }
        (fixed.clone(), cut_port)
    } else {
        (edge, port)
    };
    let (far, far_low) = lowest(&port);
    if (far_low - low).abs() > 10.0 * NEAR {
        return Err("the bend from the sheet's edge does not reach the face's plane".into());
    }
    // The face's panels in the plane of the bend's far side: its front
    // surface, with the axes the bend gives it (the second one turned when
    // the sketch's normal points the other way, so that the sketch's
    // coordinates map onto the panel's by a rotation).
    let flip = dot(far.normal(), normal) < 0.0;
    let place = SketchFrame {
        origin: far.origin,
        x_axis: far.x_axis,
        y_axis: if flip {
            scale(far.y_axis, -1.0)
        } else {
            far.y_axis
        },
    };
    let parity = if flip {
        MaterialParity::Positive
    } else {
        MaterialParity::Negative
    };
    let o = sub(s.origin, place.origin);
    let to_place = Isometry2 {
        origin: [dot(o, place.x_axis), dot(o, place.y_axis)],
        x_axis: [dot(s.x_axis, place.x_axis), dot(s.x_axis, place.y_axis)],
        y_axis: [dot(s.y_axis, place.x_axis), dot(s.y_axis, place.y_axis)],
    };
    let mut charts = Vec::new();
    for p in &panels {
        charts.push(SheetPatch {
            domain: SheetDomainRef::Panel(p.id),
            regions: mapped_regions(&[MaterialRegion::from_legacy(&p.region)?], to_place),
            embedding: SheetEmbedding::Plane {
                front_frame: place,
                front_to_back_sign: parity,
            },
        });
    }
    let face_domains: Vec<SheetDomainRef> = charts.iter().map(|c| c.domain).collect();
    let moving_domain = face_domains[i];
    // The face cut back to the bend's tangent line on it (x 0 in its chart).
    let (min, max) = bounds(&charts[i])?;
    if max[0] <= NEAR {
        return Err("the face is shorter than the bend's setback from the sheet's edge".into());
    }
    let pad = margin(&charts[i])?;
    state.charts.extend(charts);
    if min[0] < -NEAR {
        trim(
            ctx,
            &mut state,
            &[moving_domain],
            SheetTrimOperation::Intersection,
            &[rectangle(
                ctx.uid,
                50,
                [0.0, min[1] - pad],
                [max[0] + pad, max[1] + pad],
            )?],
            &[Isometry2::IDENTITY],
        )?;
    }
    let moving = state
        .charts
        .iter()
        .find(|p| p.domain == moving_domain)
        .ok_or("the face is shorter than the bend's setback from the sheet's edge")?
        .clone();
    let on_line: Vec<MaterialEdge> = edges_of(&moving)
        .filter(|e| line(e).is_ok_and(|(p, q)| p[0].abs() <= NEAR && q[0].abs() <= NEAR))
        .cloned()
        .collect();
    let [moving_edge] = on_line.as_slice() else {
        return Err("the face does not meet the bend in one straight edge".into());
    };
    let (p, q) = line(moving_edge)?;
    let along = if flip { -1.0 } else { 1.0 };
    let (ya, yb) = (p[1] * along, q[1] * along);
    if ya.min(yb).abs() > NEAR || (ya.max(yb) - port.width).abs() > NEAR {
        return Err(
            "the face's edge at the bend is not as long as the sheet's edge it bends \
                    from; Bend Edges join edges of the same length"
                .into(),
        );
    }
    // The seams between the face's own panels, then the bend.
    state.charts.retain(|p| p.domain != moving_domain);
    let mut face: Vec<SheetPatch> = state
        .charts
        .iter()
        .filter(|p| face_domains.contains(&p.domain))
        .cloned()
        .collect();
    face.push(moving.clone());
    for mut seam in crate::sheet::planar_joins(&face)? {
        seam.token = state
            .joins
            .iter()
            .map(|p| p.token)
            .max()
            .map_or(0, |v| v + 1);
        state.joins.push(seam);
    }
    let fixed_patch = chart(&state, panel)?.clone();
    add_face_bend(
        ctx,
        &mut state,
        &metrics,
        &port,
        &fixed_patch,
        &fixed,
        moving,
        moving_edge,
    )?;
    publish(ctx, state, &rules, None)
}

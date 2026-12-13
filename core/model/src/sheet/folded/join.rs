// SPDX-License-Identifier: MIT
//! A face joined to a sheet in the plane of one of its panels (mitcad#242):
//! the face's regions, on the panel's front or back surface, are added to
//! that panel's material through its thickness. The added material keeps
//! the face's sketch curves as boundary identities (the trim's lineage); it
//! has no panel identity of its own, since a coplanar join leaves no seam.
//!
//! A face whose sketch is in no panel's plane is joined by Bend Edges
//! (mitcad#3128, [`bend_face`]): its regions become panels of the sheet and
//! a bend of the rules' radius joins each separate part of it to the
//! sheet's edge it lies on, over the part of that edge the face's edge
//! covers, with the rules' bend reliefs where the bend ends inside the
//! sheet's edge (mitcad#3381).

use mitcad_vec3::{cross, scale, sub, unit};

use super::bends::{
    BendMetrics, PortFrame, add_face_bend, construction, cut_back, cut_crosses_bend,
    outline_overreach, port_frame_between, relief_meets_seam, relief_tool,
};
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
    // Another component's sketch through its link (mitcad#3553).
    let link = crate::features::extrude::sketch_link(&d.profiles, sketch_uid);
    let sketch = ctx.linked_sketch(sketch_uid, link)?;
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

/// A straight edge of the face in space: the index of its panel among the
/// face's panels, and its two ends.
type FaceEdge = (usize, [f64; 3], [f64; 3]);

/// A Face joined by Bend Edges (mitcad#3128): its sketch is in no panel's
/// plane, and a straight edge of each separate part of it (its regions
/// joined to each other along whole sides, [`face_parts`]) runs along a
/// straight free edge of a planar panel of the sheet, on that edge's end
/// face or within the sheet's thickness of it. The face's regions become
/// panels of the sheet (each with its settled slot, as a new body's), on
/// the side of the sketch plane its thickness side says, and one bend of
/// the rules' radius per part joins it to its edge ([`bend_part`], bend
/// slot `k` for the `k`th part, mitcad#3381). Refused in words: no such
/// edge, a part along none or along several (bends at two edges of one
/// part would close a loop of the sheet that no flat pattern opens), and
/// what [`bend_part`] refuses.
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
    // The face's panels in the sketch's plane, in its coordinates.
    let sketched = panels
        .iter()
        .map(|p| {
            Ok(SheetPatch {
                domain: SheetDomainRef::Panel(p.id),
                regions: vec![MaterialRegion::from_legacy(&p.region)?],
                embedding: SheetEmbedding::Plane {
                    front_frame: s,
                    front_to_back_sign: MaterialParity::Positive,
                },
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let parts = face_parts(&sketched)?;
    // The face's straight edges along a free straight edge of the sheet:
    // one entry per edge of the sheet each runs along.
    let mut along = Vec::new();
    for (i, p) in panels.iter().enumerate() {
        for seg in p.region.loops.iter().flat_map(|l| &l.segments) {
            if let SegmentGeometry::Line { start, end } = seg.geometry {
                let (fa, fb) = (s.point(start), s.point(end));
                let n = sheet_edges_along(&state, normal, t, fa, fb)?.len();
                along.extend(std::iter::repeat_n((i, fa, fb), n));
            }
        }
    }
    if along.is_empty() {
        return Err(
            "the face has no straight edge on or near a free straight edge of the sheet, where \
             Bend Edges would join it"
                .into(),
        );
    }
    let mut joins: Vec<FaceEdge> = Vec::new();
    for part in &parts {
        let mut mine = along.iter().filter(|(i, _, _)| part.contains(i));
        match (mine.next(), mine.next()) {
            (Some(edge), None) => joins.push(*edge),
            (None, _) => {
                return Err(
                    "a part of the face meets no edge of the sheet; Bend Edges join each \
                     separate part of the face at an edge of the sheet"
                        .into(),
                );
            }
            (Some(_), Some(_)) => {
                return Err(if parts.len() == 1 {
                    "the face lies along several edges of the sheet; Bend Edges join it at one"
                        .into()
                } else {
                    "a part of the face lies along several edges of the sheet; Bend Edges join \
                     each separate part of the face at one edge"
                        .into()
                });
            }
        }
    }
    for (k, (part, edge)) in parts.iter().zip(joins).enumerate() {
        let slot = u32::try_from(k).map_err(|_| "the face has too many parts")?;
        bend_part(d, ctx, &mut state, &rules, &sketched, part, edge, slot)?;
    }
    publish(ctx, state, &rules, None)
}

/// The separate parts of a face (mitcad#3381): its panels joined to each
/// other along whole sides (the seams [`crate::sheet::planar_joins`] finds
/// between them), each part the indices of its panels, in the order of
/// their first panel.
fn face_parts(sketched: &[SheetPatch]) -> Result<Vec<Vec<usize>>, String> {
    fn root(up: &[usize], mut i: usize) -> usize {
        while up[i] != i {
            i = up[i];
        }
        i
    }
    let mut up: Vec<usize> = (0..sketched.len()).collect();
    let index = |domain: SheetDomainRef| sketched.iter().position(|p| p.domain == domain);
    for seam in crate::sheet::planar_joins(sketched)? {
        let (Some(a), Some(b)) = (
            index(seam.first.boundary.domain),
            index(seam.second.boundary.domain),
        ) else {
            continue;
        };
        let (ra, rb) = (root(&up, a), root(&up, b));
        up[ra.max(rb)] = ra.min(rb);
    }
    let mut parts: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..sketched.len() {
        let r = root(&up, i);
        match parts.iter_mut().find(|(at, _)| *at == r) {
            Some((_, part)) => part.push(i),
            None => parts.push((r, vec![i])),
        }
    }
    Ok(parts.into_iter().map(|(_, part)| part).collect())
}

/// The free straight edges of the sheet's planar panels that the face's
/// straight edge from `fa` to `fb` runs along (mitcad#3128): parallel to
/// it, the face's edge on the edge's end face or within the sheet's
/// thickness `t` of it, over a part of the edge's length (mitcad#3381: not
/// necessarily all of it). `normal`: the face's plane's.
fn sheet_edges_along(
    state: &SheetState,
    normal: [f64; 3],
    t: f64,
    fa: [f64; 3],
    fb: [f64; 3],
) -> Result<Vec<(BoundaryRef, MaterialEdge)>, String> {
    let mut found = Vec::new();
    let along = sub(fb, fa);
    let length = dot(along, along).sqrt();
    if length <= NEAR {
        return Ok(found);
    }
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
            if is_joined(state, patch.domain, edge) {
                continue;
            }
            let reference = BoundaryRef {
                panel,
                curve: edge.piece.curve.clone(),
                piece: Some(edge.piece.piece),
                range: None,
                at: None,
            };
            let port = port_frame_between(state, &reference, a, b)?;
            if dot(port.e, normal).abs() > 1e-9 || dot(along, port.e).abs() < (1.0 - 1e-9) * length
            {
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
            found.push((reference, edge.clone()));
        }
    }
    Ok(found)
}

/// The bend that joins one part of a Face to the sheet (mitcad#3128,
/// mitcad#3381): the part's panel `i` has the straight edge from `fa` to
/// `fb` along a free edge of the sheet, and the part's panels (`part`, the
/// indices into `sketched`, the face's panels in its sketch's plane) are
/// joined by a bend of the rules' radius as Bend joins two placed sheets:
/// both keep their planes, the panel is cut back to the bend's tangent line
/// on it and the face to the bend's tangent line on the face. The bend runs
/// along the part of the sheet's edge the face's edge covers: where the
/// face's edge ends inside the sheet's edge, the bend ends there with the
/// rules' bend relief beside it in the panel (as a flange's offset end);
/// where the face's edge passes an end of the sheet's edge, the face is cut
/// back beside the bend by the relief's depth (as a flange's wall wider
/// than its edge). The bend is the feature's bend slot `slot`; the curves
/// it makes are numbered from `100 slot`. Refused in words: a face across
/// the edge's line, a face beyond the bend's reach, a panel or face shorter
/// than the bend needs, and a face edge that stops short of an end of the
/// sheet's edge where the panel's side meets the setback line.
#[allow(clippy::too_many_arguments)]
fn bend_part<K: Kernel>(
    d: &SheetFaceDef,
    ctx: &mut EvalContext<'_, K>,
    state: &mut SheetState,
    rules: &SheetRulesDef<f64>,
    sketched: &[SheetPatch],
    part: &[usize],
    (i, fa, fb): FaceEdge,
    slot: u32,
) -> Result<(), String> {
    let t = rules.thickness;
    let (s, _) = plane(&sketched[i])?;
    let normal = s.normal();
    let curves = 100 * slot;
    // The sheet's edge, found again: an earlier bend of the face may have
    // cut its panel back beside this part.
    let mut found = sheet_edges_along(state, normal, t, fa, fb)?;
    let (reference, edge) = match (found.pop(), found.is_empty()) {
        (Some(one), true) => one,
        (None, _) => {
            return Err(
                "a part of the face no longer meets a free edge of the sheet once the bends of \
                 the face's other parts are made; keep the parts and their bend reliefs apart \
                 along the sheet's edge"
                    .into(),
            );
        }
        (Some(_), false) => {
            return Err(
                "a part of the face lies along several edges of the sheet; Bend Edges join \
                 each separate part of the face at one edge"
                    .into(),
            );
        }
    };
    let panel = reference.panel;
    let (a, b) = line(&edge)?;
    let port = port_frame_between(state, &reference, a, b)?;
    // The direction the face runs from the edge, in its plane.
    let u = unit(cross(normal, port.e)).ok_or("the face's plane holds no direction")?;
    let (mut ahead, mut behind) = (0.0f64, 0.0f64);
    for l in sketched[i].regions.iter().flat_map(|r| &r.loops) {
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
    let metrics = BendMetrics::new(angle, None, rules)?;
    // Where along the panel the bend starts so that its far side is the
    // face's material: the bend built from the edge itself, moved along the
    // panel until its far panel's surfaces are the face's.
    let (low, _) = d.thickness_side.offsets(t, rules.reference_side);
    let lowest = |port: &PortFrame| {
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
    let at_edge = tangent >= -NEAR;
    let tangent = if at_edge { 0.0 } else { tangent };
    // The face's edge along the sheet's edge (the port's axial coordinate,
    // `0..width` the sheet's edge). Where it ends inside the sheet's edge,
    // the bend ends there with the rules' bend relief beside it
    // (mitcad#3381); elsewhere the cut runs to the end of the sheet's edge,
    // following the panel's side on to the setback line (mitcad#1576).
    let (ea, eb) = (
        dot(sub(fa, port.origin), port.e),
        dot(sub(fb, port.origin), port.e),
    );
    let (f0, f1) = (ea.min(eb), ea.max(eb));
    let relieved = (f0 > NEAR, f1 < port.width - NEAR);
    let relief = &rules.bend_relief;
    if relieved.0 || relieved.1 || !at_edge {
        let reach = if at_edge {
            (0.0, 0.0)
        } else {
            outline_overreach(state, &reference, &port, tangent)?
        };
        let start = if relieved.0 { f0 } else { -reach.0 };
        let end = if relieved.1 {
            port.width - f1
        } else {
            -reach.1
        };
        // A relief beside an end of the face's edge that reaches into the
        // seam of a bend with the panel beside it (a neighbouring flange's
        // bend past its Tear slit, or the bend of another part of the
        // face, mitcad#4484) would cut that bend's seam: refused in words,
        // before anything is cut. (Where the cut itself crosses a bend's
        // seam, it goes on through that bend, mitcad#211.)
        let (w, back) = (relief.cut_width(), tangent - relief.cut_depth());
        if !cut_crosses_bend(state, panel, &port, tangent, [start, port.width - end])
            && ((relieved.0 && relief_meets_seam(state, panel, &port, back, [f0 - w, f0]))
                || (relieved.1 && relief_meets_seam(state, panel, &port, back, [f1, f1 + w])))
        {
            return Err(
                "the bend relief beside an end of the face's bend reaches into a bend beside it \
                 on the sheet's edge: a face whose edge stops further from that bend, or a \
                 narrower bend relief in the sheet's rules, leaves that bend whole"
                    .into(),
            );
        }
        let uid = ctx.uid;
        cut_back(
            ctx,
            state,
            t,
            &reference,
            &port,
            tangent,
            (start, end),
            |far| {
                let mut tools = Vec::new();
                if relieved.0 {
                    tools.push(relief_tool(
                        uid,
                        20 + curves,
                        relief,
                        tangent,
                        f0,
                        false,
                        far,
                    )?);
                }
                if relieved.1 {
                    tools.push(relief_tool(
                        uid,
                        30 + curves,
                        relief,
                        tangent,
                        f1,
                        true,
                        far,
                    )?);
                }
                Ok(tools)
            },
            at_edge,
            None,
            "the face's bend",
            10 + curves,
        )?;
    }
    // The panel's edge where the bend starts: on the setback line (the
    // sheet's edge itself at the edge), along the face's edge.
    let domain = SheetDomainRef::Panel(panel);
    let on_line: Vec<MaterialEdge> = edges_of(chart(state, panel)?)
        .filter(|e| !is_joined(state, domain, e))
        .filter(|e| {
            line(e).is_ok_and(|(p, q)| {
                let (p, q) = (port.to_operation.point(p), port.to_operation.point(q));
                (p[0] - tangent).abs() <= NEAR
                    && (q[0] - tangent).abs() <= NEAR
                    && p[1].max(q[1]).min(f1) - p[1].min(q[1]).max(f0) > NEAR
            })
        })
        .cloned()
        .collect();
    let [fixed] = on_line.as_slice() else {
        return Err(
            "the sheet's face does not reach back to where the bend starts in \
                    one straight edge; Bend Edges cut it back by the bend's setback"
                .into(),
        );
    };
    let (p, q) = line(fixed)?;
    let fixed_reference = BoundaryRef {
        panel,
        curve: fixed.piece.curve.clone(),
        piece: Some(fixed.piece.piece),
        range: None,
        at: None,
    };
    let start = port_frame_between(state, &fixed_reference, p, q)?;
    if dot(start.m, port.m) < 1.0 - 1e-9 {
        return Err("the sheet's face does not reach back to where the bend starts".into());
    }
    // The bend's span along the sheet's edge, `c0..c1` in the edge's axial
    // coordinate: the face's edge covers it, and passes it where the face is
    // wider than the sheet's edge.
    let c0 = dot(sub(start.origin, port.origin), port.e);
    let c1 = c0 + start.width;
    if f0 > c0 + NEAR || f1 < c1 - NEAR {
        return Err(
            "the face's edge at the bend stops short of an end of the sheet's edge where the \
             bend starts; draw it to that end, past it, or inside the sheet's edge"
                .into(),
        );
    }
    let overhang = (f0 < c0 - NEAR, f1 > c1 + NEAR);
    let width = start.width;
    let port = start;
    let fixed = fixed.clone();
    let (far, far_low) = lowest(&port);
    if (far_low - low).abs() > 10.0 * NEAR {
        return Err("the bend from the sheet's edge does not reach the face's plane".into());
    }
    // The part's panels in the plane of the bend's far side: its front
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
    let charts: Vec<SheetPatch> = part
        .iter()
        .map(|&j| SheetPatch {
            domain: sketched[j].domain,
            regions: mapped_regions(&sketched[j].regions, to_place),
            embedding: SheetEmbedding::Plane {
                front_frame: place,
                front_to_back_sign: parity,
            },
        })
        .collect();
    let face_domains: Vec<SheetDomainRef> = charts.iter().map(|c| c.domain).collect();
    let moving_domain = sketched[i].domain;
    let joined = charts
        .iter()
        .find(|c| c.domain == moving_domain)
        .ok_or("the face's panel at the bend is not in its part")?;
    // The face cut back to the bend's tangent line on it (x 0 in its chart).
    let (min, max) = bounds(joined)?;
    if max[0] <= NEAR {
        return Err("the face is shorter than the bend's setback from the sheet's edge".into());
    }
    let pad = margin(joined)?;
    state.charts.extend(charts);
    if min[0] < -NEAR {
        trim(
            ctx,
            state,
            &[moving_domain],
            SheetTrimOperation::Intersection,
            &[rectangle(
                ctx.uid,
                50 + curves,
                [0.0, min[1] - pad],
                [max[0] + pad, max[1] + pad],
            )?],
            &[Isometry2::IDENTITY],
        )?;
    }
    // Beside the bend, where the face passes an end of the sheet's edge: cut
    // back by the relief's depth (in the bend's axial coordinate `y`, the
    // chart's second one turned with the sketch's normal).
    let along = if flip { -1.0 } else { 1.0 };
    if overhang.0 || overhang.1 {
        let mut beside = Vec::new();
        // (A Tear's, mitcad#4052: its clearance.)
        let root = relief.cut_depth();
        if !root.is_finite() || root <= NEAR {
            return Err(
                "the face passes an end of the sheet's edge, where Bend Edges cut it back \
                 beside the bend by the depth of the rules' bend relief; give that relief a \
                 depth"
                    .into(),
            );
        }
        if overhang.0 {
            beside.push(rectangle(ctx.uid, 60 + curves, [-pad, -pad], [root, 0.0])?);
        }
        if overhang.1 {
            beside.push(rectangle(
                ctx.uid,
                70 + curves,
                [-pad, width],
                [root, width + pad],
            )?);
        }
        trim(
            ctx,
            state,
            &[moving_domain],
            SheetTrimOperation::Difference,
            &beside,
            &[Isometry2 {
                origin: [0.0, 0.0],
                x_axis: [1.0, 0.0],
                y_axis: [0.0, along],
            }],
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
    let (ya, yb) = (p[1] * along, q[1] * along);
    if ya.min(yb).abs() > NEAR || (ya.max(yb) - width).abs() > NEAR {
        return Err(
            "the face's edge at the bend does not run along the part of the sheet's edge the \
             bend joins"
                .into(),
        );
    }
    // The seams between the part's own panels, then the bend.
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
    let fixed_patch = chart(state, panel)?.clone();
    add_face_bend(
        ctx,
        state,
        &metrics,
        &port,
        &fixed_patch,
        &fixed,
        moving,
        moving_edge,
        slot,
    )
}
